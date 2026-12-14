import {
  PdfError,
  type PdfDomain,
  type PdfErrorCode,
  type PdfInput,
  type PdfWasmInitOptions,
} from "./types.js";

type WasmExports = {
  readonly memory: WebAssembly.Memory;
  readonly alloc_bytes: (len: number) => number;
  readonly dealloc_bytes: (ptr: number, len: number) => void;
  readonly result_header_ptr: () => number;
  readonly shrink_last_output?: (thresholdBytes: number) => void;
  readonly pdf_clear_binary_blobs?: () => void;
  readonly pdf_push_binary_blob?: (ptr: number, len: number) => number;
  readonly pdf_open: (
    ptr: number,
    len: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_close: (handleId: number) => number;
  readonly pdf_inspect: (handleId: number) => number;
  readonly pdf_extract_outline: (handleId: number) => number;
  readonly pdf_extract_text: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_search: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_extract_tables: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_split: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_merge: (
    handlesPtr: number,
    handlesLen: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_reorder: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_rotate: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_insert_blank: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_delete_pages: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_get_fields: (handleId: number) => number;
  readonly pdf_get_annotations: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_get_page_images: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_fill_form: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_apply_edits: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_generate: (specPtr: number, specLen: number) => number;
  readonly pdf_convert_html: (specPtr: number, specLen: number) => number;
  readonly pdf_convert_latex: (specPtr: number, specLen: number) => number;
  readonly pdf_diff_pdfs: (
    baseHandleId: number,
    revisedHandleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_optimize_pdf: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_sign_prepare: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_sign_finalize: (
    pdfPtr: number,
    pdfLen: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_verify_signatures_inspect: (handleId: number) => number;
  readonly pdf_embed_ocr: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_get_layers: (handleId: number) => number;
  readonly pdf_validate_archival: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_convert_pdf_a: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_export_html: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_export_markdown: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_export_latex: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_authenticate: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_reload: (
    handleId: number,
    ptr: number,
    len: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_get_page_boxes: (handleId: number, pageIndex: number) => number;
  readonly pdf_set_metadata: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_create_form_fields: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_set_encryption: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_remove_encryption: (handleId: number) => number;
  readonly pdf_embed_pdf_pages: (
    targetHandleId: number,
    sourceHandleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_measure_text: (
    fontPtr: number,
    fontLen: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_append_dss: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_doc_timestamp_prepare: (
    handleId: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
  readonly pdf_doc_timestamp_finalize: (
    pdfPtr: number,
    pdfLen: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
};

let coreExports: WasmExports | null = null;
let coreInitPromise: Promise<WasmExports> | null = null;
let configuredCoreSource:
  | WebAssembly.Module
  | BufferSource
  | URL
  | string
  | undefined;
let configuredRenderSource:
  | WebAssembly.Module
  | BufferSource
  | URL
  | string
  | undefined;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export function setCoreWasmSource(options?: PdfWasmInitOptions): void {
  if (options?.core !== undefined) {
    configuredCoreSource = options.core;
    coreExports = null;
    coreInitPromise = null;
  }
  if (options?.render !== undefined) {
    configuredRenderSource = options.render;
  }
}

export function getRenderWasmSource():
  | WebAssembly.Module
  | BufferSource
  | URL
  | string
  | undefined {
  return configuredRenderSource;
}

function serializeWasmSourceForWorker(
  source: WebAssembly.Module | BufferSource | URL | string | undefined,
): WebAssembly.Module | BufferSource | string | undefined {
  if (typeof URL === "function" && source instanceof URL) {
    return source.href;
  }
  return source;
}

export function getSerializableWasmInitOptions():
  | {
      readonly core?: WebAssembly.Module | BufferSource | string | undefined;
      readonly render?: WebAssembly.Module | BufferSource | string | undefined;
    }
  | undefined {
  if (
    configuredCoreSource === undefined &&
    configuredRenderSource === undefined
  ) {
    return undefined;
  }
  return {
    core: serializeWasmSourceForWorker(configuredCoreSource),
    render: serializeWasmSourceForWorker(configuredRenderSource),
  };
}

export async function normalizePdfInput(input: PdfInput): Promise<Uint8Array> {
  if (input instanceof Uint8Array) {
    return new Uint8Array(
      input.buffer,
      input.byteOffset,
      input.byteLength,
    ).slice();
  }
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input).slice();
  }
  if (typeof Blob !== "undefined" && input instanceof Blob) {
    const ab = await input.arrayBuffer();
    return new Uint8Array(ab);
  }
  throw new PdfError(
    "PDF1001_EMPTY_OR_TRUNCATED",
    "runtime",
    "Unsupported PDF input type.",
    false,
  );
}

async function loadWasmModule(
  source: WebAssembly.Module | BufferSource | URL | string | undefined,
): Promise<WebAssembly.Instance> {
  if (source instanceof WebAssembly.Module) {
    return WebAssembly.instantiate(source, {});
  }
  if (
    source !== undefined &&
    (ArrayBuffer.isView(source) || source instanceof ArrayBuffer)
  ) {
    const res = await WebAssembly.instantiate(source, {});
    return res.instance;
  }
  if (typeof source === "string") {
    if (source.startsWith("file://")) {
      const fsSpec = "node:fs/promises";
      const { readFile } = (await import(/* @vite-ignore */ fsSpec)) as {
        readonly readFile: (p: URL) => Promise<Uint8Array<ArrayBuffer>>;
      };
      const bytes = await readFile(new URL(source));
      const res = await WebAssembly.instantiate(bytes, {});
      return res.instance;
    }
    const resp = await fetch(source);
    if (!resp.ok) {
      throw new PdfError(
        "PDF1004_WASM_TRAP",
        "runtime",
        `Failed to fetch Wasm module (${resp.status}).`,
        false,
      );
    }
    const bytes = await resp.arrayBuffer();
    const res = await WebAssembly.instantiate(bytes, {});
    return res.instance;
  }
  const url =
    source instanceof URL
      ? source
      : new URL("../wasm/pdf_core_wasm.wasm", import.meta.url);

  if (url.protocol === "file:") {
    const fsSpec = "node:fs/promises";
    const { readFile } = (await import(/* @vite-ignore */ fsSpec)) as {
      readonly readFile: (p: URL) => Promise<Uint8Array<ArrayBuffer>>;
    };
    const bytes = await readFile(url);
    const res = await WebAssembly.instantiate(bytes, {});
    return res.instance;
  }

  const resp = await fetch(url);
  if (!resp.ok) {
    throw new PdfError(
      "PDF1004_WASM_TRAP",
      "runtime",
      `Failed to fetch Wasm module (${resp.status}).`,
      false,
    );
  }
  const bytes = await resp.arrayBuffer();
  const res = await WebAssembly.instantiate(bytes, {});
  return res.instance;
}

export async function ensureCoreWasm(): Promise<WasmExports> {
  if (coreExports !== null) {
    return coreExports;
  }
  if (coreInitPromise !== null) {
    return coreInitPromise;
  }
  coreInitPromise = loadWasmModule(configuredCoreSource)
    .then((instance) => {
      coreExports = instance.exports as unknown as WasmExports;
      return coreExports;
    })
    .catch((err: unknown) => {
      coreInitPromise = null;
      throw err;
    });
  return coreInitPromise;
}

type WasmErrorPayload = {
  readonly code: PdfErrorCode;
  readonly domain: PdfDomain;
  readonly recoverable: boolean;
  readonly message: string;
  readonly details?: Readonly<Record<string, unknown>> | undefined;
};

function readResult(exports: WasmExports): {
  readonly out: Uint8Array;
  readonly metaText: string;
} {
  const hdrPtr = exports.result_header_ptr();
  const view = new DataView(exports.memory.buffer, hdrPtr, 20);
  const status = view.getUint32(0, true);
  const outPtr = view.getUint32(4, true);
  const outLen = view.getUint32(8, true);
  const metaPtr = view.getUint32(12, true);
  const metaLen = view.getUint32(16, true);

  const metaBytes =
    metaLen > 0
      ? new Uint8Array(exports.memory.buffer, metaPtr, metaLen).slice()
      : new Uint8Array(0);
  const metaText = textDecoder.decode(metaBytes);

  try {
    if (status !== 0) {
      const parsed = JSON.parse(metaText) as WasmErrorPayload;
      throw new PdfError(
        parsed.code,
        parsed.domain,
        parsed.message,
        parsed.recoverable,
        parsed.details ?? {},
      );
    }

    const out =
      outLen > 0
        ? new Uint8Array(exports.memory.buffer, outPtr, outLen).slice()
        : new Uint8Array(0);
    return { out, metaText };
  } finally {
    exports.shrink_last_output?.(4 * 1024 * 1024);
  }
}

function withAlloc(
  exports: WasmExports,
  bytes: Uint8Array,
  fn: (ptr: number, len: number) => void,
): void {
  const len = bytes.byteLength;
  const ptr = len > 0 ? exports.alloc_bytes(len) : 0;
  if (len > 0 && ptr === 0) {
    throw new PdfError(
      "PDF1002_INPUT_TOO_LARGE",
      "runtime",
      `Wasm allocation failed for ${len} bytes.`,
      false,
    );
  }
  try {
    if (len > 0) {
      new Uint8Array(exports.memory.buffer, ptr, len).set(bytes);
    }
    fn(ptr, len);
  } finally {
    if (len > 0) {
      exports.dealloc_bytes(ptr, len);
    }
  }
}

export async function callCoreOpen(
  bytes: Uint8Array,
  optionsJson: unknown,
): Promise<{ readonly handleId: number; readonly pageCount: number }> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(optionsJson));
  let res: { readonly out: Uint8Array; readonly metaText: string } | undefined;
  withAlloc(exp, bytes, (bPtr, bLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_open(bPtr, bLen, oPtr, oLen);
      res = readResult(exp);
    });
  });
  return JSON.parse(res?.metaText ?? "{}") as {
    readonly handleId: number;
    readonly pageCount: number;
  };
}

export async function callCoreClose(handleId: number): Promise<void> {
  const exp = await ensureCoreWasm();
  exp.pdf_close(handleId);
  readResult(exp);
}

export async function callCoreHandleJson<T>(
  fnName:
    | "pdf_inspect"
    | "pdf_extract_outline"
    | "pdf_get_fields"
    | "pdf_verify_signatures_inspect"
    | "pdf_get_layers",
  handleId: number,
): Promise<T> {
  const exp = await ensureCoreWasm();
  exp[fnName](handleId);
  const { metaText } = readResult(exp);
  return JSON.parse(metaText) as T;
}

export async function callCoreHandleOptsJson<T>(
  fnName:
    | "pdf_extract_text"
    | "pdf_search"
    | "pdf_extract_tables"
    | "pdf_get_annotations"
    | "pdf_get_page_images"
    | "pdf_validate_archival",
  handleId: number,
  opts: unknown,
): Promise<T> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let metaText = "[]";
  withAlloc(exp, optsBytes, (oPtr, oLen) => {
    exp[fnName](handleId, oPtr, oLen);
    metaText = readResult(exp).metaText;
  });
  return JSON.parse(metaText) as T;
}

function encodeJsonWithBlobs(
  exp: WasmExports,
  value: unknown,
): { readonly bytes: Uint8Array; readonly cleanup: () => void } {
  const pushBlob = exp.pdf_push_binary_blob;
  const clearBlobs = exp.pdf_clear_binary_blobs;
  if (typeof pushBlob !== "function" || typeof clearBlobs !== "function") {
    return {
      bytes: textEncoder.encode(
        JSON.stringify(value, (_k, v) =>
          v instanceof Uint8Array ? Array.from(v) : v,
        ),
      ),
      cleanup: () => undefined,
    };
  }
  clearBlobs();
  let json: string;
  try {
    json = JSON.stringify(value, (_key, val) => {
      if (val instanceof Uint8Array) {
        let blobIdx = 0xffffffff;
        withAlloc(exp, val, (ptr, len) => {
          blobIdx = pushBlob(ptr, len);
        });
        if (blobIdx !== 0xffffffff) {
          return { __blob: blobIdx };
        }
        return Array.from(val);
      }
      return val;
    });
  } catch (err) {
    clearBlobs();
    throw err;
  }
  return {
    bytes: textEncoder.encode(json),
    cleanup: () => {
      clearBlobs();
    },
  };
}

export async function callCoreHandleOptsBytes(
  fnName:
    | "pdf_split"
    | "pdf_reorder"
    | "pdf_rotate"
    | "pdf_insert_blank"
    | "pdf_delete_pages"
    | "pdf_fill_form"
    | "pdf_apply_edits"
    | "pdf_embed_ocr"
    | "pdf_set_metadata"
    | "pdf_create_form_fields"
    | "pdf_set_encryption"
    | "pdf_append_dss",
  handleId: number,
  opts: unknown,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  const { bytes: optsBytes, cleanup } = encodeJsonWithBlobs(exp, opts);
  let out: Uint8Array = new Uint8Array(0);
  try {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp[fnName](handleId, oPtr, oLen);
      out = readResult(exp).out;
    });
  } finally {
    cleanup();
  }
  return out;
}

