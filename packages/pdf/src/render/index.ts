import {
  PdfError,
  type FontLoader,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfDomain,
  type PdfErrorCode,
  type PdfInput,
  type PdfOpenOptions,
  type PdfRectPt,
} from "../types.js";
import { getRenderWasmSource, normalizePdfInput } from "../wasm-bridge.js";
import {
  assertHandleActive,
  getHandleBytes,
  scheduleLaneTask,
  schedulePdfOp,
  type PriorityLane,
} from "../worker-scheduler.js";

export type RenderOutputFormat = "raw-rgba" | "webp" | "png" | "jpeg";

export type RenderPageOptions = PdfCallOptions & {
  readonly scale?: number | undefined;
  readonly dpi?: number | undefined;
  readonly maxDimension?: number | undefined;
  readonly format?: RenderOutputFormat | undefined;
  readonly quality?: number | undefined;
  readonly background?: string | "transparent" | undefined;
  readonly renderAnnotations?: boolean | undefined;
  readonly clipRectPt?: PdfRectPt | undefined;
  readonly hiddenLayerIds?: readonly string[] | undefined;
  readonly visibleLayerIds?: readonly string[] | undefined;
  readonly priority?: "immediate" | "overscan" | "background" | undefined;
  readonly fontProvider?: FontLoader | undefined;
};

export type RenderedPageRgba = {
  readonly format: "raw-rgba";
  readonly pageIndex: number;
  readonly widthPx: number;
  readonly heightPx: number;
  readonly rgba: Uint8ClampedArray;
};

export type RenderedPageEncoded = {
  readonly format: "webp" | "png" | "jpeg";
  readonly pageIndex: number;
  readonly widthPx: number;
  readonly heightPx: number;
  readonly data: Uint8Array;
  readonly mimeType: string;
};

export type RenderPageResult = RenderedPageRgba | RenderedPageEncoded;

export type PdfRasterizerAdapter = {
  readonly renderPage: (
    pdfBytes: Uint8Array,
    pageIndex: number,
    options: RenderPageOptions,
  ) => Promise<RenderPageResult>;
};

type RenderWasmExports = {
  readonly memory: WebAssembly.Memory;
  readonly alloc_bytes: (len: number) => number;
  readonly dealloc_bytes: (ptr: number, len: number) => void;
  readonly result_header_ptr: () => number;
  readonly shrink_last_output?: (thresholdBytes: number) => void;
  readonly pdf_render_page: (
    pdfPtr: number,
    pdfLen: number,
    pageIndex: number,
    optsPtr: number,
    optsLen: number,
  ) => number;
};

let registeredAdapter: PdfRasterizerAdapter | null = null;
let renderExports: RenderWasmExports | null = null;
let renderInitPromise: Promise<RenderWasmExports> | null = null;
let lastRenderSource: unknown = undefined;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export function registerPdfRasterizerAdapter(
  adapter: PdfRasterizerAdapter | null,
): void {
  registeredAdapter = adapter;
}

export function disposeRenderWasm(): void {
  renderExports = null;
  renderInitPromise = null;
  lastRenderSource = undefined;
}

