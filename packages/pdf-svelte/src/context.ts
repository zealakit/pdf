import { getContext, setContext } from "svelte";
import { PdfError } from "@zealakit/pdf";
import type { PdfViewerController } from "@zealakit/pdf-ui-core/view";

export type PdfSvelteContext = {
  readonly controller: PdfViewerController;
};

const CTX_KEY = Symbol("zealakit-pdf-svelte");

export function setPdfContext(ctx: PdfSvelteContext): void {
  setContext(CTX_KEY, ctx);
}

export function getPdfContext(): PdfSvelteContext {
  const ctx = getContext<PdfSvelteContext | undefined>(CTX_KEY);
  if (ctx === undefined) {
    throw new PdfError(
      "PDF6001_MISSING_CONTEXT",
      "ui",
      "PDF primitives must be rendered inside PdfRoot.",
      false,
    );
  }
  return ctx;
}
