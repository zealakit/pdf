import { PdfError } from "../types.js";
import { collectTransferables, dispatchWorkerOp } from "./index.js";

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
    const { id, op, payload } = msg;
    try {
      const result = await dispatchWorkerOp(op, payload);
      const transfer = collectTransferables(result);
      if (transfer.length > 0) {
        parentPort.postMessage({ id, ok: true, result }, transfer);
      } else {
        parentPort.postMessage({ id, ok: true, result });
      }
    } catch (err) {
      if (err instanceof PdfError) {
        parentPort.postMessage({
          id,
          ok: false,
          error: {
            code: err.code,
            domain: err.domain,
            message: err.message,
            recoverable: err.recoverable,
            details: err.details,
          },
        });
      } else {
        parentPort.postMessage({
          id,
          ok: false,
          error: {
            code: "PDF1004_WASM_TRAP",
            domain: "runtime",
            message: err instanceof Error ? err.message : String(err),
            recoverable: false,
          },
        });
      }
    }
  });
})();