async function ensureRenderWasm(): Promise<RenderWasmExports> {
  const configuredSource = getRenderWasmSource();
  if (configuredSource !== lastRenderSource) {
    lastRenderSource = configuredSource;
    renderExports = null;
    renderInitPromise = null;
  }
  if (renderExports !== null) {
    return renderExports;
  }
  if (renderInitPromise !== null) {
    return renderInitPromise;
  }
  renderInitPromise = (async () => {
    let instance: WebAssembly.Instance;
    if (configuredSource instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(configuredSource, {});
    } else if (
      configuredSource !== undefined &&
      (ArrayBuffer.isView(configuredSource) ||
        configuredSource instanceof ArrayBuffer)
    ) {
      instance = (await WebAssembly.instantiate(configuredSource, {})).instance;
    } else {
      const url =
        configuredSource instanceof URL
          ? configuredSource
          : typeof configuredSource === "string"
            ? new URL(configuredSource, import.meta.url)
            : new URL("../../wasm/pdf_render_wasm.wasm", import.meta.url);
      if (url.protocol === "file:") {
        const fsSpec = "node:fs/promises";
        const { readFile } = (await import(/* @vite-ignore */ fsSpec)) as {
          readonly readFile: (p: URL) => Promise<Uint8Array<ArrayBuffer>>;
        };
        const bytes = await readFile(url);
        instance = (await WebAssembly.instantiate(bytes, {})).instance;
      } else {
        const resp = await fetch(url);
        if (!resp.ok) {
          throw new PdfError(
            "PDF5001_RENDER_FAILED",
            "render",
            `Wasm fetch failed (${resp.status}).`,
            true,
          );
        }
        if (typeof WebAssembly.instantiateStreaming === "function") {
          try {
            instance = (
              await WebAssembly.instantiateStreaming(resp.clone(), {})
            ).instance;
            void resp.body?.cancel().catch(() => undefined);
          } catch {
            instance = (
              await WebAssembly.instantiate(await resp.arrayBuffer(), {})
            ).instance;
          }
        } else {
          instance = (
            await WebAssembly.instantiate(await resp.arrayBuffer(), {})
          ).instance;
        }
      }
    }
    renderExports = instance.exports as unknown as RenderWasmExports;
    return renderExports;
  })().catch((err: unknown) => {
    renderInitPromise = null;
    throw err;
  });
  return renderInitPromise;
}

function mapPriorityLane(
  priority?: "immediate" | "overscan" | "background",
): PriorityLane {
  switch (priority) {
    case "overscan":
      return 1;
    case "background":
      return 3;
    default:
      return 0;
  }
}

function isDocumentHandle(
  v: PdfDocumentHandle | PdfInput,
): v is PdfDocumentHandle {
  return (
    typeof v === "object" && v !== null && "inspect" in v && "dispose" in v
  );
}

function withAlloc(
  exp: RenderWasmExports,
  bytes: Uint8Array,
  fn: (ptr: number, len: number) => void,
): void {
  const len = bytes.byteLength;
  const ptr = len > 0 ? exp.alloc_bytes(len) : 0;
  if (len > 0 && ptr === 0) {
    throw new PdfError(
      "PDF1002_INPUT_TOO_LARGE",
      "runtime",
      `Wasm render allocation failed for ${len} bytes.`,
      false,
    );
  }
  try {
    if (len > 0) {
      new Uint8Array(exp.memory.buffer, ptr, len).set(bytes);
    }
    fn(ptr, len);
  } finally {
    if (len > 0) {
      exp.dealloc_bytes(ptr, len);
    }
  }
}

export async function renderPageWithWasm(
  pdfBytes: Uint8Array,
  pageIndex: number,
  options?: RenderPageOptions & PdfOpenOptions,
): Promise<RenderPageResult> {
  const exp = await ensureRenderWasm();
  const optsBytes = textEncoder.encode(
    JSON.stringify({
      password: options?.password,
      scale: options?.scale,
      dpi: options?.dpi,
      maxDimension: options?.maxDimension,
      format: options?.format,
      quality: options?.quality,
      background: options?.background,
      renderAnnotations: options?.renderAnnotations,
      clipRectPt: options?.clipRectPt,
      hiddenLayerIds: options?.hiddenLayerIds,
      visibleLayerIds: options?.visibleLayerIds,
      limits: options?.limits,
    }),
  );

  let outBytes: Uint8Array = new Uint8Array(0);
  let metaText = "{}";
  try {
    withAlloc(exp, pdfBytes, (pPtr, pLen) => {
      withAlloc(exp, optsBytes, (oPtr, oLen) => {
        exp.pdf_render_page(pPtr, pLen, pageIndex, oPtr, oLen);
        const hdrPtr = exp.result_header_ptr();
        const view = new DataView(exp.memory.buffer, hdrPtr, 20);
        const status = view.getUint32(0, true);
        const outPtr = view.getUint32(4, true);
        const outLen = view.getUint32(8, true);
        const metaPtr = view.getUint32(12, true);
        const metaLen = view.getUint32(16, true);
        metaText = textDecoder.decode(
          metaLen > 0
            ? new Uint8Array(exp.memory.buffer, metaPtr, metaLen).slice()
            : new Uint8Array(0),
        );
        if (status !== 0) {
          const err = JSON.parse(metaText) as {
            readonly code: PdfErrorCode;
            readonly domain: PdfDomain;
            readonly recoverable: boolean;
            readonly message: string;
            readonly details?: Readonly<Record<string, unknown>> | undefined;
          };
          throw new PdfError(
            err.code,
            err.domain,
            err.message,
            err.recoverable,
            err.details ?? {},
          );
        }
        outBytes =
          outLen > 0
            ? new Uint8Array(exp.memory.buffer, outPtr, outLen).slice()
            : new Uint8Array(0);
      });
    });
  } finally {
    exp.shrink_last_output?.(4 * 1024 * 1024);
  }

  if (options?.signal?.aborted) {
    throw new PdfError("PDF1005_ABORTED", "render", "Render aborted.", true);
  }

  const meta = JSON.parse(metaText) as {
    readonly pageIndex: number;
    readonly widthPx: number;
    readonly heightPx: number;
    readonly format: RenderOutputFormat;
    readonly mimeType: string;
  };

  if (meta.format === "raw-rgba") {
    return {
      format: "raw-rgba",
      pageIndex: meta.pageIndex,
      widthPx: meta.widthPx,
      heightPx: meta.heightPx,
      rgba: new Uint8ClampedArray(
        outBytes.buffer,
        outBytes.byteOffset,
        outBytes.byteLength,
      ),
    };
  }
  return {
    format: meta.format,
    pageIndex: meta.pageIndex,
    widthPx: meta.widthPx,
    heightPx: meta.heightPx,
    data: outBytes,
    mimeType: meta.mimeType,
  };
}

