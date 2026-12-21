import {
  PdfError,
  type PdfDomain,
  type PdfErrorCode,
  type PdfRuntimeConfig,
} from "./types.js";
import { getSerializableWasmInitOptions } from "./wasm-bridge.js";
import { dispatchWorkerOp } from "./worker/index.js";

export type PriorityLane = 0 | 1 | 2 | 3;

type QueuedJob = {
  readonly id: number;
  readonly priority: PriorityLane;
  readonly seq: number;
  readonly run: () => Promise<unknown>;
  readonly signal: AbortSignal | undefined;
  readonly cleanupAbort: (() => void) | undefined;
  readonly resolve: (val: unknown) => void;
  readonly reject: (err: unknown) => void;
};

type PooledWorker = {
  readonly slot: number;
  readonly getInflight: () => number;
  readonly call: (op: string, payload: unknown) => Promise<unknown>;
  readonly terminate: () => Promise<unknown> | void;
};

let runtimeConfig: PdfRuntimeConfig = {
  worker: "auto",
  maxWorkers: 2,
  idleTimeoutMs: 30_000,
};

const activeWorkers = new Set<PooledWorker>();
const workerSlotPromises = new Map<number, Promise<PooledWorker | null>>();
let idleTimer: ReturnType<typeof setTimeout> | null = null;
let totalInflight = 0;
let disposeEpoch = 0;

function clearIdleTimer(): void {
  if (idleTimer !== null) {
    clearTimeout(idleTimer);
    idleTimer = null;
  }
}

function getTransferList(op: string, payload: unknown): ArrayBuffer[] {
  if (
    (op === "open" || op === "reload") &&
    payload !== null &&
    typeof payload === "object"
  ) {
    const p = payload as {
      readonly transferInput?: unknown;
      readonly bytes?: unknown;
    };
    if (
      p.transferInput === true &&
      p.bytes instanceof Uint8Array &&
      p.bytes.buffer instanceof ArrayBuffer &&
      p.bytes.buffer.byteLength > 0
    ) {
      return [p.bytes.buffer];
    }
  }
  return [];
}

const queue: QueuedJob[] = [];
const handleWorkerMap = new Map<number, number>();

function scheduleIdleTermination(): void {
  clearIdleTimer();
  const timeoutMs = runtimeConfig.idleTimeoutMs;
  if (
    timeoutMs === undefined ||
    timeoutMs <= 0 ||
    !Number.isFinite(timeoutMs) ||
    activeWorkers.size === 0 ||
    totalInflight > 0 ||
    handleWorkerMap.size > 0 ||
    queue.length > 0
  ) {
    return;
  }
  idleTimer = setTimeout(() => {
    idleTimer = null;
    if (
      totalInflight === 0 &&
      handleWorkerMap.size === 0 &&
      queue.length === 0
    ) {
      void disposePdfWorkers();
    }
  }, timeoutMs);
  if (
    typeof idleTimer === "object" &&
    idleTimer !== null &&
    "unref" in idleTimer
  ) {
    (idleTimer as { readonly unref: () => void }).unref();
  }
}

