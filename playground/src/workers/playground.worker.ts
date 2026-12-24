import { init } from "tamil-toolkit/web";
import * as tt from "tamil-toolkit/web";
import { BatchInputError, decodeBatchFile } from "../lib/batch-decode";

let ready: Promise<unknown> | null = null;

function ensureReady() {
  ready ??= init().catch((err: unknown) => {
    ready = null;
    throw err;
  });
  return ready;
}

self.onmessage = async (e: MessageEvent) => {
  const data = e.data;
  if (!data) return;

  try {
    await ensureReady();

    if (data.type === "INIT") {
      self.postMessage({ type: "INIT_SUCCESS" });
      return;
    }

    if (data.type === "EXECUTE") {
      const result = tt.execute({ op: data.op, input: data.input });
      self.postMessage({ type: "EXECUTE_COMPLETE", jobId: data.jobId, result });
      return;
    }

    if (data.type === "BATCH_CONVERT_FILE") {
      const { jobId, bytes, targetCodec } = data;
      const t0 = performance.now();
      const { codec, text } = decodeBatchFile(new Uint8Array(bytes), targetCodec, (percent) =>
        self.postMessage({ type: "BATCH_PROGRESS", jobId, percent })
      );
      self.postMessage({
        type: "BATCH_COMPLETE",
        jobId,
        detectedCodec: codec,
        convertedText: text,
        durationMs: performance.now() - t0,
      });
    }
  } catch (err: unknown) {
    self.postMessage({
      type: data.type === "EXECUTE" ? "EXECUTE_ERROR" : "BATCH_ERROR",
      jobId: data.jobId,
      code: err instanceof BatchInputError ? err.code : undefined,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
