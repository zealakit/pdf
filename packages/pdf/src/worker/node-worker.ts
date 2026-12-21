import {
  collectTransferables,
  dispatchWorkerOp,
  serializeWorkerError,
} from "./index.js";

export { collectTransferables, dispatchWorkerOp, serializeWorkerError };

type NodeMsg = {
  readonly id: number;
  readonly op: string;
  readonly payload: unknown;
};

const wtSpec = "node:worker_threads";

void (async () => {
  const { parentPort } = (await import(/* @vite-ignore */ wtSpec)) as {
    readonly parentPort?:
      | {
          on: (ev: string, fn: (msg: NodeMsg) => void) => void;
          postMessage: (msg: unknown, transferList?: ArrayBuffer[]) => void;
        }
      | null
      | undefined;
  };
  if (parentPort == null) {
    return;
  }
  parentPort.on("message", async (msg: NodeMsg) => {
    if (msg === null || typeof msg !== "object") {
      return;
    }
    const { id, op, payload } = msg;
    if (typeof id !== "number" || typeof op !== "string") {
      return;
    }
    try {
      const result = await dispatchWorkerOp(op, payload);
      const transfer = collectTransferables(result);
      if (transfer.length > 0) {
        parentPort.postMessage({ id, ok: true, result }, transfer);
      } else {
        parentPort.postMessage({ id, ok: true, result });
      }
    } catch (err) {
      parentPort.postMessage({
        id,
        ok: false,
        error: serializeWorkerError(err),
      });
    }
  });
})();
