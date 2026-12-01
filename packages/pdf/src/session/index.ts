import { openPdf } from "../api.js";
import {
  PdfError,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfInput,
  type PdfInspection,
  type PdfOpenOptions,
} from "../types.js";
import { normalizePdfInput } from "../wasm-bridge.js";

export type PdfHistory = {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly index: number;
  readonly length: number;
  readonly totalBytes: number;
  readonly current: () => Uint8Array;
  readonly peekUndo: () => Uint8Array | undefined;
  readonly peekRedo: () => Uint8Array | undefined;
  readonly push: (bytes: Uint8Array) => void;
  readonly undo: () => Uint8Array | undefined;
  readonly redo: () => Uint8Array | undefined;
  readonly clear: (initialBytes?: Uint8Array) => void;
};

export function createPdfHistory(
  initialBytes: Uint8Array,
  maxSnapshots = 30,
  maxBytes = 128 * 1024 * 1024,
): PdfHistory {
  const snapshots: Uint8Array[] = [initialBytes.slice()];
  let cursor = 0;
  let totalBytes = initialBytes.byteLength;
  const limit = Math.max(1, maxSnapshots);
  const byteLimit = Math.max(initialBytes.byteLength, maxBytes);

  return {
    get canUndo(): boolean {
      return cursor > 0;
    },
    get canRedo(): boolean {
      return cursor < snapshots.length - 1;
    },
    get index(): number {
      return cursor;
    },
    get length(): number {
      return snapshots.length;
    },
    get totalBytes(): number {
      return totalBytes;
    },
    current(): Uint8Array {
      return (snapshots[cursor] ?? new Uint8Array(0)).slice();
    },
    peekUndo(): Uint8Array | undefined {
      return cursor > 0 ? snapshots[cursor - 1]?.slice() : undefined;
    },
    peekRedo(): Uint8Array | undefined {
      return cursor < snapshots.length - 1
        ? snapshots[cursor + 1]?.slice()
        : undefined;
    },
    push(bytes: Uint8Array): void {
      const removed = snapshots.splice(cursor + 1);
      for (const r of removed) {
        totalBytes -= r.byteLength;
      }
      const copy = bytes.slice();
      snapshots.push(copy);
      totalBytes += copy.byteLength;
      while (
        snapshots.length > 1 &&
        (snapshots.length > limit || totalBytes > byteLimit)
      ) {
        const evicted = snapshots.shift();
        if (evicted !== undefined) {
          totalBytes -= evicted.byteLength;
        }
      }
      cursor = snapshots.length - 1;
    },
    undo(): Uint8Array | undefined {
      if (cursor <= 0) {
        return undefined;
      }
      cursor -= 1;
      return snapshots[cursor];
    },
    redo(): Uint8Array | undefined {
      if (cursor >= snapshots.length - 1) {
        return undefined;
      }
      cursor += 1;
      return snapshots[cursor];
    },
    clear(resetBytes?: Uint8Array): void {
      const base =
        resetBytes?.slice() ?? snapshots[cursor] ?? new Uint8Array(0);
      snapshots.splice(0, snapshots.length, base);
      totalBytes = base.byteLength;
      cursor = 0;
    },
  };
}

export async function reloadFromBytes(
  handle: PdfDocumentHandle,
  bytes: PdfInput,
  options?: PdfOpenOptions,
): Promise<PdfInspection> {
  if (handle.reloadFromBytes !== undefined) {
    return handle.reloadFromBytes(bytes, options);
  }
  throw new PdfError(
    "PDF1004_WASM_TRAP",
    "runtime",
    "Document handle does not support reloadFromBytes.",
    false,
  );
}

export type PdfSession = {
  readonly handle: PdfDocumentHandle;
  readonly history: PdfHistory;
  readonly getBytes: () => Uint8Array;
  readonly commitBytes: (
    nextBytes: Uint8Array,
    options?: PdfOpenOptions,
  ) => Promise<PdfInspection>;
  readonly undo: (options?: PdfOpenOptions) => Promise<PdfInspection | null>;
  readonly redo: (options?: PdfOpenOptions) => Promise<PdfInspection | null>;
  readonly authenticate: (
    password: string,
    options?: PdfCallOptions,
  ) => Promise<PdfInspection>;
  readonly dispose: () => Promise<void>;
  readonly [Symbol.asyncDispose]: () => Promise<void>;
};

export async function createPdfSession(
  input: PdfInput,
  options?: PdfOpenOptions & {
    readonly maxHistory?: number | undefined;
    readonly maxHistoryBytes?: number | undefined;
  },
): Promise<PdfSession> {
  const initialBytes = await normalizePdfInput(input);
  const handle = await openPdf(initialBytes, options);
  const history = createPdfHistory(
    initialBytes,
    options?.maxHistory ?? 30,
    options?.maxHistoryBytes ?? 128 * 1024 * 1024,
  );
  let pending: Promise<unknown> = Promise.resolve();

  const serialize = <T>(fn: () => Promise<T>): Promise<T> => {
    const next = pending.then(fn, fn);
    pending = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  };

  return {
    handle,
    history,
    getBytes(): Uint8Array {
      return history.current();
    },
    commitBytes(
      nextBytes: Uint8Array,
      reloadOpts?: PdfOpenOptions,
    ): Promise<PdfInspection> {
      return serialize(async () => {
        const inspection = await reloadFromBytes(handle, nextBytes, reloadOpts);
        history.push(nextBytes);
        return inspection;
      });
    },
    undo(reloadOpts?: PdfOpenOptions): Promise<PdfInspection | null> {
      return serialize(async () => {
        const prev = history.peekUndo();
        if (prev === undefined) {
          return null;
        }
        const inspection = await reloadFromBytes(handle, prev, reloadOpts);
        history.undo();
        return inspection;
      });
    },
    redo(reloadOpts?: PdfOpenOptions): Promise<PdfInspection | null> {
      return serialize(async () => {
        const next = history.peekRedo();
        if (next === undefined) {
          return null;
        }
        const inspection = await reloadFromBytes(handle, next, reloadOpts);
        history.redo();
        return inspection;
      });
    },
    authenticate(
      password: string,
      callOpts?: PdfCallOptions,
    ): Promise<PdfInspection> {
      return serialize(async () => {
        if (handle.authenticate !== undefined) {
          return handle.authenticate(password, callOpts);
        }
        throw new PdfError(
          "PDF1004_WASM_TRAP",
          "runtime",
          "Document handle does not support authenticate.",
          false,
        );
      });
    },
    dispose(): Promise<void> {
      return serialize(() => handle.dispose());
    },
    [Symbol.asyncDispose](): Promise<void> {
      return serialize(() => handle.dispose());
    },
  };
}
