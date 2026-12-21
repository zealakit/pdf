import { PdfError } from "../types.js";
import {
  callCoreAuthenticate,
  callCoreClose,
  callCoreConvertHtml,
  callCoreConvertLatex,
  callCoreDocTimestampFinalize,
  callCoreEmbedPdfPages,
  callCoreGenerateBytes,
  callCoreGenerateWithMeta,
  callCoreGetPageBoxes,
  callCoreHandleJson,
  callCoreHandleOptsBytes,
  callCoreHandleOptsBytesAndMeta,
  callCoreHandleOptsJson,
  callCoreMeasureText,
  callCoreMergeBytes,
  callCoreOpen,
  callCoreReload,
  callCoreRemoveEncryption,
  callCoreSignFinalize,
  callCoreTwoHandlesOptsJson,
  setCoreWasmSource,
} from "../wasm-bridge.js";

export type WorkerRequest = {
  readonly id: number;
  readonly op: string;
  readonly payload: unknown;
};

export type WorkerResponse =
  | { readonly id: number; readonly ok: true; readonly result: unknown }
  | {
      readonly id: number;
      readonly ok: false;
      readonly error: {
        readonly code: string;
        readonly domain: string;
        readonly recoverable: boolean;
        readonly message: string;
        readonly details: Readonly<Record<string, unknown>>;
      };
    };