async function getOrCreateWorkerAtSlot(
  slot: number,
): Promise<PooledWorker | null> {
  if (runtimeConfig.worker === false) {
    return null;
  }
  const existing = workerSlotPromises.get(slot);
  if (existing !== undefined) {
    return existing;
  }
  const spawnEpoch = disposeEpoch;
  const promise = (async (): Promise<PooledWorker | null> => {
    let reqId = 1;
    let slotInflight = 0;
    const inflight = new Map<
      number,
      {
        readonly resolve: (v: unknown) => void;
        readonly reject: (e: unknown) => void;
      }
    >();

    const handleWorkerMessage = (msg: {
      readonly id: number;
      readonly ok: boolean;
      readonly result?: unknown;
      readonly error?: {
        readonly code: PdfErrorCode;
        readonly domain: PdfDomain;
        readonly message: string;
        readonly recoverable: boolean;
        readonly details?: Readonly<Record<string, unknown>> | undefined;
      };
    }): void => {
      const entry = inflight.get(msg.id);
      if (entry === undefined) {
        return;
      }
      inflight.delete(msg.id);
      if (msg.ok) {
        entry.resolve(msg.result);
      } else {
        const e = msg.error;
        entry.reject(
          new PdfError(
            e?.code ?? "PDF1004_WASM_TRAP",
            e?.domain ?? "runtime",
            e?.message ?? "Worker operation failed.",
            e?.recoverable ?? false,
            e?.details ?? {},
          ),
        );
      }
    };

    const rejectAllInflight = (err: PdfError): void => {
      for (const [, entry] of inflight) {
        entry.reject(err);
      }
      inflight.clear();
    };

    if (
      typeof runtimeConfig.workerFactory === "function" ||
      typeof Worker === "function"
    ) {
      try {
        const w =
          typeof runtimeConfig.workerFactory === "function"
            ? runtimeConfig.workerFactory()
            : new Worker(
                runtimeConfig.workerUrl ??
                  new URL("./worker/browser-worker.js", import.meta.url),
                { type: "module" },
              );
        const pooled: PooledWorker = {
          slot,
          getInflight: () => slotInflight,
          call: (op, payload) => {
            clearIdleTimer();
            totalInflight++;
            slotInflight++;
            return new Promise((resolve, reject) => {
              const id = reqId++;
              inflight.set(id, {
                resolve: (v) => {
                  totalInflight = Math.max(0, totalInflight - 1);
                  slotInflight = Math.max(0, slotInflight - 1);
                  resolve(v);
                  scheduleIdleTermination();
                },
                reject: (e) => {
                  totalInflight = Math.max(0, totalInflight - 1);
                  slotInflight = Math.max(0, slotInflight - 1);
                  reject(e);
                  scheduleIdleTermination();
                },
              });
              const transfer = getTransferList(op, payload);
              try {
                if (transfer.length > 0) {
                  w.postMessage({ id, op, payload }, transfer);
                } else {
                  w.postMessage({ id, op, payload });
                }
              } catch (err) {
                inflight.delete(id);
                totalInflight = Math.max(0, totalInflight - 1);
                slotInflight = Math.max(0, slotInflight - 1);
                scheduleIdleTermination();
                reject(err);
              }
            });
          },
          terminate: () => {
            rejectAllInflight(
              new PdfError(
                "PDF1005_ABORTED",
                "runtime",
                "PDF workers disposed.",
                true,
              ),
            );
            w.terminate();
          },
        };
        w.onmessage = (ev: MessageEvent) => {
          if (ev.data === null || typeof ev.data !== "object") {
            return;
          }
          handleWorkerMessage(
            ev.data as Parameters<typeof handleWorkerMessage>[0],
          );
        };
        w.onerror = (ev: ErrorEvent) => {
          activeWorkers.delete(pooled);
          if (workerSlotPromises.get(slot) === promise) {
            workerSlotPromises.delete(slot);
          }
          try {
            w.terminate();
          } catch {
            // Ignore worker termination failures
          }
          simulateWorkerTrapForWorker(slot);
          rejectAllInflight(
            new PdfError(
              "PDF1004_WASM_TRAP",
              "runtime",
              ev.message || "PDF worker crashed.",
              false,
            ),
          );
        };
        activeWorkers.add(pooled);
        const initOpts = getSerializableWasmInitOptions();
        if (initOpts !== undefined) {
          try {
            await pooled.call("init", { options: initOpts });
          } catch (initErr) {
            activeWorkers.delete(pooled);
            try {
              await pooled.terminate();
            } catch {
              // Ignore worker termination failures
            }
            throw initErr;
          }
        }
        if (spawnEpoch !== disposeEpoch) {
          activeWorkers.delete(pooled);
          workerSlotPromises.delete(slot);
          try {
            await pooled.terminate();
          } catch {
            // Ignore worker termination failures
          }
          return null;
        }
        return pooled;
      } catch (err) {
        if (runtimeConfig.worker === true) {
          throw err;
        }
        return null;
      }
    }

    if (
      typeof process !== "undefined" &&
      typeof process.versions?.node === "string"
    ) {
      try {
        const wtSpec = "node:worker_threads";
        const { Worker: NodeWorker } = (await import(
          /* @vite-ignore */ wtSpec
        )) as {
          readonly Worker: new (url: URL | string) => {
            on: (ev: string, fn: (arg: unknown) => void) => void;
            postMessage: (msg: unknown, transferList?: ArrayBuffer[]) => void;
            terminate: () => Promise<number>;
          };
        };
        const wUrl =
          runtimeConfig.workerUrl ??
          new URL("./worker/node-worker.js", import.meta.url);
        const w = new NodeWorker(wUrl);
        let terminating = false;
        const pooled: PooledWorker = {
          slot,
          getInflight: () => slotInflight,
          call: (op, payload) => {
            clearIdleTimer();
            totalInflight++;
            slotInflight++;
            return new Promise((resolve, reject) => {
              const id = reqId++;
              inflight.set(id, {
                resolve: (v) => {
                  totalInflight = Math.max(0, totalInflight - 1);
                  slotInflight = Math.max(0, slotInflight - 1);
                  resolve(v);
                  scheduleIdleTermination();
                },
                reject: (e) => {
                  totalInflight = Math.max(0, totalInflight - 1);
                  slotInflight = Math.max(0, slotInflight - 1);
                  reject(e);
                  scheduleIdleTermination();
                },
              });
              const transfer = getTransferList(op, payload);
              try {
                if (transfer.length > 0) {
                  w.postMessage({ id, op, payload }, transfer);
                } else {
                  w.postMessage({ id, op, payload });
                }
              } catch (err) {
                inflight.delete(id);
                totalInflight = Math.max(0, totalInflight - 1);
                slotInflight = Math.max(0, slotInflight - 1);
                scheduleIdleTermination();
                reject(err);
              }
            });
          },
          terminate: () => {
            terminating = true;
            rejectAllInflight(
              new PdfError(
                "PDF1005_ABORTED",
                "runtime",
                "PDF workers disposed.",
                true,
              ),
            );
            return w.terminate();
          },
        };
        w.on("message", (data: unknown) => {
          if (data === null || typeof data !== "object") {
            return;
          }
          handleWorkerMessage(
            data as Parameters<typeof handleWorkerMessage>[0],
          );
        });
        const onCrash = (reason: string): void => {
          activeWorkers.delete(pooled);
          if (workerSlotPromises.get(slot) === promise) {
            workerSlotPromises.delete(slot);
          }
          if (!terminating) {
            simulateWorkerTrapForWorker(slot);
            rejectAllInflight(
              new PdfError("PDF1004_WASM_TRAP", "runtime", reason, false),
            );
          }
        };
        w.on("error", (err: unknown) => {
          onCrash(err instanceof Error ? err.message : String(err));
        });
        w.on("exit", (code: unknown) => {
          onCrash(`PDF worker exited unexpectedly (code ${String(code)}).`);
        });
        activeWorkers.add(pooled);
        const initOpts = getSerializableWasmInitOptions();
        if (initOpts !== undefined) {
          try {
            await pooled.call("init", { options: initOpts });
          } catch (initErr) {
            activeWorkers.delete(pooled);
            try {
              await pooled.terminate();
            } catch {
              // Ignore worker termination failures
            }
            throw initErr;
          }
        }
        if (spawnEpoch !== disposeEpoch) {
          activeWorkers.delete(pooled);
          workerSlotPromises.delete(slot);
          try {
            await pooled.terminate();
          } catch {
            // Ignore worker termination failures
          }
          return null;
        }
        return pooled;
      } catch (err) {
        if (runtimeConfig.worker === true) {
          throw err;
        }
        return null;
      }
    }
    return null;
  })().catch((err: unknown) => {
    workerSlotPromises.delete(slot);
    if (runtimeConfig.worker === true) {
      throw err;
    }
    return null;
  });
  workerSlotPromises.set(slot, promise);
  return promise;
}

