import { generatePdfWithMeta, openPdf } from "../api.js";
import {
  PdfError,
  type FontLoader,
  type FontSource,
  type GeneratePdfSpec,
  type PdfBlockSpec,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfExportAsset,
  type PdfExportImageMode,
  type PdfExportWarning,
  type PdfExportWarningCode,
  type PdfInput,
  type PdfMetadata,
  type PdfPaginationPolicy,
  type PdfTextRun,
} from "../types.js";
import { schedulePdfOp } from "../worker-scheduler.js";

export type {
  PdfExportAsset,
  PdfExportImageMode,
  PdfExportWarning,
  PdfExportWarningCode,
};

export type PdfToMarkdownOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly pages?: readonly number[] | undefined;
  readonly startPage?: number | undefined;
  readonly endPage?: number | undefined;
  readonly includeFrontmatter?: boolean | undefined;
  readonly includePageMarkers?: boolean | undefined;
  readonly pageMarkerFormat?: "comment" | "hr" | "none" | undefined;
  readonly normalizeNfc?: boolean | undefined;
  readonly dehyphenate?: boolean | undefined;
  readonly stripHeadersFooters?: boolean | undefined;
  readonly useOutlineHeadings?: boolean | undefined;
  readonly baseHeadingLevel?: 1 | 2 | 3 | undefined;
  readonly detectCodeBlocks?: boolean | undefined;
  readonly imageMode?: PdfExportImageMode | undefined;
  readonly assetPathPrefix?: string | undefined;
  readonly maxTotalAssetBytes?: number | undefined;
  readonly maxInlineDataUrlBytes?: number | undefined;
};

export type PdfMarkdownPage = {
  readonly pageIndex: number;
  readonly markdown: string;
  readonly wordCount: number;
  readonly headingCount: number;
  readonly tableCount: number;
  readonly imageCount: number;
};

