import {
  PdfError,
  type FontLoader,
  type FontSource,
  type GeneratePdfSpec,
  type PdfCallOptions,
  type PdfMetadata,
  type PdfPaginationPolicy,
} from "../types.js";
import { schedulePdfOp } from "../worker-scheduler.js";
import {
  captureElementSnapshot,
  checkHtmlStringAssets,
  isPdfElementLike,
  type PdfDomSnapshot,
  type PdfElementLike,
  type PdfStyledNode,
} from "./dom-snapshot.js";

export type { PdfDomSnapshot, PdfElementLike, PdfStyledNode };

export type HtmlPdfInput = string | PdfDomSnapshot | PdfElementLike;
export type HtmlAssetErrorPolicy = "placeholder" | "omit" | "throw";

export type HtmlToPdfOptions = PdfCallOptions & {
  readonly title?: string | undefined;
  readonly pageSize?: GeneratePdfSpec["pageSize"] | undefined;
  readonly orientation?: GeneratePdfSpec["orientation"] | undefined;
  readonly marginsPt?: GeneratePdfSpec["marginsPt"] | undefined;
  readonly headerHtml?: string | undefined;
  readonly footerHtml?: string | undefined;
  readonly headerText?: string | undefined;
  readonly footerText?: string | undefined;
  readonly baseCss?: string | undefined;
  readonly baseUrl?: string | undefined;
  readonly waitForFonts?: boolean | undefined;
  readonly pagination?: PdfPaginationPolicy | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
  readonly assetFetcher?:
    | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
    | undefined;
  readonly onAssetError?: HtmlAssetErrorPolicy | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
};

export type HtmlToPdfWarning = {
  readonly code:
    | "asset-failed"
    | "font-fallback"
    | "oversized-block-sliced"
    | "unsupported-css-ignored";
  readonly message: string;
  readonly target?: string | undefined;
};

export type HtmlToPdfResult = {
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
  readonly warnings: readonly HtmlToPdfWarning[];
};

function serializeFonts(
  fonts?: Readonly<Record<string, FontSource>>,
): Record<string, number[]> | undefined {
  if (fonts === undefined) {
    return undefined;
  }
  const out: Record<string, number[]> = {};
  for (const [k, v] of Object.entries(fonts)) {
    const u8 = v instanceof Uint8Array ? v : new Uint8Array(v);
    out[k] = Array.from(u8);
  }
  return out;
}

async function withFontLoaderRetry<T>(
  fonts: Readonly<Record<string, FontSource>> | undefined,
  fontLoader: FontLoader | undefined,
  run: (mergedFonts: Record<string, number[]> | undefined) => Promise<T>,
): Promise<T> {
  let merged = serializeFonts(fonts);
  try {
    return await run(merged);
  } catch (err) {
    if (
      err instanceof PdfError &&
      err.code === "PDF4003_FONT_MISSING_GLYPH" &&
      fontLoader !== undefined
    ) {
      const fontName = String(err.details["fontName"] ?? "default");
      const sample = String(err.details["sample"] ?? "");
      const loaded = await fontLoader(fontName, sample);
      if (loaded !== null) {
        const u8 =
          loaded instanceof Uint8Array ? loaded : new Uint8Array(loaded);
        merged = { ...merged, [fontName]: Array.from(u8) };
        return await run(merged);
      }
    }
    throw err;
  }
}

export async function convertHtmlToPdfWithReport(
  input: HtmlPdfInput,
  options?: HtmlToPdfOptions,
): Promise<HtmlToPdfResult> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "HTML-to-PDF conversion aborted.",
      true,
      { stage: "convertHtmlToPdf" },
    );
  }

  let html: string | undefined;
  let snapshot: PdfStyledNode | undefined;
  let assetWarnings: readonly {
    readonly code: string;
    readonly message: string;
    readonly target?: string | undefined;
  }[] = [];
  let resolvedImages: Readonly<Record<string, number[]>> = {};

  if (typeof input === "string") {
    html = input;
    const checked = await checkHtmlStringAssets(input, {
      baseUrl: options?.baseUrl,
      assetFetcher: options?.assetFetcher,
      onAssetError: options?.onAssetError,
      signal: options?.signal,
    });
    assetWarnings = checked.warnings;
    resolvedImages = checked.resolvedImages;
  } else if (isPdfElementLike(input)) {
    const captured = await captureElementSnapshot(input, {
      waitForFonts: options?.waitForFonts,
      baseUrl: options?.baseUrl,
      assetFetcher: options?.assetFetcher,
      onAssetError: options?.onAssetError,
      signal: options?.signal,
    });
    snapshot = captured.snapshot.root;
    assetWarnings = captured.assetWarnings;
    resolvedImages = captured.resolvedImages;
  } else if (
    typeof input === "object" &&
    input !== null &&
    (input as PdfDomSnapshot).kind === "dom-snapshot"
  ) {
    snapshot = (input as PdfDomSnapshot).root;
  } else {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "manipulate",
      "Invalid HTML-to-PDF input.",
      true,
      { field: "input" },
    );
  }

  return withFontLoaderRetry(options?.fonts, options?.fontLoader, (fonts) =>
    schedulePdfOp<HtmlToPdfResult>(
      "convertHtml",
      {
        spec: {
          html,
          snapshot,
          title: options?.title ?? options?.metadata?.title ?? undefined,
          metadata: options?.metadata,
          baseCss: options?.baseCss,
          headerText: options?.headerText,
          footerText: options?.footerText,
          headerHtml: options?.headerHtml,
          footerHtml: options?.footerHtml,
          pageSize: options?.pageSize,
          orientation: options?.orientation,
          marginsPt: options?.marginsPt,
          pagination: options?.pagination,
          assetWarnings,
          resolvedImages,
          fonts,
        },
      },
      2,
      options?.signal,
    ),
  );
}

export async function convertHtmlToPdf(
  input: HtmlPdfInput,
  options?: HtmlToPdfOptions,
): Promise<Uint8Array> {
  const res = await convertHtmlToPdfWithReport(input, options);
  return res.pdfBytes;
}
