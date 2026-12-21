import { convertToPdfA, openPdf } from "../api.js";
import { fetchSafeBytes, isBlockedPrivateHost } from "../net-safety.js";
import {
  PdfError,
  type FontLoader,
  type FontSource,
  type GeneratePdfSpec,
  type PdfArchivalProfile,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfErrorCode,
  type PdfExportAsset,
  type PdfExportImageMode,
  type PdfExportWarning,
  type PdfExportWarningCode,
  type PdfInput,
  type PdfMetadata,
  type PdfPaginationPolicy,
} from "../types.js";
import { schedulePdfOp } from "../worker-scheduler.js";

export type {
  PdfExportAsset,
  PdfExportImageMode,
  PdfExportWarning,
  PdfExportWarningCode,
};

export type PdfLatexTableStyle = "tabular" | "booktabs";
export type PdfLatexDocumentClass = "article" | "report" | "book";
export type PdfLatexAssetErrorPolicy = "placeholder" | "omit" | "throw";

export type PdfLatexWarningCode =
  | PdfExportWarningCode
  | "best-effort-layout-reflow"
  | "unsupported-latex-command"
  | "unsupported-latex-package"
  | "math-fallback-unicode"
  | "asset-placeholder-used"
  | "asset-failed";

export type PdfLatexWarning = {
  readonly code: PdfLatexWarningCode;
  readonly message: string;
  readonly pageIndex?: number | undefined;
  readonly line?: number | undefined;
  readonly column?: number | undefined;
  readonly target?: string | undefined;
};

export type PdfToLatexOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly pages?: readonly number[] | undefined;
  readonly startPage?: number | undefined;
  readonly endPage?: number | undefined;
  readonly includePreamble?: boolean | undefined;
  readonly documentClass?: PdfLatexDocumentClass | undefined;
  readonly packages?: readonly string[] | undefined;
  readonly tableStyle?: PdfLatexTableStyle | undefined;
  readonly normalizeNfc?: boolean | undefined;
  readonly dehyphenate?: boolean | undefined;
  readonly stripHeadersFooters?: boolean | undefined;
  readonly useOutlineHeadings?: boolean | undefined;
  readonly detectCodeBlocks?: boolean | undefined;
  readonly escapeSpecialChars?: boolean | undefined;
  readonly imageMode?: PdfExportImageMode | undefined;
  readonly assetPathPrefix?: string | undefined;
  readonly maxTotalAssetBytes?: number | undefined;
  readonly maxInlineDataUrlBytes?: number | undefined;
};

export type PdfLatexPage = {
  readonly pageIndex: number;
  readonly latex: string;
  readonly wordCount: number;
  readonly headingCount: number;
  readonly tableCount: number;
  readonly imageCount: number;
};

export type PdfToLatexResult = {
  readonly latex: string;
  readonly preamble: string;
  readonly body: string;
  readonly pageCount: number;
  readonly pages: readonly PdfLatexPage[];
  readonly assets: readonly PdfExportAsset[];
  readonly warnings: readonly PdfLatexWarning[];
  readonly isBestEffortReflow: true;
};

export type LatexDiagnosticSeverity = "error" | "warning" | "info";

export type LatexCompilationDiagnostic = {
  readonly severity: LatexDiagnosticSeverity;
  readonly code: PdfErrorCode | PdfLatexWarningCode;
  readonly message: string;
  readonly line?: number | undefined;
  readonly column?: number | undefined;
  readonly snippet?: string | undefined;
};