async function pickWorkerForOp(
  op: string,
  payload: unknown,
): Promise<PooledWorker | null> {
  if (runtimeConfig.worker === false) {
    return null;
  }
  const p =
    payload !== null && typeof payload === "object"
      ? (payload as Record<string, unknown>)
      : null;
  const hid =
    p !== null && typeof p["handleId"] === "number" ? p["handleId"] : null;
  if (hid !== null && handleWorkerMap.has(hid)) {
    return getOrCreateWorkerAtSlot(handleWorkerMap.get(hid) ?? 0);
  }
  if (
    op === "open" ||
    op === "merge" ||
    op === "diffPdfs" ||
    op === "embedPdfPages" ||
    (p !== null &&
      (typeof p["baseHandleId"] === "number" ||
        typeof p["revisedHandleId"] === "number" ||
        typeof p["targetHandleId"] === "number" ||
        typeof p["sourceHandleId"] === "number" ||
        Array.isArray(p["handleIds"])))
  ) {
    return getOrCreateWorkerAtSlot(0);
  }
  const maxWorkers = Math.max(1, runtimeConfig.maxWorkers ?? 2);
  let bestSlot = 0;
  if (workerSlotPromises.size < maxWorkers) {
    for (let s = 0; s < maxWorkers; s++) {
      if (!workerSlotPromises.has(s)) {
        bestSlot = s;
        break;
      }
    }
  } else {
    let bestInflight = Infinity;
    for (const w of activeWorkers) {
      const inf = w.getInflight();
      if (inf < bestInflight) {
        bestInflight = inf;
        bestSlot = w.slot;
      }
    }
  }
  return getOrCreateWorkerAtSlot(bestSlot);
}

