// Drives a real Chrome over the DevTools pipe, with no extra dependency. The tests run the
// shipped bundle: closed shadow roots are read through DevTools, so production needs no hook.
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";

const extensionRoot = path.resolve(import.meta.dirname, "..", "..");
const HOST_ID = "tamil-toolkit-floating-pill-host";

export const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

export async function until<T>(read: () => Promise<T>, ok: (value: T) => boolean, timeout = 8000): Promise<T> {
  const deadline = Date.now() + timeout;
  let value = await read();
  while (!ok(value) && Date.now() < deadline) {
    await sleep(60);
    value = await read();
  }
  return value;
}

function chromePath(): string {
  const candidates = [
    process.env.CHROME_PATH,
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ];
  const found = candidates.find((p) => p && fs.existsSync(p));
  if (!found) throw new Error("Chrome not found. Set CHROME_PATH to run the browser tests.");
  return found;
}

const VIRTUAL_KEYS: Record<string, number> = {
  " ": 32, Enter: 13, Backspace: 8, Escape: 27, Tab: 9, ArrowLeft: 37, ArrowDown: 40,
};

export class Page {
  tabId = -1;
  constructor(
    private readonly browser: Browser,
    readonly sessionId: string,
    readonly targetId: string
  ) {}

  send(method: string, params: object = {}): Promise<any> {
    return this.browser.send(method, params, this.sessionId);
  }

  async eval(expression: string, contextId?: number): Promise<any> {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
      ...(contextId ? { contextId } : {}),
    });
    if (res.exceptionDetails) {
      throw new Error(res.exceptionDetails.exception?.description ?? res.exceptionDetails.text);
    }
    return res.result.value;
  }

  /** Evaluates inside the content script's isolated world. */
  evalInContentScript(expression: string): Promise<any> {
    const context = this.browser.contexts.get(this.sessionId)?.filter((c) => c.name === "Tamil Toolkit").at(-1);
    if (!context) throw new Error("Content script is not running in this page.");
    return this.eval(expression, context.id);
  }

  /** Runs `body` with `root` bound to the pill's shadow root, open or closed. */
  async pill(body: string): Promise<any> {
    const { root } = await this.send("DOM.getDocument", { depth: -1, pierce: true });
    const find = (node: any): any => {
      const at = node.attributes?.indexOf("id") ?? -1;
      if (at >= 0 && node.attributes[at + 1] === HOST_ID) return node.shadowRoots?.[0];
      for (const child of node.children ?? []) {
        const hit = find(child);
        if (hit) return hit;
      }
      return undefined;
    };
    const shadow = find(root);
    if (!shadow) return null;
    const { object } = await this.send("DOM.resolveNode", { backendNodeId: shadow.backendNodeId });
    const res = await this.send("Runtime.callFunctionOn", {
      objectId: object.objectId,
      functionDeclaration: `function(){const root=this;${body}}`,
      returnByValue: true,
    });
    if (res.exceptionDetails) throw new Error(res.exceptionDetails.exception?.description);
    return res.result.value;
  }

  async key(key: string, options: { ctrl?: boolean; command?: string; keyCode?: number } = {}): Promise<void> {
    const text = options.ctrl || options.keyCode ? undefined : key.length === 1 ? key : key === "Enter" ? "\r" : undefined;
    const code = /^[a-z]$/i.test(key) ? `Key${key.toUpperCase()}` : key === " " ? "Space" : key;
    const windowsVirtualKeyCode = options.keyCode ?? VIRTUAL_KEYS[key] ?? key.toUpperCase().charCodeAt(0);
    const base = { key, code, windowsVirtualKeyCode, modifiers: options.ctrl ? 2 : 0 };
    await Promise.all([
      this.send("Input.dispatchKeyEvent", {
        ...base,
        type: text ? "keyDown" : "rawKeyDown",
        text,
        unmodifiedText: text,
        ...(options.command ? { commands: [options.command] } : {}),
      }),
      this.send("Input.dispatchKeyEvent", { ...base, type: "keyUp" }),
    ]);
  }

  async type(text: string, delay = 60): Promise<void> {
    for (const ch of text) {
      await this.key(ch);
      await sleep(delay);
    }
  }

  async click(x: number, y: number): Promise<void> {
    for (const type of ["mousePressed", "mouseReleased"]) {
      await this.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    }
  }

  async clickIn(selector: string): Promise<void> {
    const [x, y] = await this.eval(
      `(()=>{const r=document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();return [r.x+Math.min(20,r.width/2),r.y+Math.min(10,r.height/2)]})()`
    );
    await this.click(x, y);
    await sleep(80);
  }

  async clickPill(id: string): Promise<void> {
    const [x, y] = await this.pill(
      `const r=root.getElementById(${JSON.stringify(id)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`
    );
    await this.click(x, y);
  }
}

