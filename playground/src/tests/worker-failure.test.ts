import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SRC } from "./tsx-scan";

class FakeWorker extends EventTarget {
  static instances: FakeWorker[] = [];
  posted: { jobId: string }[] = [];
  terminated = false;
  constructor() {
    super();
    FakeWorker.instances.push(this);
  }
  postMessage(message: { jobId: string }) {
    this.posted.push(message);
  }
  terminate() {
    this.terminated = true;
  }
}

async function freshClient() {
  vi.resetModules();
  FakeWorker.instances = [];
  vi.stubGlobal("Worker", FakeWorker);
  return import("../lib/worker-client");
}

describe("worker failures", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("rejects a batch job when the worker dies, then starts a new worker", { timeout: 2000 }, async () => {
    const { runBatchConvert } = await freshClient();
    const first = runBatchConvert("a", new ArrayBuffer(1), "auto");
    FakeWorker.instances[0].dispatchEvent(new Event("error"));
    await expect(first).rejects.toThrow();
    expect(FakeWorker.instances[0].terminated).toBe(true);
    void runBatchConvert("b", new ArrayBuffer(1), "auto").catch(() => {});
    expect(FakeWorker.instances).toHaveLength(2);
  });

  it("answers a failed engine start with the reply type each caller listens for", () => {
    const worker = readFileSync(`${SRC}workers/playground.worker.ts`, "utf-8");
    expect(worker).toContain('data.type === "EXECUTE" ? "EXECUTE_ERROR" : "BATCH_ERROR"');
  });

  it("never reads an uploaded batch file as UTF-8 text", () => {
    const ui = readFileSync(`${SRC}components/developer-tools/BatchProcessor.tsx`, "utf-8");
    expect(ui).not.toContain("file.text()");
    expect(ui).toContain("file.arrayBuffer()");
  });
});
