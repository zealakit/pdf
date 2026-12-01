import { parentPort } from "node:worker_threads";

import {
  dispatchWorkerOp,
  serializeWorkerError,
  type WorkerRequest,
} from "./index.js";

if (parentPort !== null) {
  parentPort.on("message", async (msg: WorkerRequest) => {
    const { id, op, payload } = msg;
    try {
      const result = await dispatchWorkerOp(op, payload);
      if (result instanceof Uint8Array) {
        const copy = new Uint8Array(result);
        parentPort?.postMessage({ id, ok: true, result: copy }, [copy.buffer]);
      } else {
        parentPort?.postMessage({ id, ok: true, result });
      }
    } catch (err) {
      parentPort?.postMessage({
        id,
        ok: false,
        error: serializeWorkerError(err),
      });
    }
  });
}
