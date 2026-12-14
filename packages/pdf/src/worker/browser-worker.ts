import { PdfError } from "../types.js";
import { collectTransferables, dispatchWorkerOp } from "./index.js";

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

if (typeof scope.postMessage === "function") {
  scope.onmessage = async (ev: MessageEvent<WorkerMsg>): Promise<void> => {
    const { id, op, payload } = ev.data;
    try {
      const result = await dispatchWorkerOp(op, payload);
      const transfer = collectTransferables(result);
      if (transfer.length > 0) {
        scope.postMessage?.({ id, ok: true, result }, transfer);
      } else {
        scope.postMessage?.({ id, ok: true, result });
      }
    } catch (err) {
      if (err instanceof PdfError) {
        scope.postMessage?.({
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
        scope.postMessage?.({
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
  };
}