export async function callCoreMergeBytes(
  handleIds: readonly number[],
  opts: unknown,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  const handlesBytes = textEncoder.encode(JSON.stringify(handleIds));
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let out: Uint8Array = new Uint8Array(0);
  withAlloc(exp, handlesBytes, (hPtr, hLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_merge(hPtr, hLen, oPtr, oLen);
      out = readResult(exp).out;
    });
  });
  return out;
}

export async function callCoreGenerateBytes(
  spec: unknown,
): Promise<Uint8Array> {
  const res = await callCoreGenerateWithMeta(spec);
  return res.pdfBytes;
}

export async function callCoreGenerateWithMeta(spec: unknown): Promise<{
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
}> {
  const exp = await ensureCoreWasm();
  const { bytes: specBytes, cleanup } = encodeJsonWithBlobs(exp, spec);
  let res: { readonly out: Uint8Array; readonly metaText: string } | undefined;
  try {
    withAlloc(exp, specBytes, (sPtr, sLen) => {
      exp.pdf_generate(sPtr, sLen);
      res = readResult(exp);
    });
  } finally {
    cleanup();
  }
  const parsed = res?.metaText
    ? (JSON.parse(res.metaText) as { readonly pageCount?: number })
    : {};
  return {
    pdfBytes: res?.out ?? new Uint8Array(0),
    pageCount: typeof parsed.pageCount === "number" ? parsed.pageCount : 0,
  };
}