export async function dispatchWorkerOp(
  op: string,
  payload: unknown,
): Promise<unknown> {
  const p = (payload ?? {}) as Record<string, unknown>;
  switch (op) {
    case "init": {
      setCoreWasmSource(
        p["options"] as Parameters<typeof setCoreWasmSource>[0],
      );
      return null;
    }
    case "open": {
      const bytes = p["bytes"] as Uint8Array;
      return callCoreOpen(bytes, p["options"] ?? {});
    }
    case "close": {
      await callCoreClose(p["handleId"] as number);
      return null;
    }
    case "inspect":
      return callCoreHandleJson("pdf_inspect", p["handleId"] as number);
    case "outline":
      return callCoreHandleJson("pdf_extract_outline", p["handleId"] as number);
    case "getFields":
      return callCoreHandleJson("pdf_get_fields", p["handleId"] as number);
    case "getAnnotations":
      return callCoreHandleOptsJson(
        "pdf_get_annotations",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "getPageImages":
      return callCoreHandleOptsJson(
        "pdf_get_page_images",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "extractText":
      return callCoreHandleOptsJson(
        "pdf_extract_text",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "search":
      return callCoreHandleOptsJson(
        "pdf_search",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "extractTables":
      return callCoreHandleOptsJson(
        "pdf_extract_tables",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "split":
      return callCoreHandleOptsBytes(
        "pdf_split",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "merge":
      return callCoreMergeBytes(
        p["handleIds"] as readonly number[],
        p["options"] ?? {},
      );
    case "reorder":
      return callCoreHandleOptsBytes(
        "pdf_reorder",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "rotate":
      return callCoreHandleOptsBytes(
        "pdf_rotate",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "insertBlank":
      return callCoreHandleOptsBytes(
        "pdf_insert_blank",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "deletePages":
      return callCoreHandleOptsBytes(
        "pdf_delete_pages",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "fillForm":
      return callCoreHandleOptsBytes(
        "pdf_fill_form",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "applyEdits":
      return callCoreHandleOptsBytes(
        "pdf_apply_edits",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "generate":
      return callCoreGenerateBytes(p["spec"]);
    case "generateWithMeta":
      return callCoreGenerateWithMeta(p["spec"]);
    case "convertHtml":
      return callCoreConvertHtml(p["spec"]);
    case "convertLatex":
      return callCoreConvertLatex(p["spec"]);
    case "diffPdfs":
      return callCoreTwoHandlesOptsJson(
        "pdf_diff_pdfs",
        p["baseHandleId"] as number,
        p["revisedHandleId"] as number,
        p["options"] ?? {},
      );
    case "optimizePdf":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_optimize_pdf",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "signPrepare":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_sign_prepare",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "signFinalize":
      return callCoreSignFinalize(
        p["pdfBytes"] as Uint8Array,
        p["options"] ?? {},
      );
    case "verifySignaturesInspect":
      return callCoreHandleJson(
        "pdf_verify_signatures_inspect",
        p["handleId"] as number,
      );
    case "embedOcr":
      return callCoreHandleOptsBytes(
        "pdf_embed_ocr",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "getLayers":
      return callCoreHandleJson("pdf_get_layers", p["handleId"] as number);
    case "validateArchival":
      return callCoreHandleOptsJson(
        "pdf_validate_archival",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "convertToPdfA":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_convert_pdf_a",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "exportHtml":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_export_html",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "exportMarkdown":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_export_markdown",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "exportLatex":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_export_latex",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "authenticate":
      return callCoreAuthenticate(
        p["handleId"] as number,
        p["password"] as string | undefined,
      );
    case "reload":
      return callCoreReload(
        p["handleId"] as number,
        p["bytes"] as Uint8Array,
        p["options"] ?? {},
      );
    case "getPageBoxes":
      return callCoreGetPageBoxes(
        p["handleId"] as number,
        p["pageIndex"] as number,
      );
    case "setMetadata":
      return callCoreHandleOptsBytes(
        "pdf_set_metadata",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "createFormFields":
      return callCoreHandleOptsBytes(
        "pdf_create_form_fields",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "setEncryption":
      return callCoreHandleOptsBytes(
        "pdf_set_encryption",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "removeEncryption":
      return callCoreRemoveEncryption(p["handleId"] as number);
    case "embedPdfPages":
      return callCoreEmbedPdfPages(
        p["targetHandleId"] as number,
        p["sourceHandleId"] as number,
        p["options"] ?? {},
      );
    case "measureText":
      return callCoreMeasureText(
        p["options"] ?? {},
        p["fontBytes"] as Uint8Array | undefined,
      );
    case "appendDss":
      return callCoreHandleOptsBytes(
        "pdf_append_dss",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "docTimestampPrepare":
      return callCoreHandleOptsBytesAndMeta(
        "pdf_doc_timestamp_prepare",
        p["handleId"] as number,
        p["options"] ?? {},
      );
    case "docTimestampFinalize":
      return callCoreDocTimestampFinalize(
        p["pdfBytes"] as Uint8Array,
        p["options"] ?? {},
      );
    case "renderPage": {
      const renderSpec = "../render/index.js";
      const { renderPageWithWasm } = (await import(
        /* @vite-ignore */ renderSpec
      )) as {
        readonly renderPageWithWasm: (
          pdfBytes: Uint8Array,
          pageIndex: number,
          options?: unknown,
        ) => Promise<unknown>;
      };
      return renderPageWithWasm(
        p["pdfBytes"] as Uint8Array,
        p["pageIndex"] as number,
        p["options"],
      );
    }
    default:
      throw new PdfError(
        "PDF1006_INVALID_TOOL_ARGS",
        "runtime",
        `Unknown worker op: ${op}`,
        true,
      );
  }
}

export function collectTransferables(value: unknown): ArrayBuffer[] {
  const buffers = new Set<ArrayBuffer>();
  const seen = new WeakSet<object>();
  const stack: unknown[] = [value];
  while (stack.length > 0) {
    const cur = stack.pop();
    if (cur === null || cur === undefined || typeof cur !== "object") {
      continue;
    }
    if (seen.has(cur)) {
      continue;
    }
    seen.add(cur);
    if (ArrayBuffer.isView(cur)) {
      if (
        cur.buffer instanceof ArrayBuffer &&
        cur.buffer.byteLength > 0 &&
        cur.byteOffset === 0 &&
        cur.byteLength === cur.buffer.byteLength
      ) {
        buffers.add(cur.buffer);
      }
      continue;
    }
    if (cur instanceof ArrayBuffer) {
      if (cur.byteLength > 0) {
        buffers.add(cur);
      }
      continue;
    }
    if (Array.isArray(cur)) {
      for (const item of cur) {
        stack.push(item);
      }
      continue;
    }
    for (const val of Object.values(cur as Record<string, unknown>)) {
      stack.push(val);
    }
  }
  return Array.from(buffers);
}

export function serializeWorkerError(err: unknown): {
  readonly code: string;
  readonly domain: string;
  readonly recoverable: boolean;
  readonly message: string;
  readonly details: Readonly<Record<string, unknown>>;
} {
  if (err instanceof PdfError) {
    return {
      code: err.code,
      domain: err.domain,
      recoverable: err.recoverable,
      message: err.message,
      details: err.details,
    };
  }
  return {
    code: "PDF1004_WASM_TRAP",
    domain: "runtime",
    recoverable: false,
    message: err instanceof Error ? err.message : String(err),
    details: {},
  };
}
