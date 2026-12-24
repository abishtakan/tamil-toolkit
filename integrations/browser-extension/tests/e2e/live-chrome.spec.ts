import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { Browser, sleep, until, type Page } from "./chrome-harness.js";

const TAMIL = "\u0BA4\u0BAE\u0BBF\u0BB4\u0BCD";
/** What the phonetic layout makes of the keys "tamil". */
const TYPED = "\u0B9F\u0BAE\u0BBF\u0BB2\u0BCD";
const BROKEN = "\u0B95\u0BCD\u0BCD"; // duplicate pulli
const FIXED = "\u0B95\u0BCD";

const FORM = `<!doctype html><title>Form</title>
<textarea id=t rows=5 cols=60></textarea><p id=art style="margin-top:30px">article text here</p>
<input id=ro readonly value=LOCKED><input id=pw type=password><input id=em type=email>
<input id=cc autocomplete=cc-number value=4111111111111111><input id=short maxlength=6>
<div id=away style="height:60px">blank</div><p id=ta lang=ta>${TAMIL}</p>`;
const pages = {
  "/": FORM,
  "/rich": `<!doctype html><title>Rich</title><div id=ce contenteditable=true><p>Hi <b>bold</b> <a href="https://x.test/">link</a> ${BROKEN}</p><p><img src="data:," alt=pic> end</p></div>`,
  "/frame": `<!doctype html><title>Frame</title><textarea id=t></textarea><iframe id=f srcdoc="<textarea id=x></textarea>"></iframe>`,
  "/clobber": `<!doctype html><title>Clobber</title><div id=browser></div><div id=__TAMIL_TOOLKIT_CONTENT_INIT__></div><textarea id=t></textarea>`,
  // Behaves like Draft.js: it draws the first text of an empty block itself, leaves later text to the
  // browser, and breaks when the page changes an empty block without telling it.
  "/draft": `<!doctype html><title>Draft</title><div class=DraftEditor-root><div id=ce contenteditable=true style="min-height:30px"></div></div><script>
    let model='',told=false;
    ce.addEventListener('textInput',e=>{
      told=true;
      if(!model){e.preventDefault();ce.textContent=e.data;getSelection().collapse(ce.firstChild,e.data.length)}
      model+=e.data;
    });
    ce.addEventListener('input',()=>{
      if(!model&&!told)ce.closest('.DraftEditor-root').textContent='broken';
      model=ce.textContent.replace(/\\u00a0/g,' ');told=false;
    });
  </script>`,
  "/csp": {
    body: `<!doctype html><title>CSP</title><textarea id=t></textarea><p id=ta lang=ta>${TAMIL}</p>`,
    headers: { "content-security-policy": "default-src 'self'; require-trusted-types-for 'script'" },
  },
};

let browser: Browser;
beforeAll(async () => {
  browser = await Browser.launch(pages);
}, 60_000);
afterAll(async () => {
  await browser?.close();
}, 30_000);

const value = (page: Page): Promise<string> => page.eval("t.value");
const settled = (page: Page, expected: string): Promise<string> => until(() => value(page), (v) => v === expected, 4000);
const undo = async (page: Page): Promise<void> => {
  await page.key("z", { ctrl: true, command: "undo" });
  await sleep(100);
};
/** Slows every engine reply in this page, as a busy or restarting worker does. */
const slowEngine = (page: Page, ms: number): Promise<void> =>
  page.evalInContentScript(
    `(()=>{const send=chrome.runtime.sendMessage.bind(chrome.runtime);chrome.runtime.sendMessage=async m=>{const r=await send(m);await new Promise(d=>setTimeout(d,${ms}));return r}})()`
  );
async function openLive(layout = "phonetic-v1", path = "/"): Promise<Page> {
  const page = await browser.open(path);
  await browser.live(page, layout);
  await page.clickIn("#t");
  return page;
}
const inspectShows = (): Promise<string> => browser.panel.eval("document.getElementById('ins-manual').value");
async function openInspect(page: Page): Promise<void> {
  await browser.focus(page);
  await browser.panel.eval("document.getElementById('tab-inspect').click()");
  await sleep(500);
}

