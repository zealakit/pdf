import {
  PdfError,
  type PdfDomain,
  type PdfErrorCode,
  type PdfRuntimeConfig,
} from "./types.js";
import { dispatchWorkerOp } from "./worker/index.js";

export type PriorityLane = 0 | 1 | 2 | 3;

type QueuedJob = {
  readonly id: number;
  readonly priority: PriorityLane;
  readonly seq: number;
  readonly op: string;
  readonly payload: unknown;
  readonly signal: AbortSignal | undefined;
  readonly resolve: (val: unknown) => void;
  readonly reject: (err: unknown) => void;
};

let runtimeConfig: PdfRuntimeConfig = {
  worker: "auto",
  maxWorkers: 2,
  idleTimeoutMs: 30_000,
};

let nextJobId = 1;
let nextSeq = 1;
const queue: QueuedJob[] = [];
const disposedHandles = new Set<number>();
const trappedHandles = new Set<number>();
const handleWorkerMap = new Map<number, number>();
const handleBytesMap = new Map<number, Uint8Array>();
let activeCount = 0;

export function setHandleBytes(handleId: number, bytes: Uint8Array): void {
  handleBytesMap.set(handleId, bytes);
}

export function getHandleBytes(handleId: number): Uint8Array | undefined {
  return handleBytesMap.get(handleId);
}

export function configurePdfRuntime(config: PdfRuntimeConfig): void {
  runtimeConfig = { ...runtimeConfig, ...config };
}

export function getRuntimeConfig(): PdfRuntimeConfig {
  return runtimeConfig;
}

export function markHandlePinned(handleId: number, workerSlot = 0): void {
  disposedHandles.delete(handleId);
  trappedHandles.delete(handleId);
  handleWorkerMap.set(handleId, workerSlot);
}

export function markHandleDisposed(handleId: number): void {
  disposedHandles.add(handleId);
  handleWorkerMap.delete(handleId);
  handleBytesMap.delete(handleId);
}

export function simulateWorkerTrapForWorker(workerSlot = 0): void {
  for (const [hid, slot] of handleWorkerMap.entries()) {
    if (slot === workerSlot) {
      trappedHandles.add(hid);
      disposedHandles.add(hid);
      handleWorkerMap.delete(hid);
    }
  }
}

export function assertHandleActive(handleId: number): void {
  if (trappedHandles.has(handleId)) {
    throw new PdfError(
      "PDF1004_WASM_TRAP",
      "runtime",
      `Worker handling PDF handle ${handleId} trapped and was respawned.`,
      false,
      { handleId },
    );
  }
  if (disposedHandles.has(handleId)) {
    throw new PdfError(
      "PDF1008_HANDLE_DISPOSED",
      "runtime",
      `PDF document handle ${handleId} has been disposed.`,
      false,
      { handleId },
    );
  }
}

export async function disposePdfWorkers(): Promise<void> {
  while (queue.length > 0) {
    const job = queue.shift();
    job?.reject(
      new PdfError("PDF1005_ABORTED", "runtime", "PDF workers disposed.", true),
    );
  }
  handleWorkerMap.clear();
}

export function schedulePdfOp<T>(
  op: string,
  payload: unknown,
  priority: PriorityLane = 2,
  signal?: AbortSignal,
): Promise<T> {
  if (signal?.aborted) {
    return Promise.reject(
      new PdfError(
        "PDF1005_ABORTED",
        "runtime",
        "Operation aborted before scheduling.",
        true,
      ),
    );
  }

  return new Promise<T>((resolve, reject) => {
    const job: QueuedJob = {
      id: nextJobId++,
      priority,
      seq: nextSeq++,
      op,
      payload,
      signal,
      resolve: resolve as (val: unknown) => void,
      reject,
    };

    if (signal !== undefined) {
      const onAbort = (): void => {
        const idx = queue.indexOf(job);
        if (idx !== -1) {
          queue.splice(idx, 1);
          reject(
            new PdfError(
              "PDF1005_ABORTED",
              "runtime",
              "Operation aborted.",
              true,
            ),
          );
        }
      };
      signal.addEventListener("abort", onAbort, { once: true });
    }

    queue.push(job);
    queue.sort((a, b) =>
      a.priority !== b.priority ? a.priority - b.priority : a.seq - b.seq,
    );
    void drainQueue();
  });
}

async function drainQueue(): Promise<void> {
  const maxConc = runtimeConfig.maxWorkers ?? 2;
  while (activeCount < maxConc && queue.length > 0) {
    const job = queue.shift();
    if (job === undefined) {
      break;
    }
    if (job.signal?.aborted) {
      job.reject(
        new PdfError("PDF1005_ABORTED", "runtime", "Operation aborted.", true),
      );
      continue;
    }
    activeCount++;
    void executeJob(job).finally(() => {
      activeCount--;
      void drainQueue();
    });
  }
}

async function executeJob(job: QueuedJob): Promise<void> {
  try {
    const result = await dispatchWorkerOp(job.op, job.payload);
    if (job.signal?.aborted) {
      job.reject(
        new PdfError("PDF1005_ABORTED", "runtime", "Operation aborted.", true),
      );
      return;
    }
    job.resolve(result);
  } catch (err) {
    if (err instanceof PdfError) {
      job.reject(err);
      return;
    }
    const msg = err instanceof Error ? err.message : String(err);
    job.reject(
      new PdfError(
        "PDF1004_WASM_TRAP" as PdfErrorCode,
        "runtime" as PdfDomain,
        msg,
        false,
      ),
    );
  }
}