export async function renderPage(
  handleOrInput: PdfDocumentHandle | PdfInput,
  pageIndex: number,
  options?: RenderPageOptions & PdfOpenOptions,
): Promise<RenderPageResult> {
  if (options?.signal?.aborted) {
    throw new PdfError("PDF1005_ABORTED", "render", "Render aborted.", true);
  }
  const lane = mapPriorityLane(options?.priority);

  const resolveBytes = async (): Promise<Uint8Array> => {
    if (isDocumentHandle(handleOrInput)) {
      const handleId = Number(handleOrInput.id);
      assertHandleActive(handleId);
      const cached = getHandleBytes(handleId);
      if (cached === undefined) {
        throw new PdfError(
          "PDF1008_HANDLE_DISPOSED",
          "runtime",
          `Handle ${handleId} has no active bytes.`,
          false,
        );
      }
      return cached;
    }
    return normalizePdfInput(handleOrInput);
  };

  if (registeredAdapter !== null || options?.worker === false) {
    return scheduleLaneTask(lane, options?.signal, async () => {
      const pdfBytes = await resolveBytes();
      if (registeredAdapter !== null) {
        return registeredAdapter.renderPage(pdfBytes, pageIndex, options ?? {});
      }
      return renderPageWithWasm(pdfBytes, pageIndex, options);
    });
  }

  const pdfBytes = await resolveBytes();
  const serializableOpts = {
    password: options?.password,
    scale: options?.scale,
    dpi: options?.dpi,
    maxDimension: options?.maxDimension,
    format: options?.format,
    quality: options?.quality,
    background: options?.background,
    renderAnnotations: options?.renderAnnotations,
    clipRectPt: options?.clipRectPt,
    hiddenLayerIds: options?.hiddenLayerIds,
    visibleLayerIds: options?.visibleLayerIds,
    limits: options?.limits,
  };
  return schedulePdfOp<RenderPageResult>(
    "renderPage",
    { pdfBytes, pageIndex, options: serializableOpts },
    lane,
    options?.signal,
  );
}

export async function* renderPages(
  handleOrInput: PdfDocumentHandle | PdfInput,
  pageIndices: readonly number[],
  options?: RenderPageOptions & PdfOpenOptions,
): AsyncIterable<RenderPageResult> {
  for (const idx of pageIndices) {
    if (options?.signal?.aborted) {
      throw new PdfError(
        "PDF1005_ABORTED",
        "render",
        "Render stream aborted.",
        true,
      );
    }
    yield await renderPage(handleOrInput, idx, options);
  }
}