export type PdfToMarkdownResult = {
  readonly markdown: string;
  readonly frontmatter: Readonly<Record<string, string | number>> | null;
  readonly pageCount: number;
  readonly pages: readonly PdfMarkdownPage[];
  readonly assets: readonly PdfExportAsset[];
  readonly warnings: readonly PdfExportWarning[];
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

type RawMarkdownMeta = {
  readonly markdown: string;
  readonly frontmatter: Readonly<Record<string, string | number>> | null;
  readonly pageCount: number;
  readonly pages: readonly PdfMarkdownPage[];
  readonly assets: readonly RawAssetMeta[];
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

function unpackAssets(
  packed: Uint8Array,
  metas: readonly RawAssetMeta[],
): readonly PdfExportAsset[] {
  const out: PdfExportAsset[] = [];
  let offset = 0;
  for (const m of metas) {
    const end = offset + m.byteLength;
    const bytes = packed.slice(offset, end);
    offset = end;
    out.push({
      assetId: m.assetId,
      pageIndex: m.pageIndex,
      fileName: m.fileName,
      mimeType: m.mimeType,
      widthPx: m.widthPx,
      heightPx: m.heightPx,
      bytes,
    });
  }
  return out;
}

export async function convertPdfToMarkdown(
  input: PdfInput | PdfDocumentHandle,
  options?: PdfToMarkdownOptions,
): Promise<PdfToMarkdownResult> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "PDF-to-Markdown conversion aborted.",
      true,
      { stage: "convertPdfToMarkdown" },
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
      readonly meta: RawMarkdownMeta;
    }>(
      "exportMarkdown",
      {
        handleId: Number(handle.id),
        options: {
          pages: options?.pages,
          startPage: options?.startPage,
          endPage: options?.endPage,
          includeFrontmatter: options?.includeFrontmatter,
          includePageMarkers: options?.includePageMarkers,
          pageMarkerFormat: options?.pageMarkerFormat,
          normalizeNfc: options?.normalizeNfc,
          dehyphenate: options?.dehyphenate,
          stripHeadersFooters: options?.stripHeadersFooters,
          useOutlineHeadings: options?.useOutlineHeadings,
          baseHeadingLevel: options?.baseHeadingLevel,
          detectCodeBlocks: options?.detectCodeBlocks,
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
      markdown: res.meta.markdown,
      frontmatter: res.meta.frontmatter,
      pageCount: res.meta.pageCount,
      pages: res.meta.pages,
      assets: unpackAssets(res.bytes, res.meta.assets),
      warnings: res.meta.warnings,
    };
  } finally {
    for (const h of owned) {
      await h.dispose();
    }
  }
}

export type MarkdownToPdfOptions = PdfCallOptions & {
  readonly title?: string | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
  readonly pageSize?: GeneratePdfSpec["pageSize"] | undefined;
  readonly orientation?: GeneratePdfSpec["orientation"] | undefined;
  readonly marginsPt?: GeneratePdfSpec["marginsPt"] | undefined;
  readonly headerText?: string | undefined;
  readonly footerText?: string | undefined;
  readonly pagination?: PdfPaginationPolicy | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
};

export type MarkdownToPdfReport = {
  readonly pdfBytes: Uint8Array;
  readonly pageCount: number;
  readonly blockCount: number;
};

function parseInlineMarkdownRuns(line: string): readonly PdfTextRun[] {
  const runs: PdfTextRun[] = [];
  const tokenRe =
    /(`[^`]+`|\*\*[^*`]+\*\*|__[^_`]+__|~~[^~`]+~~|\*[^*`]+\*|_[^_`]+_|\[((?:\\\]|[^\]])+)\]\(([^)]+)\))/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null = tokenRe.exec(line);
  while (match !== null) {
    if (match.index > lastIndex) {
      runs.push({ text: line.slice(lastIndex, match.index) });
    }
    const token = match[0];
    if (
      (token.startsWith("**") && token.endsWith("**")) ||
      (token.startsWith("__") && token.endsWith("__"))
    ) {
      runs.push({ text: token.slice(2, -2), bold: true });
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      runs.push({ text: token.slice(2, -2), strikeout: true });
    } else if (
      (token.startsWith("*") && token.endsWith("*")) ||
      (token.startsWith("_") && token.endsWith("_"))
    ) {
      runs.push({ text: token.slice(1, -1), italic: true });
    } else if (token.startsWith("`") && token.endsWith("`")) {
      runs.push({ text: token.slice(1, -1), code: true });
    } else if (match[2] !== undefined && match[3] !== undefined) {
      let safeUrl: string | undefined;
      try {
        const parsed = new URL(match[3]);
        if (
          parsed.protocol === "https:" ||
          parsed.protocol === "http:" ||
          parsed.protocol === "mailto:"
        ) {
          safeUrl = parsed.toString();
        }
      } catch {
        safeUrl = undefined;
      }
      runs.push({
        text: match[2].replace(/\\([\\\]])/g, "$1"),
        underline: safeUrl !== undefined,
        linkUrl: safeUrl,
      });
    } else {
      runs.push({ text: token });
    }
    lastIndex = match.index + token.length;
    match = tokenRe.exec(line);
  }
  if (lastIndex < line.length) {
    runs.push({ text: line.slice(lastIndex) });
  }
  return runs.length > 0 ? runs : [{ text: line }];
}

