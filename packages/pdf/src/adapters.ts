import { generatePdf } from "./api.js";
import {
  PdfError,
  type ExportTableOptions,
  type PdfBlockSpec,
  type PdfCallOptions,
  type PdfRichDocumentAdapter,
  type PdfTableCellSpec,
  type PdfTableColumnSpec,
  type PdfTableStreamAdapter,
} from "./types.js";

function isSafeLinkUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    return (
      u.protocol === "https:" ||
      u.protocol === "http:" ||
      u.protocol === "mailto:"
    );
  } catch {
    return false;
  }
}

function validateBlockUrls(block: PdfBlockSpec): void {
  if ("runs" in block && block.runs !== undefined) {
    for (const r of block.runs) {
      if (r.linkUrl !== undefined && !isSafeLinkUrl(r.linkUrl)) {
        throw new PdfError(
          "PDF4004_GENERATE_SPEC_INVALID",
          "manipulate",
          `Unsafe linkUrl rejected: ${r.linkUrl}`,
          true,
          { field: "linkUrl" },
        );
      }
    }
  }
  if (block.kind === "box") {
    for (const child of block.children) {
      validateBlockUrls(child);
    }
  }
}

export async function exportDocumentToPdf<TSource>(
  source: TSource,
  adapter: PdfRichDocumentAdapter<TSource>,
  options?: PdfCallOptions,
): Promise<Uint8Array> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "Document export aborted.",
      true,
      { stage: "exportDocumentToPdf" },
    );
  }
  const spec = await adapter.toGenerateSpec(source);
  for (const b of spec.blocks) {
    validateBlockUrls(b);
  }
  return generatePdf(spec, options);
}

function defaultCellFormat<TRow>(
  row: TRow,
  col: PdfTableColumnSpec,
): string | PdfTableCellSpec {
  if (
    row !== null &&
    typeof row === "object" &&
    col.key !== undefined &&
    Object.hasOwn(row, col.key)
  ) {
    const val = (row as Record<string, unknown>)[col.key];
    return val === null || val === undefined ? "" : String(val);
  }
  return "";
}

export async function exportTableToPdf<
  TSource,
  TRow = Readonly<Record<string, unknown>>,
>(
  source: TSource,
  adapter: PdfTableStreamAdapter<TSource, TRow>,
  options?: ExportTableOptions,
): Promise<Uint8Array> {
  if (options?.signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "Table export aborted.",
      true,
      { stage: "exportTableToPdf" },
    );
  }

  const columns = await adapter.getColumns(source);
  if (columns.length === 0) {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "manipulate",
      "exportTableToPdf requires at least one column.",
      true,
      { field: "columns" },
    );
  }

  const chunkSize = Math.max(1, options?.chunkSize ?? 500);
  const maxRows = options?.maxRows ?? 100_000;
  const formatCell = adapter.formatCell ?? defaultCellFormat;

  const richRows: (string | PdfTableCellSpec)[][] = [];
  let rowIndex = 0;

  for await (const row of adapter.getRows(source, {
    signal: options?.signal,
  })) {
    if (options?.signal?.aborted) {
      throw new PdfError(
        "PDF1005_ABORTED",
        "runtime",
        "Table export aborted.",
        true,
        { stage: "exportTableToPdf" },
      );
    }
    if (rowIndex >= maxRows) {
      break;
    }
    const formatted = columns.map((col) => formatCell(row, col, rowIndex));
    richRows.push(formatted);
    rowIndex += 1;
    if (rowIndex % chunkSize === 0) {
      await Promise.resolve();
    }
  }

  const title = options?.title ?? adapter.getTitle?.(source);
  return generatePdf(
    {
      title,
      pageSize: options?.pageSize,
      orientation: options?.orientation,
      marginsPt: options?.marginsPt,
      headerText: options?.headerText,
      footerText: options?.footerText,
      fonts: options?.fonts,
      fontLoader: options?.fontLoader,
      blocks: [
        {
          kind: "table",
          headers: columns.map((c) => c.header),
          rows: [],
          columns,
          richRows,
          repeatHeader: options?.repeatHeader ?? true,
          wideTableStrategy: options?.wideTableStrategy ?? "scale-to-fit",
          pinnedColumnCount: options?.pinnedColumnCount,
        },
      ],
    },
    options,
  );
}
