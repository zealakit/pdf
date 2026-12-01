import { openPdf } from "../api.js";
import type {
  PdfCallOptions,
  PdfDocumentHandle,
  PdfInput,
  PdfMetadata,
  PdfRectPt,
} from "../types.js";
import { schedulePdfOp } from "../worker-scheduler.js";

export type DiffPdfOptions = PdfCallOptions & {
  readonly basePassword?: string | undefined;
  readonly revisedPassword?: string | undefined;
  readonly alignPages?: boolean | undefined;
  readonly ignoreWhitespace?: boolean | undefined;
  readonly ignoreCase?: boolean | undefined;
  readonly detectNumericChanges?: boolean | undefined;
  readonly compareForms?: boolean | undefined;
  readonly compareMetadata?: boolean | undefined;
  readonly maxChanges?: number | undefined;
};

export type PdfDiffChangeKind = "added" | "deleted" | "modified" | "moved";

export type PdfDiffChange = {
  readonly kind: PdfDiffChangeKind;
  readonly pageIndexBase: number | null;
  readonly pageIndexRevised: number | null;
  readonly baseText: string | null;
  readonly revisedText: string | null;
  readonly baseRectsPt: readonly PdfRectPt[];
  readonly revisedRectsPt: readonly PdfRectPt[];
  readonly numericDelta?:
    | { readonly from: number; readonly to: number }
    | undefined;
};

export type PdfPageDiffSummary = {
  readonly status: "unchanged" | "modified" | "inserted" | "deleted" | "moved";
  readonly pageIndexBase: number | null;
  readonly pageIndexRevised: number | null;
  readonly similarityScore: number;
  readonly changeCount: number;
};

export type PdfFieldDiff = {
  readonly fieldName: string;
  readonly baseValue: string | boolean | readonly string[] | null;
  readonly revisedValue: string | boolean | readonly string[] | null;
};

export type PdfDiffResult = {
  readonly identical: boolean;
  readonly pageSummaries: readonly PdfPageDiffSummary[];
  readonly changes: readonly PdfDiffChange[];
  readonly truncated: boolean;
  readonly fieldDiffs: readonly PdfFieldDiff[];
  readonly metadataDiffs: readonly {
    readonly key: keyof PdfMetadata;
    readonly before: string | null;
    readonly after: string | null;
  }[];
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

export async function diffPdfs(
  baseInput: PdfInput | PdfDocumentHandle,
  revisedInput: PdfInput | PdfDocumentHandle,
  options?: DiffPdfOptions,
): Promise<PdfDiffResult> {
  const owned: PdfDocumentHandle[] = [];
  try {
    const baseHandle = isDocumentHandle(baseInput)
      ? baseInput
      : await openPdf(baseInput, {
          password: options?.basePassword,
          signal: options?.signal,
          limits: options?.limits,
        });
    if (!isDocumentHandle(baseInput)) {
      owned.push(baseHandle);
    }
    const revHandle = isDocumentHandle(revisedInput)
      ? revisedInput
      : await openPdf(revisedInput, {
          password: options?.revisedPassword,
          signal: options?.signal,
          limits: options?.limits,
        });
    if (!isDocumentHandle(revisedInput)) {
      owned.push(revHandle);
    }
    return await schedulePdfOp<PdfDiffResult>(
      "diffPdfs",
      {
        baseHandleId: Number(baseHandle.id),
        revisedHandleId: Number(revHandle.id),
        options: {
          alignPages: options?.alignPages,
          ignoreWhitespace: options?.ignoreWhitespace,
          ignoreCase: options?.ignoreCase,
          detectNumericChanges: options?.detectNumericChanges,
          compareForms: options?.compareForms,
          compareMetadata: options?.compareMetadata,
          maxChanges: options?.maxChanges,
        },
      },
      2,
      options?.signal,
    );
  } finally {
    await Promise.all(owned.map((h) => h.dispose().catch(() => undefined)));
  }
}
