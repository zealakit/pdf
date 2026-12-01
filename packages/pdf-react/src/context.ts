"use client";

import { createContext, useContext } from "react";
import { PdfError } from "@zealakit/pdf";
import type { PdfViewerController } from "@zealakit/pdf-ui-core/view";

export type PdfContextValue = {
  readonly controller: PdfViewerController;
  readonly getRootElement: () => HTMLElement | null;
};

export const PdfContext = createContext<PdfContextValue | null>(null);

export function usePdfContext(): PdfContextValue {
  const ctx = useContext(PdfContext);
  if (ctx === null) {
    throw new PdfError(
      "PDF6001_MISSING_CONTEXT",
      "ui",
      "PDF primitives must be rendered inside <PdfRoot>.",
      false,
    );
  }
  return ctx;
}