export async function callCoreConvertHtml(spec: unknown): Promise<{
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
  readonly warnings: readonly unknown[];
}> {
  const exp = await ensureCoreWasm();
  const { bytes: specBytes, cleanup } = encodeJsonWithBlobs(exp, spec);
  let res: { readonly out: Uint8Array; readonly metaText: string } | undefined;
  try {
    withAlloc(exp, specBytes, (sPtr, sLen) => {
      exp.pdf_convert_html(sPtr, sLen);
      res = readResult(exp);
    });
  } finally {
    cleanup();
  }
  const meta = JSON.parse(res?.metaText ?? "{}") as {
    readonly pageCount?: number;
    readonly warnings?: readonly unknown[];
  };
  return {
    pdfBytes: res?.out ?? new Uint8Array(0),
    pageCount: meta.pageCount ?? 1,
    warnings: meta.warnings ?? [],
  };
}

export async function callCoreConvertLatex(spec: unknown): Promise<{
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
  readonly diagnostics: readonly unknown[];
  readonly warnings: readonly unknown[];
}> {
  const exp = await ensureCoreWasm();
  const { bytes: specBytes, cleanup } = encodeJsonWithBlobs(exp, spec);
  let res: { readonly out: Uint8Array; readonly metaText: string } | undefined;
  try {
    withAlloc(exp, specBytes, (sPtr, sLen) => {
      exp.pdf_convert_latex(sPtr, sLen);
      res = readResult(exp);
    });
  } finally {
    cleanup();
  }
  const meta = JSON.parse(res?.metaText ?? "{}") as {
    readonly pageCount?: number;
    readonly diagnostics?: readonly unknown[];
    readonly warnings?: readonly unknown[];
  };
  return {
    pdfBytes: res?.out ?? new Uint8Array(0),
    pageCount: meta.pageCount ?? 1,
    diagnostics: meta.diagnostics ?? [],
    warnings: meta.warnings ?? [],
  };
}

