import { tt } from "./engine";

let workerInstance: Worker | null = null;
let execCounter = 0;

function getWorker(): Worker {
  if (!workerInstance) {
    workerInstance = new Worker(
      new URL("../workers/playground.worker.ts", import.meta.url),
      { type: "module" }
    );
  }
  return workerInstance;
}

/** A worker that raised an error cannot be trusted to answer; replace it. */
function discardWorker(worker: Worker): void {
  worker.terminate();
  if (workerInstance === worker) workerInstance = null;
}

export class BatchConvertError extends Error {
  constructor(message: string, readonly code?: string) {
    super(message);
    this.name = "BatchConvertError";
  }
}

export interface BatchConvertResult {
  jobId: string;
  detectedCodec: string;
  convertedText: string;
  durationMs: number;
}

export function runBatchConvert(
  jobId: string,
  bytes: ArrayBuffer,
  targetCodec: string = "auto",
  onProgress?: (percent: number) => void
): Promise<BatchConvertResult> {
  return new Promise((resolve, reject) => {
    const worker = getWorker();

    const cleanup = () => {
      worker.removeEventListener("message", handler);
      worker.removeEventListener("error", handleError);
    };

    const handler = (e: MessageEvent) => {
      const data = e.data;
      if (!data || data.jobId !== jobId) return;

      if (data.type === "BATCH_PROGRESS") {
        onProgress?.(data.percent);
      } else if (data.type === "BATCH_COMPLETE") {
        cleanup();
        resolve({
          jobId: data.jobId,
          detectedCodec: data.detectedCodec,
          convertedText: data.convertedText,
          durationMs: data.durationMs
        });
      } else if (data.type === "BATCH_ERROR") {
        cleanup();
        reject(new BatchConvertError(data.error, data.code));
      }
    };

    const handleError = (event: Event) => {
      cleanup();
      discardWorker(worker);
      reject(new BatchConvertError((event as ErrorEvent).message || "Worker runtime error"));
    };

    worker.addEventListener("message", handler);
    worker.addEventListener("error", handleError);
    worker.postMessage(
      { type: "BATCH_CONVERT_FILE", jobId, bytes, targetCodec },
      [bytes]
    );
  });
}

export async function runWorkerExecute<T>(op: string, input: unknown): Promise<T> {
  if (typeof Worker === "undefined") {
    return tt.execute({ op, input }) as T;
  }

  const jobId = `exec_${++execCounter}_${Date.now()}`;
  return new Promise<T>((resolve, reject) => {
    const worker = getWorker();

    const cleanup = () => {
      worker.removeEventListener("message", handleMessage);
      worker.removeEventListener("error", handleError);
    };

    const handleMessage = (e: MessageEvent) => {
      const data = e.data;
      if (!data || data.jobId !== jobId) return;

      if (data.type === "EXECUTE_COMPLETE") {
        cleanup();
        resolve(data.result as T);
      } else if (data.type === "EXECUTE_ERROR") {
        cleanup();
        reject(new Error(data.error || "Worker execution error"));
      }
    };

    const handleError = (err: ErrorEvent) => {
      cleanup();
      discardWorker(worker);
      reject(new Error(err.message || "Worker runtime error"));
    };

    worker.addEventListener("message", handleMessage);
    worker.addEventListener("error", handleError);
    worker.postMessage({
      type: "EXECUTE",
      jobId,
      op,
      input,
    });
  });
}
