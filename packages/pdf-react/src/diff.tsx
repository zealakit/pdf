"use client";

import type { HTMLAttributes, ReactNode } from "react";
import type { PdfDiffChange } from "@zealakit/pdf/diff";
import { pdfRectPtToCssRect } from "@zealakit/pdf-ui-core";

import { Slot } from "./as-child.js";

export type PdfDiffOverlayProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly changes: readonly PdfDiffChange[];
  readonly pageIndex: number;
  readonly scale?: number | undefined;
  readonly pageHeightPt?: number | undefined;
  readonly pageWidthPt?: number | undefined;
  readonly rotation?: 0 | 90 | 180 | 270 | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfDiffOverlay({
  asChild,
  changes,
  pageIndex,
  scale = 1,
  pageHeightPt = 792,
  pageWidthPt = 612,
  rotation = 0,
  children,
  ...rest
}: PdfDiffOverlayProps) {
  const pageChanges = changes.filter(
    (c) => c.pageIndexBase === pageIndex || c.pageIndexRevised === pageIndex,
  );

  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-diff-overlay"
      data-page-index={pageIndex}
      data-change-count={pageChanges.length}
    >
      {children ??
        pageChanges.flatMap((c) =>
          (c.pageIndexRevised === pageIndex
            ? c.revisedRectsPt
            : c.baseRectsPt
          ).map((r) => {
            const cssRect = pdfRectPtToCssRect(
              r,
              pageHeightPt,
              scale,
              rotation,
              pageWidthPt,
            );
            return (
              <div
                key={`${c.kind}-${r.x}-${r.y}-${r.width}-${r.height}`}
                data-slot="pdf-diff-rect"
                data-diff-kind={c.kind}
                style={{
                  position: "absolute",
                  left: `${cssRect.left}px`,
                  top: `${cssRect.top}px`,
                  width: `${cssRect.width}px`,
                  height: `${cssRect.height}px`,
                  pointerEvents: "none",
                }}
              />
            );
          }),
        )}
    </Slot>
  );
}