describe("live typing in real Chrome", { timeout: 60_000 }, () => {
  it("converts a typed word and undoes it with the browser's own undo", async () => {
    const page = await openLive();
    await page.type("one", 60);
    await page.key("Escape");
    await page.type(" tamil ", 60);
    expect(await settled(page, `one ${TYPED} `)).toBe(`one ${TYPED} `);
    await undo(page);
    await undo(page);
    expect(await value(page)).not.toContain(TYPED);
    expect(await value(page)).toMatch(/^one/);
  });

  it("leaves pasted and existing text alone", async () => {
    const page = await openLive();
    await page.eval("t.value='https://example.com/path';t.select()");
    await page.key("c", { ctrl: true, command: "copy" });
    await page.eval("t.value=''");
    await page.key("v", { ctrl: true, command: "paste" });
    await sleep(400);
    await page.key(" ");
    await sleep(500);
    expect(await value(page)).toBe("https://example.com/path ");
    await page.eval("t.value='hello';t.setSelectionRange(5,5)");
    await page.key(",");
    await sleep(500);
    expect(await value(page)).toBe("hello,");
  });

  it.each([
    ["phonetic-v1", "vanakkam tamil "],
    ["tamil99", "hkf hkf "],
  ])("gives %s the same text however slowly the engine answers", async (layout, keys) => {
    const page = await openLive(layout);
    await page.type(keys, 300);
    await sleep(600);
    const calm = await value(page);
    expect(calm).toMatch(/^[\u0B80-\u0BFF]+ [\u0B80-\u0BFF]+ $/);
    await slowEngine(page, 150);
    for (let i = 0; i < 2; i += 1) {
      await page.eval("t.value=''");
      await page.clickIn("#t");
      await page.type(keys, 90);
      expect(await settled(page, calm)).toBe(calm);
    }
  });

  it("does not type into a field the user has left, and lets the page have the keys", async () => {
    const page = await openLive("tamil99");
    await page.eval("window.K=[];document.addEventListener('keydown',e=>K.push(e.key))");
    await page.clickIn("#away");
    await page.type("jk", 150);
    await sleep(300);
    expect(await value(page)).toBe("");
    expect(await page.eval("K")).toEqual(["j", "k"]);
  });

  it("only takes Escape while a word is being composed", async () => {
    const page = await openLive();
    await page.eval("window.K=[];document.addEventListener('keydown',e=>K.push(e.key))");
    await page.key("Escape");
    expect(await page.eval("K")).toEqual(["Escape"]);
    await page.type("tamil", 80);
    await sleep(200);
    await page.key("Escape");
    expect((await page.eval("K")).filter((k: string) => k === "Escape")).toHaveLength(1);
    await page.key(" ");
    await sleep(400);
    expect(await value(page)).toBe("tamil ");
  });

  it("stays out of the way of an input method that is composing", async () => {
    const page = await openLive();
    await page.send("Input.imeSetComposition", { text: "nihao", selectionStart: 5, selectionEnd: 5 });
    await sleep(300);
    await page.key(" ", { keyCode: 229 });
    await sleep(500);
    expect(await value(page)).toBe("nihao");
  });

  it("never goes past maxlength", async () => {
    const page = await openLive("tamil99");
    await page.clickIn("#short");
    await page.type("hkfhkfhkf", 120);
    await sleep(400);
    expect(await page.eval("short.value.length")).toBeLessThanOrEqual(6);
  });

  it("keeps a revealed password field untouched", async () => {
    const page = await openLive();
    await page.clickIn("#pw");
    await page.eval("pw.type='text'");
    await page.type("tamil ", 100);
    await sleep(400);
    expect(await page.eval("pw.value")).toBe("tamil ");
  });

  it("keeps what a Draft.js editor shows in step with its content", async () => {
    const page = await browser.open("/draft");
    await browser.live(page, "tamil99");
    await page.clickIn("#ce");
    for (const key of "hkf hkf") {
      await page.key(key);
      await sleep(150);
    }
    const word = "\u0B95\u0BAE\u0BCD";
    expect(await until(() => page.eval("model"), (m) => m === `${word} ${word}`)).toBe(`${word} ${word}`);
    expect((await page.eval("ce.textContent")).replace(/\u00a0/g, " ")).toBe(`${word} ${word}`);
  });

  it("works when page element ids shadow the extension's globals", async () => {
    const page = await openLive("phonetic-v1", "/clobber");
    await page.type("tamil ", 100);
    expect(await settled(page, `${TYPED} `)).toBe(`${TYPED} `);
  });
});