export async function callCoreTwoHandlesOptsJson<T>(
  fnName: "pdf_diff_pdfs",
  firstHandleId: number,
  secondHandleId: number,
  opts: unknown,
): Promise<T> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let metaText = "{}";
  withAlloc(exp, optsBytes, (oPtr, oLen) => {
    exp[fnName](firstHandleId, secondHandleId, oPtr, oLen);
    metaText = readResult(exp).metaText;
  });
  return JSON.parse(metaText) as T;
}

export async function callCoreHandleOptsBytesAndMeta<T>(
  fnName:
    | "pdf_optimize_pdf"
    | "pdf_sign_prepare"
    | "pdf_doc_timestamp_prepare"
    | "pdf_convert_pdf_a"
    | "pdf_export_html"
    | "pdf_export_markdown"
    | "pdf_export_latex",
  handleId: number,
  opts: unknown,
): Promise<{ readonly bytes: Uint8Array; readonly meta: T }> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let res: { readonly out: Uint8Array; readonly metaText: string } | undefined;
  withAlloc(exp, optsBytes, (oPtr, oLen) => {
    exp[fnName](handleId, oPtr, oLen);
    res = readResult(exp);
  });
  return {
    bytes: res?.out ?? new Uint8Array(0),
    meta: JSON.parse(res?.metaText ?? "{}") as T,
  };
}