export type LatexToPdfOptions = PdfCallOptions & {
  readonly title?: string | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
  readonly documentClass?: PdfLatexDocumentClass | undefined;
  readonly pageSize?: GeneratePdfSpec["pageSize"] | undefined;
  readonly orientation?: GeneratePdfSpec["orientation"] | undefined;
  readonly marginsPt?: GeneratePdfSpec["marginsPt"] | undefined;
  readonly headerText?: string | undefined;
  readonly footerText?: string | undefined;
  readonly pagination?: PdfPaginationPolicy | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly strictMode?: boolean | undefined;
  readonly maxMacroDepth?: number | undefined;
  readonly maxMacroExpansions?: number | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
  readonly assets?: Readonly<Record<string, Uint8Array>> | undefined;
  readonly assetFetcher?:
    | ((
        assetPathOrUrl: string,
        signal?: AbortSignal | undefined,
      ) => Promise<Uint8Array>)
    | undefined;
  readonly onAssetError?: PdfLatexAssetErrorPolicy | undefined;
  readonly archivalProfile?: PdfArchivalProfile | undefined;
};

export type LatexToPdfResult = {
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
  readonly diagnostics: readonly LatexCompilationDiagnostic[];
  readonly warnings: readonly PdfLatexWarning[];
};

type RawAssetMeta = {
  readonly assetId: string;
  readonly pageIndex: number;
  readonly fileName: string;
  readonly mimeType: "image/png" | "image/jpeg" | "image/webp";
  readonly widthPx: number;
  readonly heightPx: number;
  readonly byteLength: number;
};

type RawLatexMeta = {
  readonly latex: string;
  readonly preamble: string;
  readonly body: string;
  readonly pageCount: number;
  readonly pages: readonly PdfLatexPage[];
  readonly assets: readonly RawAssetMeta[];
  readonly warnings: readonly PdfLatexWarning[];
};

const MAX_LATEX_ASSET_BYTES = 4_194_304;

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

function unpackAssets(
  packed: Uint8Array,
  metas: readonly RawAssetMeta[],
): readonly PdfExportAsset[] {
  const out: PdfExportAsset[] = [];
  let offset = 0;
  for (const m of metas) {
    const end = offset + m.byteLength;
    out.push({
      assetId: m.assetId,
      pageIndex: m.pageIndex,
      fileName: m.fileName,
      mimeType: m.mimeType,
      widthPx: m.widthPx,
      heightPx: m.heightPx,
      bytes: packed.slice(offset, end),
    });
    offset = end;
  }
  return out;
}

function serializeFonts(
  fonts?: Readonly<Record<string, FontSource>>,
): Record<string, Uint8Array> | undefined {
  if (fonts === undefined) {
    return undefined;
  }
  const out: Record<string, Uint8Array> = {};
  for (const [k, v] of Object.entries(fonts)) {
    out[k] = v instanceof Uint8Array ? v : new Uint8Array(v);
  }
  return out;
}

async function withFontLoaderRetry<T>(
  fonts: Readonly<Record<string, FontSource>> | undefined,
  fontLoader: FontLoader | undefined,
  run: (mergedFonts: Record<string, Uint8Array> | undefined) => Promise<T>,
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
        merged = { ...merged, [fontName]: u8 };
        return await run(merged);
      }
    }
    throw err;
  }
}

function extractIncludeGraphicsTargets(latex: string): readonly string[] {
  const targets = new Set<string>();
  const stripped = latex
    .split(/\r?\n/)
    .map((line) => line.replace(/(^|[^\\])%.*$/, "$1"))
    .join("\n");
  const re = /\\includegraphics(?:\[[^\]]*\])?\{([^}]+)\}/g;
  let match: RegExpExecArray | null = re.exec(stripped);
  while (match !== null) {
    const raw = (match[1] ?? "").trim();
    if (raw.length > 0) {
      targets.add(raw);
    }
    match = re.exec(stripped);
  }
  return Array.from(targets);
}

function classifyAssetTarget(
  target: string,
): "relative" | "safe-url" | "unsafe" {
  const trimmed = target.trim();
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:|^\/\//.test(trimmed)) {
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === "data:") {
        return "safe-url";
      }
      if (
        (parsed.protocol === "https:" || parsed.protocol === "http:") &&
        !isBlockedPrivateHost(parsed.hostname)
      ) {
        return "safe-url";
      }
      return "unsafe";
    } catch {
      return "unsafe";
    }
  }
  if (trimmed.includes("..") || trimmed.includes("\\")) {
    return "unsafe";
  }
  return "relative";
}