describe("page isolation", { timeout: 60_000 }, () => {
  it("keeps the pill closed to the page and ignores forged events", async () => {
    const page = await openLive("phonetic-v1", "/csp");
    expect(await page.eval("document.getElementById('tamil-toolkit-floating-pill-host').shadowRoot")).toBeNull();
    await page.eval("document.dispatchEvent(new KeyboardEvent('keydown',{altKey:true,shiftKey:true,code:'KeyL',key:'L',bubbles:true}))");
    await page.pill("root.getElementById('tt-toggle').click()");
    await page.pill("const s=root.getElementById('tt-layout');s.value='suratha-bamini';s.dispatchEvent(new Event('change'))");
    await sleep(500);
    expect(await browser.liveState(page)).toMatchObject({ enabled: true, layout: "phonetic-v1" });
    await page.clickPill("tt-toggle");
    await until(() => browser.liveState(page), (s) => s.enabled === false);
    expect((await browser.liveState(page)).enabled).toBe(false);
  });

  it("refuses panel commands that come from a content script", async () => {
    const target = await openLive();
    await target.eval("t.value='secret draft';t.focus()");
    const other = await openLive();
    const ask = (msg: object) =>
      other.evalInContentScript(`chrome.runtime.sendMessage(${JSON.stringify(msg)}).then(r=>JSON.stringify(r)??'null',e=>String(e))`);
    expect(await ask({ type: "PANEL_GET_TAB_CONTEXT_TEXT", tabId: target.tabId, mode: "auto" })).not.toContain("secret");
    await ask({ type: "PANEL_REPLACE_TAB_TEXT", tabId: target.tabId, text: "OWNED", expected: "secret draft", scope: "active-editor" });
    await ask({ type: "TOGGLE_LIVE_TYPING", tabId: target.tabId, enabled: false });
    expect(await value(target)).toBe("secret draft");
    expect((await browser.liveState(target)).enabled).toBe(true);
  });

  it("sends page text to the panel only while Inspect is open, and never a card number", async () => {
    const page = await browser.open("/");
    await browser.live(page, "phonetic-v1", false);
    await browser.panel.eval("document.getElementById('tab-tools').click();window.M=[];chrome.runtime.onMessage.addListener(m=>{M.push(m.type)});0");
    await page.clickIn("#t");
    await page.type("private", 40);
    await sleep(400);
    expect(await browser.panel.eval("M")).not.toContain("LIVE_INSPECT_UPDATE");
    await openInspect(page);
    await page.type(" note", 40);
    expect(await until(inspectShows, (v) => v === "private note")).toBe("private note");
    await page.eval("cc.focus();cc.select()");
    await sleep(500);
    expect(await inspectShows()).not.toContain("4111");
    const pulled = await browser.message({ type: "PANEL_GET_TAB_CONTEXT_TEXT", tabId: page.tabId, mode: "auto" });
    expect(JSON.stringify(pulled)).not.toContain("4111");
  });
});