let nextJobId = 1;
let nextSeq = 1;
const disposedHandles = new Set<number>();
const trappedHandles = new Set<number>();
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
  scheduleIdleTermination();
}

export function simulateWorkerTrapForWorker(workerSlot = 0): void {
  for (const [hid, slot] of handleWorkerMap.entries()) {
    if (slot === workerSlot) {
      trappedHandles.add(hid);
      disposedHandles.add(hid);
      handleWorkerMap.delete(hid);
      handleBytesMap.delete(hid);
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

export async function broadcastWorkerInit(): Promise<void> {
  const initOpts = getSerializableWasmInitOptions();
  if (initOpts === undefined || activeWorkers.size === 0) {
    return;
  }
  await Promise.all(
    Array.from(activeWorkers).map((worker) =>
      worker.call("init", { options: initOpts }).catch(() => undefined),
    ),
  );
}

export async function disposePdfWorkers(): Promise<void> {
  disposeEpoch++;
  clearIdleTimer();
  while (queue.length > 0) {
    const job = queue.shift();
    job?.cleanupAbort?.();
    job?.reject(
      new PdfError("PDF1005_ABORTED", "runtime", "PDF workers disposed.", true),
    );
  }
  workerSlotPromises.clear();
  for (const worker of activeWorkers) {
    try {
      await worker.terminate();
    } catch {
      // Ignore worker termination failures
    }
  }
  activeWorkers.clear();
  handleWorkerMap.clear();
  handleBytesMap.clear();
  disposedHandles.clear();
  trappedHandles.clear();
}

export function scheduleLaneTask<T>(
  priority: PriorityLane,
  signal: AbortSignal | undefined,
  run: () => Promise<T>,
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
    let cleanupAbort: (() => void) | undefined;
    const job: QueuedJob = {
      id: nextJobId++,
      priority,
      seq: nextSeq++,
      run,
      signal,
      cleanupAbort: () => cleanupAbort?.(),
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
      cleanupAbort = () => signal.removeEventListener("abort", onAbort);
    }

    queue.push(job);
    queue.sort((a, b) =>
      a.priority !== b.priority ? a.priority - b.priority : a.seq - b.seq,
    );
    void drainQueue();
  });
}

export function schedulePdfOp<T>(
  op: string,
  payload: unknown,
  priority: PriorityLane = 2,
  signal?: AbortSignal,
): Promise<T> {
  return scheduleLaneTask<T>(priority, signal, async () => {
    const worker = await pickWorkerForOp(op, payload);
    if (worker !== null) {
      return (await worker.call(op, payload)) as T;
    }
    return (await dispatchWorkerOp(op, payload)) as T;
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
      job.cleanupAbort?.();
      job.reject(
        new PdfError("PDF1005_ABORTED", "runtime", "Operation aborted.", true),
      );
      continue;
    }
    activeCount++;
    void executeJob(job).finally(() => {
      job.cleanupAbort?.();
      activeCount--;
      void drainQueue();
    });
  }
}

async function executeJob(job: QueuedJob): Promise<void> {
  try {
    const result = await job.run();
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
