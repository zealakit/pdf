import {
  dispatchWorkerOp,
  serializeWorkerError,
  type WorkerRequest,
} from "./index.js";

type WorkerSelfScope = {
  onmessage: ((ev: MessageEvent<WorkerRequest>) => void) | null;
  postMessage: (msg: unknown, transfer?: Transferable[]) => void;
};

const scope = globalThis as unknown as WorkerSelfScope;

if (typeof scope.postMessage === "function") {
  scope.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
    const { id, op, payload } = ev.data;
    try {
      const result = await dispatchWorkerOp(op, payload);
      if (result instanceof Uint8Array) {
        const copy = new Uint8Array(result);
        scope.postMessage({ id, ok: true, result: copy }, [copy.buffer]);
      } else {
        scope.postMessage({ id, ok: true, result });
      }
    } catch (err) {
      scope.postMessage({ id, ok: false, error: serializeWorkerError(err) });
    }
  };
}