describe("edits asked for by the panel", { timeout: 60_000 }, () => {
  const replace = (page: Page, text: string, expected: string): Promise<any> =>
    browser.message({ type: "PANEL_REPLACE_TAB_TEXT", tabId: page.tabId, text, expected, scope: "selection" });
  const insert = (page: Page, text: string): Promise<any> =>
    browser.message({ type: "PANEL_INSERT_TAB_TEXT", tabId: page.tabId, text });

  it("replaces the selection once and never the rest of the field", async () => {
    const page = await browser.open("/");
    await browser.live(page, "phonetic-v1", false);
    await page.eval("t.value='one BAD three';t.focus();t.setSelectionRange(4,7)");
    expect(await replace(page, "GOOD", "BAD")).toMatchObject({ replaced: true });
    expect(await value(page)).toBe("one GOOD three");
    expect(await replace(page, "GOOD", "BAD")).toMatchObject({ replaced: false, reason: "text-changed" });
    expect(await value(page)).toBe("one GOOD three");
  });

  it("inserts only into a writable editor and always answers", async () => {
    const page = await browser.open("/");
    await browser.live(page, "phonetic-v1", false);
    for (const id of ["ro", "pw", "em"]) {
      const before = await page.eval(`${id}.focus(),${id}.value`);
      const reply = await Promise.race([insert(page, "XX"), sleep(3000).then(() => "no reply")]);
      expect(reply).toMatchObject({ inserted: false, reason: "no-editor" });
      expect(await page.eval(`${id}.value`)).toBe(before);
    }
    await page.eval("document.activeElement.blur();getSelection().selectAllChildren(art)");
    expect(await insert(page, "XX")).toMatchObject({ inserted: false });
    expect(await page.eval("art.textContent")).toBe("article text here");
    await page.eval("t.focus()");
    expect(await insert(page, "XX")).toMatchObject({ inserted: true });
    expect(await value(page)).toBe("XX");
  });

  it("does not write to the page behind a focused frame, and can write inside that frame", async () => {
    const page = await browser.open("/frame");
    await browser.live(page, "phonetic-v1", false);
    await page.eval(`t.value='outer draft';t.focus();x=f.contentDocument.getElementById('x');x.value='${BROKEN}';x.focus();x.select()`);
    await sleep(200);
    expect(await replace(page, "inner", BROKEN)).toMatchObject({ replaced: false });
    expect(await value(page)).toBe("outer draft");
    const frameId = await browser.panel.eval(
      `chrome.scripting.executeScript({target:{tabId:${page.tabId},allFrames:true},func:()=>location.href}).then(r=>r.find(x=>x.result==='about:srcdoc').frameId)`
    );
    const reply = await browser.message({ type: "PANEL_REPAIR_TAB_TEXT", tabId: page.tabId, frameId, scope: "selection" });
    expect(reply).toMatchObject({ replaced: true });
    expect(await page.eval("x.value")).toBe(FIXED);
    expect(await value(page)).toBe("outer draft");
  });

  it("repairs a rich editor without losing its formatting", async () => {
    const page = await browser.open("/rich");
    await browser.live(page, "phonetic-v1", false);
    await page.eval("ce.focus()");
    const before: string = await page.eval("ce.innerHTML");
    await openInspect(page);
    await browser.panel.eval("document.getElementById('ins-repair-btn').click()");
    const after = await until(() => page.eval("ce.innerHTML"), (html) => html !== before);
    expect(after).toBe(before.replace(BROKEN, FIXED));
  });

  it("does not repair one tab with text read from another", async () => {
    const a = await browser.open("/");
    const b = await browser.open("/");
    await browser.live(a, "phonetic-v1", false);
    await browser.live(b, "phonetic-v1", false);
    await a.eval(`t.value='A ${BROKEN}';t.focus()`);
    await b.eval("t.value='draft in B';t.focus()");
    await openInspect(a);
    expect(await inspectShows()).toBe(`A ${BROKEN}`);
    await b.send("Page.bringToFront");
    await sleep(100);
    await browser.panel.eval("document.getElementById('ins-repair-btn').click()");
    await sleep(800);
    expect(await value(b)).toBe("draft in B");
  });

  it("follows a right-click handoff while already open, and keeps focus while typing in Fix Text", async () => {
    const page = await browser.open("/");
    await browser.live(page, "phonetic-v1", false);
    await browser.panel.eval("document.getElementById('tab-live').click()");
    await browser.focus(page);
    await browser.panel.eval(
      `chrome.storage.session.set({handoff_latest:{requestId:'1',tabId:${page.tabId},frameId:0,action:'convert',text:'SELECTED',editable:true,createdAt:Date.now()}})`
    );
    const shown = () => browser.panel.eval("document.getElementById('fix-input').value+'|'+document.getElementById('view-fix').style.display");
    expect(await until(shown, (v) => v === "SELECTED|flex", 3000)).toBe("SELECTED|flex");
    await browser.focus(browser.panel);
    await browser.panel.eval("document.getElementById('fix-input').value='';document.getElementById('fix-input').focus()");
    await browser.panel.type("abc def", 150);
    expect(await browser.panel.eval("document.getElementById('fix-input').value")).toBe("abc def");
  });
});