export async function callCoreSignFinalize(
  pdfBytes: Uint8Array,
  opts: unknown,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let res: { readonly out: Uint8Array } | undefined;
  withAlloc(exp, pdfBytes, (pPtr, pLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_sign_finalize(pPtr, pLen, oPtr, oLen);
      res = readResult(exp);
    });
  });
  return res?.out ?? new Uint8Array(0);
}

export async function callCoreAuthenticate<T>(
  handleId: number,
  password?: string,
): Promise<T> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify({ password }));
  let metaText = "{}";
  withAlloc(exp, optsBytes, (oPtr, oLen) => {
    exp.pdf_authenticate(handleId, oPtr, oLen);
    metaText = readResult(exp).metaText;
  });
  return JSON.parse(metaText) as T;
}

export async function callCoreReload(
  handleId: number,
  bytes: Uint8Array,
  optionsJson: unknown,
): Promise<{ readonly handleId: number; readonly pageCount: number }> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(optionsJson));
  let metaText = "{}";
  withAlloc(exp, bytes, (bPtr, bLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_reload(handleId, bPtr, bLen, oPtr, oLen);
      metaText = readResult(exp).metaText;
    });
  });
  return JSON.parse(metaText) as {
    readonly handleId: number;
    readonly pageCount: number;
  };
}

export async function callCoreGetPageBoxes<T>(
  handleId: number,
  pageIndex: number,
): Promise<T> {
  const exp = await ensureCoreWasm();
  exp.pdf_get_page_boxes(handleId, pageIndex);
  return JSON.parse(readResult(exp).metaText) as T;
}

export async function callCoreRemoveEncryption(
  handleId: number,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  exp.pdf_remove_encryption(handleId);
  return readResult(exp).out;
}

export async function callCoreEmbedPdfPages(
  targetHandleId: number,
  sourceHandleId: number,
  opts: unknown,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let out: Uint8Array = new Uint8Array(0);
  withAlloc(exp, optsBytes, (oPtr, oLen) => {
    exp.pdf_embed_pdf_pages(targetHandleId, sourceHandleId, oPtr, oLen);
    out = readResult(exp).out;
  });
  return out;
}

export async function callCoreMeasureText<T>(
  opts: unknown,
  fontBytes?: Uint8Array,
): Promise<T> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  const rawFont = fontBytes ?? new Uint8Array(0);
  let metaText = "{}";
  withAlloc(exp, rawFont, (fPtr, fLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_measure_text(fPtr, fLen, oPtr, oLen);
      metaText = readResult(exp).metaText;
    });
  });
  return JSON.parse(metaText) as T;
}

export async function callCoreDocTimestampFinalize(
  pdfBytes: Uint8Array,
  opts: unknown,
): Promise<Uint8Array> {
  const exp = await ensureCoreWasm();
  const optsBytes = textEncoder.encode(JSON.stringify(opts));
  let res: { readonly out: Uint8Array } | undefined;
  withAlloc(exp, pdfBytes, (pPtr, pLen) => {
    withAlloc(exp, optsBytes, (oPtr, oLen) => {
      exp.pdf_doc_timestamp_finalize(pPtr, pLen, oPtr, oLen);
      res = readResult(exp);
    });
  });
  return res?.out ?? new Uint8Array(0);
}
