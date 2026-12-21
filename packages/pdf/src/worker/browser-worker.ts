import {
  collectTransferables,
  dispatchWorkerOp,
  serializeWorkerError,
} from "./index.js";

export { collectTransferables, dispatchWorkerOp, serializeWorkerError };

type WorkerMsg = {
  readonly id: number;
  readonly op: string;
  readonly payload: unknown;
};

type WorkerScope = {
  onmessage?: ((ev: MessageEvent<WorkerMsg>) => void) | null | undefined;
  postMessage?: (msg: unknown, transfer?: Transferable[]) => void;
};

const scope = globalThis as unknown as WorkerScope;
const isWorkerGlobal =
  typeof (globalThis as { WorkerGlobalScope?: unknown }).WorkerGlobalScope ===
    "function" &&
  globalThis instanceof
    (
      globalThis as unknown as {
        WorkerGlobalScope: new (...args: unknown[]) => object;
      }
    ).WorkerGlobalScope;

if (isWorkerGlobal && typeof scope.postMessage === "function") {
  scope.onmessage = async (ev: MessageEvent<WorkerMsg>): Promise<void> => {
    const data = ev?.data;
    if (data === null || typeof data !== "object") {
      return;
    }
    const { id, op, payload } = data;
    if (typeof id !== "number" || typeof op !== "string") {
      return;
    }
    try {
      const result = await dispatchWorkerOp(op, payload);
      const transfer = collectTransferables(result);
      if (transfer.length > 0) {
        scope.postMessage?.({ id, ok: true, result }, transfer);
      } else {
        scope.postMessage?.({ id, ok: true, result });
      }
    } catch (err) {
      scope.postMessage?.({
        id,
        ok: false,
        error: serializeWorkerError(err),
      });
    }
  };
}