export function parseMarkdownToBlocks(
  markdown: string,
): readonly PdfBlockSpec[] {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const blocks: PdfBlockSpec[] = [];
  let i = 0;

  while (i < lines.length) {
    const raw = lines[i] ?? "";
    const trimmed = raw.trim();
    if (trimmed.length === 0) {
      i++;
      continue;
    }

    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim() || undefined;
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !(lines[i] ?? "").trim().startsWith("```")) {
        codeLines.push(lines[i] ?? "");
        i++;
      }
      i++;
      blocks.push({
        kind: "codeBlock",
        code: codeLines.join("\n"),
        language: lang,
      });
      continue;
    }

    const headingMatch = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (headingMatch !== null) {
      const level = Math.min(4, (headingMatch[1] ?? "#").length) as
        | 1
        | 2
        | 3
        | 4;
      const text = (headingMatch[2] ?? "").trim();
      blocks.push({
        kind: "heading",
        level,
        text,
        runs: parseInlineMarkdownRuns(text),
      });
      i++;
      continue;
    }

    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push({ kind: "horizontalRule" });
      i++;
      continue;
    }

    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && (lines[i] ?? "").trim().startsWith(">")) {
        quoteLines.push((lines[i] ?? "").trim().replace(/^>\s?/, ""));
        i++;
      }
      const qText = quoteLines.join(" ");
      blocks.push({
        kind: "blockquote",
        text: qText,
        runs: parseInlineMarkdownRuns(qText),
      });
      continue;
    }

    if (
      trimmed.startsWith("|") &&
      i + 1 < lines.length &&
      /^\|?[\s:|-]+\|?$/.test((lines[i + 1] ?? "").trim())
    ) {
      const splitRow = (row: string): string[] =>
        row
          .trim()
          .replace(/^\|/, "")
          .replace(/\|$/, "")
          .split("|")
          .map((c) => c.trim());
      const headers = splitRow(trimmed);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && (lines[i] ?? "").trim().startsWith("|")) {
        rows.push(splitRow(lines[i] ?? ""));
        i++;
      }
      blocks.push({ kind: "table", headers, rows });
      continue;
    }

    if (/^([-*+]\s+|\d+\.\s+)/.test(trimmed)) {
      const ordered = /^\d+\.\s+/.test(trimmed);
      const items: {
        readonly text: string;
        readonly runs: readonly PdfTextRun[];
      }[] = [];
      while (i < lines.length) {
        const cur = (lines[i] ?? "").trim();
        const m = ordered
          ? /^\d+\.\s+(.*)$/.exec(cur)
          : /^[-*+]\s+(.*)$/.exec(cur);
        if (m === null) {
          break;
        }
        const itemText = m[1] ?? "";
        items.push({
          text: itemText,
          runs: parseInlineMarkdownRuns(itemText),
        });
        i++;
      }
      blocks.push({ kind: "list", ordered, items });
      continue;
    }

    const paraLines: string[] = [];
    while (i < lines.length) {
      const cur = (lines[i] ?? "").trim();
      if (
        cur.length === 0 ||
        cur.startsWith("```") ||
        /^#{1,6}\s+/.test(cur) ||
        cur.startsWith(">") ||
        /^(-{3,}|\*{3,}|_{3,})$/.test(cur) ||
        /^([-*+]\s+|\d+\.\s+)/.test(cur)
      ) {
        break;
      }
      paraLines.push(cur);
      i++;
    }
    if (paraLines.length === 0) {
      paraLines.push(trimmed);
      i++;
    }
    const paraText = paraLines.join(" ");
    blocks.push({
      kind: "paragraph",
      text: paraText,
      runs: parseInlineMarkdownRuns(paraText),
    });
  }

  return blocks;
}

export async function convertMarkdownToPdfWithReport(
  markdown: string,
  options?: MarkdownToPdfOptions,
): Promise<MarkdownToPdfReport> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "Markdown-to-PDF conversion aborted.",
      true,
      { stage: "convertMarkdownToPdf" },
    );
  }
  const blocks = parseMarkdownToBlocks(markdown);
  const { pdfBytes, pageCount } = await generatePdfWithMeta(
    {
      title: options?.title,
      metadata: options?.metadata,
      pageSize: options?.pageSize,
      orientation: options?.orientation,
      marginsPt: options?.marginsPt,
      headerText: options?.headerText,
      footerText: options?.footerText,
      pagination: options?.pagination,
      subsetFonts: options?.subsetFonts,
      fonts: options?.fonts,
      fontLoader: options?.fontLoader,
      blocks,
    },
    { signal: options?.signal },
  );
  return {
    pdfBytes,
    pageCount,
    blockCount: blocks.length,
  };
}

export async function convertMarkdownToPdf(
  markdown: string,
  options?: MarkdownToPdfOptions,
): Promise<Uint8Array> {
  const res = await convertMarkdownToPdfWithReport(markdown, options);
  return res.pdfBytes;
}