async function resolveLatexAssets(
  latex: string,
  options?: LatexToPdfOptions,
): Promise<{
  readonly resolvedImages: Readonly<Record<string, Uint8Array>>;
  readonly assetWarnings: readonly {
    readonly code: string;
    readonly message: string;
    readonly target: string;
  }[];
}> {
  const resolvedImages: Record<string, Uint8Array> = Object.create(
    null,
  ) as Record<string, Uint8Array>;
  const assetWarnings: {
    readonly code: string;
    readonly message: string;
    readonly target: string;
  }[] = [];
  const policy = options?.onAssetError ?? "placeholder";

  if (options?.assets !== undefined) {
    for (const [k, bytes] of Object.entries(options.assets)) {
      const key = k.trim();
      if (key === "__proto__" || key === "constructor" || key === "prototype") {
        continue;
      }
      if (bytes.byteLength > 0 && bytes.byteLength <= MAX_LATEX_ASSET_BYTES) {
        resolvedImages[key] = bytes;
      }
    }
  }

  for (const target of extractIncludeGraphicsTargets(latex)) {
    if (Object.hasOwn(resolvedImages, target)) {
      continue;
    }
    const kind = classifyAssetTarget(target);
    if (kind === "unsafe") {
      if (policy === "throw") {
        throw new PdfError(
          "PDF4008_ASSET_LOAD_FAILED",
          "manipulate",
          `Unsafe or invalid LaTeX asset path/URL: ${target}`,
          true,
          { target, reason: "unsafe_url" },
        );
      }
      if (policy === "placeholder") {
        assetWarnings.push({
          code: "asset-failed",
          message: `Blocked or invalid LaTeX asset "${target}".`,
          target,
        });
      }
      continue;
    }

    try {
      let loaded: Uint8Array | undefined;
      if (options?.assetFetcher !== undefined) {
        loaded = await options.assetFetcher(target, options.signal);
      } else if (kind === "safe-url" && target.startsWith("data:")) {
        const comma = target.indexOf(",");
        if (comma !== -1 && target.slice(0, comma).includes(";base64")) {
          const b64 = target.slice(comma + 1);
          if (Math.floor((b64.length * 3) / 4) > MAX_LATEX_ASSET_BYTES) {
            throw new Error("asset_too_large");
          }
          const bin = atob(b64);
          loaded = new Uint8Array(bin.length);
          for (let i = 0; i < bin.length; i++) {
            loaded[i] = bin.charCodeAt(i);
          }
        }
      } else if (kind === "safe-url") {
        loaded = await fetchSafeBytes(target, {
          signal: options?.signal,
          maxBytes: MAX_LATEX_ASSET_BYTES,
        });
      } else if (policy === "throw") {
        throw new Error("missing_asset");
      }

      if (loaded !== undefined && loaded.byteLength > MAX_LATEX_ASSET_BYTES) {
        throw new Error("asset_too_large");
      } else if (loaded !== undefined && loaded.byteLength > 0) {
        resolvedImages[target] = loaded;
      } else if (loaded !== undefined && loaded.byteLength === 0) {
        throw new Error("empty_asset");
      }
    } catch (err) {
      const reason = err instanceof Error ? err.message : String(err);
      if (policy === "throw") {
        throw new PdfError(
          "PDF4008_ASSET_LOAD_FAILED",
          "manipulate",
          `Failed to load LaTeX asset "${target}": ${reason}`,
          true,
          { target, reason },
        );
      }
      if (policy === "placeholder") {
        assetWarnings.push({
          code: "asset-failed",
          message: `LaTeX asset "${target}" could not be loaded: ${reason}`,
          target,
        });
      }
    }
  }

  return { resolvedImages, assetWarnings };
}