describe("tab state", { timeout: 60_000 }, () => {
  it("reports what the page is really doing after the worker stops and after a reload", async () => {
    const page = await openLive();
    await browser.stopWorker();
    expect((await browser.liveState(page)).enabled).toBe(true);
    await page.send("Page.reload");
    await sleep(1200);
    expect((await browser.liveState(page)).enabled).toBe(false);
    expect(await browser.message({ type: "TOGGLE_LIVE_TYPING", tabId: page.tabId })).toMatchObject({ enabled: true });
  });

  it("does not switch an always-on site back on after an in-page navigation", async () => {
    const originPattern = "http://127.0.0.1/*";
    const page = await browser.open("/");
    await browser.message({ type: "SET_SITE_ALWAYS_ON", originPattern, enabled: true });
    try {
      await page.send("Page.reload");
      expect((await until(() => browser.liveState(page), (s) => s.enabled)).enabled).toBe(true);
      await browser.live(page, "phonetic-v1", false);
      await page.eval("history.pushState({},'','/?x=2')");
      await sleep(1200);
      expect((await browser.liveState(page)).enabled).toBe(false);
    } finally {
      await browser.message({ type: "SET_SITE_ALWAYS_ON", originPattern, enabled: false });
    }
  });

  it("cannot be detected by a page that asks for a file under the extension's store ID", async () => {
    const page = await browser.open("/");
    const file = `chrome-extension://${browser.extensionId}/fonts/noto-sans-tamil-tamil-400-normal.woff2`;
    expect(await page.eval(`fetch(${JSON.stringify(file)}).then(()=>"found",()=>"blocked")`)).toBe("blocked");
  });

  it.each(["/", "/csp"])("loads the bundled Tamil font on %s", async (path) => {
    const page = await browser.open(path);
    await browser.message({ type: "SET_SITE_FONT_FIX", tabId: page.tabId, originPattern: "http://127.0.0.1/*", enabled: true });
    const loaded = () => page.eval("[...document.fonts].filter(f=>f.family.includes('TamilToolkitNoto')&&f.status==='loaded').length");
    expect(await until(loaded, (n) => n > 0, 4000)).toBeGreaterThan(0);
    expect(await page.eval("getComputedStyle(ta).fontFamily")).toContain("TamilToolkitNoto");
  });
});

describe("without access to the tab", { timeout: 60_000 }, () => {
  it("says it could not switch on instead of showing ON", async () => {
    const plain = await Browser.launch(pages, { hostAccess: false });
    try {
      const page = await plain.open("/");
      expect(await plain.live(page, "phonetic-v1")).toMatchObject({ ok: false, reason: "unreachable" });
      expect((await plain.liveState(page)).enabled).toBe(false);
      expect(await plain.panel.eval(`chrome.action.getBadgeText({tabId:${page.tabId}})`)).toBe("");
    } finally {
      await plain.close();
    }
  });
});
