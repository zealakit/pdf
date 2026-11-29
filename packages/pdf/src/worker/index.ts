import { PdfError } from "../types.js";
import {
  callCoreClose,
  callCoreConvertHtml,
  callCoreGenerateBytes,
  callCoreHandleJson,
  callCoreHandleOptsBytes,
  callCoreHandleOptsBytesAndMeta,
  callCoreHandleOptsJson,
  callCoreMergeBytes,
  callCoreOpen,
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
    case "convertHtml":
      return callCoreConvertHtml(p["spec"]);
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
    default:
      throw new PdfError(
        "PDF1006_INVALID_TOOL_ARGS",
        "runtime",
        `Unknown worker op: ${op}`,
        true,
      );
  }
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