export async function convertPdfToLatex(
  input: PdfInput | PdfDocumentHandle,
  options?: PdfToLatexOptions,
): Promise<PdfToLatexResult> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "PDF-to-LaTeX conversion aborted.",
      true,
      { stage: "convertPdfToLatex" },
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
      readonly meta: RawLatexMeta;
    }>(
      "exportLatex",
      {
        handleId: Number(handle.id),
        options: {
          pages: options?.pages,
          startPage: options?.startPage,
          endPage: options?.endPage,
          includePreamble: options?.includePreamble,
          documentClass: options?.documentClass,
          packages: options?.packages,
          tableStyle: options?.tableStyle,
          normalizeNfc: options?.normalizeNfc,
          dehyphenate: options?.dehyphenate,
          stripHeadersFooters: options?.stripHeadersFooters,
          useOutlineHeadings: options?.useOutlineHeadings,
          detectCodeBlocks: options?.detectCodeBlocks,
          escapeSpecialChars: options?.escapeSpecialChars,
          imageMode: options?.imageMode,
          assetPathPrefix: options?.assetPathPrefix,
          maxTotalAssetBytes: options?.maxTotalAssetBytes,
          maxInlineDataUrlBytes: options?.maxInlineDataUrlBytes,
        },
      },
      2,
      options?.signal,
    );

    return {
      latex: res.meta.latex,
      preamble: res.meta.preamble,
      body: res.meta.body,
      pageCount: res.meta.pageCount,
      pages: res.meta.pages,
      assets: unpackAssets(res.bytes, res.meta.assets),
      warnings: res.meta.warnings,
      isBestEffortReflow: true,
    };
  } finally {
    for (const h of owned) {
      await h.dispose();
    }
  }
}

export const pdfToLatex: typeof convertPdfToLatex = convertPdfToLatex;

export async function convertLatexToPdfWithReport(
  latex: string,
  options?: LatexToPdfOptions,
): Promise<LatexToPdfResult> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "LaTeX-to-PDF conversion aborted.",
      true,
      { stage: "convertLatexToPdf" },
    );
  }
  if (typeof latex !== "string") {
    throw new PdfError(
      "PDF4017_LATEX_SYNTAX_ERROR",
      "parse",
      "LaTeX input must be a string.",
      true,
      { field: "latex" },
    );
  }

  const { resolvedImages, assetWarnings } = await resolveLatexAssets(
    latex,
    options,
  );

  const compiled = await withFontLoaderRetry(
    options?.fonts,
    options?.fontLoader,
    (fonts) =>
      schedulePdfOp<LatexToPdfResult>(
        "convertLatex",
        {
          spec: {
            latex,
            title: options?.title ?? options?.metadata?.title ?? undefined,
            metadata: options?.metadata,
            documentClass: options?.documentClass,
            pageSize: options?.pageSize,
            orientation: options?.orientation,
            marginsPt: options?.marginsPt,
            headerText: options?.headerText,
            footerText: options?.footerText,
            pagination: options?.pagination,
            subsetFonts: options?.subsetFonts,
            strictMode: options?.strictMode,
            maxMacroDepth: options?.maxMacroDepth,
            maxMacroExpansions: options?.maxMacroExpansions,
            fonts,
            resolvedImages,
            assetWarnings,
            onAssetError: options?.onAssetError,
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
      diagnostics: compiled.diagnostics,
      warnings: compiled.warnings,
    };
  }

  return compiled;
}

export async function convertLatexToPdf(
  latex: string,
  options?: LatexToPdfOptions,
): Promise<Uint8Array> {
  const res = await convertLatexToPdfWithReport(latex, options);
  return res.pdfBytes;
}

export const latexToPdf: typeof convertLatexToPdf = convertLatexToPdf;