export class Browser {
  readonly contexts = new Map<string, Array<{ id: number; name: string }>>();
  extensionId = "";
  panel!: Page;
  origin = "";
  private nextId = 0;
  private readonly pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void; method: string }>();
  private constructor(
    private readonly child: ChildProcess,
    private readonly workDir: string,
    private readonly server: http.Server
  ) {}

  /** `hostAccess` adds the site access a real user grants by clicking the toolbar icon. */
  static async launch(
    pages: Record<string, { body: string; headers?: Record<string, string> } | string>,
    { hostAccess = true }: { hostAccess?: boolean } = {}
  ): Promise<Browser> {
    const workDir = fs.mkdtempSync(path.join(os.tmpdir(), "tt-ext-e2e-"));
    const extensionDir = path.join(workDir, "extension");
    fs.cpSync(process.env.TT_EXT_DIR ?? path.join(extensionRoot, "dist", "chrome"), extensionDir, { recursive: true });
    if (hostAccess) {
      const file = path.join(extensionDir, "manifest.json");
      const manifest = JSON.parse(fs.readFileSync(file, "utf8"));
      manifest.host_permissions = ["https://*/*", "http://*/*"];
      fs.writeFileSync(file, JSON.stringify(manifest));
    }
    const server = http.createServer((req, res) => {
      const page = pages[(req.url ?? "/").split("?")[0]] ?? pages["/"];
      const { body, headers = {} } = typeof page === "string" ? { body: page } : page;
      res.writeHead(200, { "content-type": "text/html; charset=utf-8", ...headers });
      res.end(body);
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));

    const child = spawn(
      chromePath(),
      [
        "--headless=new", "--remote-debugging-pipe", "--enable-unsafe-extension-debugging", "--no-first-run",
        "--no-default-browser-check", "--disable-background-networking", "--disable-component-update",
        "--disable-sync", `--user-data-dir=${path.join(workDir, "profile")}`, "about:blank",
      ],
      { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] }
    );
    const browser = new Browser(child, workDir, server);
    browser.origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
    browser.listen();
    browser.extensionId = (await browser.send("Extensions.loadUnpacked", { path: extensionDir })).id;
    await browser.send("Target.setDiscoverTargets", { discover: true });
    browser.panel = await browser.attachNew(`chrome-extension://${browser.extensionId}/panel.html`);
    // Warm the engine so timing below is about the extension, not WASM start-up.
    await browser.message({ type: "ENGINE_TRANSLITERATE", text: "a", scheme: "phonetic-v1" });
    return browser;
  }

  private listen(): void {
    let buffer = Buffer.alloc(0);
    (this.child.stdio[4] as NodeJS.ReadableStream).on("data", (chunk: Buffer) => {
      buffer = Buffer.concat([buffer, chunk]);
      for (let end = buffer.indexOf(0); end >= 0; end = buffer.indexOf(0)) {
        const msg = JSON.parse(buffer.subarray(0, end).toString());
        buffer = buffer.subarray(end + 1);
        if (msg.id) {
          const waiting = this.pending.get(msg.id);
          this.pending.delete(msg.id);
          if (msg.error) waiting?.reject(new Error(`${waiting.method}: ${JSON.stringify(msg.error)}`));
          else waiting?.resolve(msg.result);
        } else if (msg.method === "Runtime.executionContextCreated") {
          const list = this.contexts.get(msg.sessionId) ?? [];
          list.push(msg.params.context);
          this.contexts.set(msg.sessionId, list);
        } else if (msg.method === "Runtime.executionContextsCleared") {
          this.contexts.set(msg.sessionId, []);
        }
      }
    });
    for (const fd of [3, 4]) this.child.stdio[fd]?.on("error", () => undefined);
  }

  send(method: string, params: object = {}, sessionId?: string): Promise<any> {
    const id = ++this.nextId;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      (this.child.stdio[3] as NodeJS.WritableStream).write(
        `${JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) })}\0`
      );
    });
  }

  private async attach(targetId: string): Promise<Page> {
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    return new Page(this, sessionId, targetId);
  }

  private async attachNew(url: string): Promise<Page> {
    const { targetId } = await this.send("Target.createTarget", { url });
    const page = await this.attach(targetId);
    await page.send("Page.enable");
    await page.send("Runtime.enable");
    await until(() => page.eval("document.readyState"), (s) => s === "complete");
    return page;
  }

  async open(pathname = "/"): Promise<Page> {
    const url = `${this.origin}${pathname}`;
    const before = new Set<number>(await this.tabIds());
    const page = await this.attachNew(url);
    page.tabId = (await this.tabIds()).find((id) => !before.has(id)) ?? -1;
    await this.focus(page);
    return page;
  }

  private tabIds(): Promise<number[]> {
    return this.panel.eval("chrome.tabs.query({}).then(ts=>ts.map(t=>t.id))");
  }

  async focus(page: Page): Promise<void> {
    await this.send("Target.activateTarget", { targetId: page.targetId });
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    await sleep(120);
  }

  message(msg: object): Promise<any> {
    return this.panel.eval(`chrome.runtime.sendMessage(${JSON.stringify(msg)}).catch(e=>({ok:false,error:String(e)}))`);
  }

  live(page: Page, layout: string, enabled = true): Promise<any> {
    return this.message({ type: "TOGGLE_LIVE_TYPING", tabId: page.tabId, enabled, layout });
  }

  liveState(page: Page): Promise<any> {
    return this.message({ type: "GET_TAB_LIVE_STATE", tabId: page.tabId });
  }

  async worker(): Promise<Page> {
    const info: any = await until(
      async () => (await this.send("Target.getTargets")).targetInfos.find(
        (t: any) => t.type === "service_worker" && t.url.includes(this.extensionId)
      ),
      Boolean
    );
    return this.attach(info.targetId);
  }

  async stopWorker(): Promise<void> {
    const { targetId } = await this.worker();
    await this.send("Target.closeTarget", { targetId });
    await sleep(300);
  }

  async close(): Promise<void> {
    const exited = new Promise((resolve) => this.child.once("exit", resolve));
    await this.send("Browser.close").catch(() => undefined);
    await Promise.race([exited, sleep(4000).then(() => this.child.kill())]);
    this.server.close();
    fs.rmSync(this.workDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}
