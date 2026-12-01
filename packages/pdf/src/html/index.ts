import { convertToPdfA, openPdf } from "../api.js";
import {
  PdfError,
  type FontLoader,
  type FontSource,
  type GeneratePdfSpec,
  type PdfArchivalProfile,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfExportAsset,
  type PdfExportImageMode,
  type PdfExportWarning,
  type PdfExportWarningCode,
  type PdfInput,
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
  readonly assets?: Readonly<Record<string, Uint8Array>> | undefined;
  readonly assetFetcher?:
    | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
    | undefined;
  readonly onAssetError?: HtmlAssetErrorPolicy | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
  readonly archivalProfile?: PdfArchivalProfile | undefined;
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
      preloadedAssets: options?.assets,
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

  const compiled = await withFontLoaderRetry(
    options?.fonts,
    options?.fontLoader,
    (fonts) =>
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
            onAssetError: options?.onAssetError,
            fonts,
          },
        },
        2,
        options?.signal,
      ),
  );
  if (options?.archivalProfile !== undefined) {
    const converted = await convertToPdfA(compiled.pdfBytes, {
      profile: options.archivalProfile,
      signal: options.signal,
      limits: options.limits,
    });
    return {
      pdfBytes: converted.pdfBytes,
      pageCount: compiled.pageCount,
      warnings: compiled.warnings,
    };
  }
  return compiled;
}

export async function convertHtmlToPdf(
  input: HtmlPdfInput,
  options?: HtmlToPdfOptions,
): Promise<Uint8Array> {
  const res = await convertHtmlToPdfWithReport(input, options);
  return res.pdfBytes;
}

export type {
  PdfExportAsset,
  PdfExportImageMode,
  PdfExportWarning,
  PdfExportWarningCode,
};

export type PdfToHtmlMode = "semantic" | "layout";

export type PdfToHtmlOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly pages?: readonly number[] | undefined;
  readonly startPage?: number | undefined;
  readonly endPage?: number | undefined;
  readonly mode?: PdfToHtmlMode | undefined;
  readonly standalone?: boolean | undefined;
  readonly title?: string | undefined;
  readonly includeStyles?: boolean | undefined;
  readonly classPrefix?: string | undefined;
  readonly normalizeNfc?: boolean | undefined;
  readonly dehyphenate?: boolean | undefined;
  readonly stripHeadersFooters?: boolean | undefined;
  readonly useOutlineHeadings?: boolean | undefined;
  readonly clipToCropBox?: boolean | undefined;
  readonly imageMode?: PdfExportImageMode | undefined;
  readonly assetPathPrefix?: string | undefined;
  readonly maxTotalAssetBytes?: number | undefined;
  readonly maxInlineDataUrlBytes?: number | undefined;
};

export type PdfHtmlPage = {
  readonly pageIndex: number;
  readonly widthPt: number;
  readonly heightPt: number;
  readonly html: string;
};

export type PdfToHtmlResult = {
  readonly html: string;
  readonly css: string;
  readonly title: string | null;
  readonly pageCount: number;
  readonly pages: readonly PdfHtmlPage[];
  readonly assets: readonly PdfExportAsset[];
  readonly warnings: readonly PdfExportWarning[];
};

type RawHtmlAssetMeta = {
  readonly assetId: string;
  readonly pageIndex: number;
  readonly fileName: string;
  readonly mimeType: "image/png" | "image/jpeg" | "image/webp";
  readonly widthPx: number;
  readonly heightPx: number;
  readonly byteLength: number;
};

type RawHtmlMeta = {
  readonly html: string;
  readonly css: string;
  readonly title: string | null;
  readonly pageCount: number;
  readonly pages: readonly PdfHtmlPage[];
  readonly assets: readonly RawHtmlAssetMeta[];
  readonly warnings: readonly PdfExportWarning[];
};

function isDocumentHandle(
  input: PdfInput | PdfDocumentHandle,
): input is PdfDocumentHandle {
  return (
    typeof input === "object" &&
    input !== null &&
    "id" in input &&
    "inspect" in input
  );
}

export async function convertPdfToHtml(
  input: PdfInput | PdfDocumentHandle,
  options?: PdfToHtmlOptions,
): Promise<PdfToHtmlResult> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "PDF-to-HTML conversion aborted.",
      true,
      { stage: "convertPdfToHtml" },
    );
  }
  const owned: PdfDocumentHandle[] = [];
  try {
    const handle = isDocumentHandle(input)
      ? input
      : await openPdf(input, {
          password: options?.password,
          signal: options?.signal,
          limits: options?.limits,
        });
    if (!isDocumentHandle(input)) {
      owned.push(handle);
    }

    const res = await schedulePdfOp<{
      readonly bytes: Uint8Array;
      readonly meta: RawHtmlMeta;
    }>(
      "exportHtml",
      {
        handleId: Number(handle.id),
        options: {
          pages: options?.pages,
          startPage: options?.startPage,
          endPage: options?.endPage,
          mode: options?.mode,
          standalone: options?.standalone,
          title: options?.title,
          includeStyles: options?.includeStyles,
          classPrefix: options?.classPrefix,
          normalizeNfc: options?.normalizeNfc,
          dehyphenate: options?.dehyphenate,
          stripHeadersFooters: options?.stripHeadersFooters,
          useOutlineHeadings: options?.useOutlineHeadings,
          clipToCropBox: options?.clipToCropBox,
          imageMode: options?.imageMode,
          assetPathPrefix: options?.assetPathPrefix,
          maxTotalAssetBytes: options?.maxTotalAssetBytes,
          maxInlineDataUrlBytes: options?.maxInlineDataUrlBytes,
        },
      },
      2,
      options?.signal,
    );

    const assets: PdfExportAsset[] = [];
    let offset = 0;
    for (const m of res.meta.assets) {
      const end = offset + m.byteLength;
      assets.push({
        assetId: m.assetId,
        pageIndex: m.pageIndex,
        fileName: m.fileName,
        mimeType: m.mimeType,
        widthPx: m.widthPx,
        heightPx: m.heightPx,
        bytes: res.bytes.slice(offset, end),
      });
      offset = end;
    }

    return {
      html: res.meta.html,
      css: res.meta.css,
      title: res.meta.title,
      pageCount: res.meta.pageCount,
      pages: res.meta.pages,
      assets,
      warnings: res.meta.warnings,
    };
  } finally {
    for (const h of owned) {
      await h.dispose();
    }
  }
}
