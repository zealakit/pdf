"use client";

import type { HTMLAttributes, ReactNode } from "react";
import type { PdfDiffChange } from "@zealakit/pdf/diff";

import { Slot } from "./as-child.js";

export type PdfDiffOverlayProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly changes: readonly PdfDiffChange[];
  readonly pageIndex: number;
  readonly scale?: number | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfDiffOverlay({
  asChild,
  changes,
  pageIndex,
  scale = 1,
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
          ).map((r) => (
            <div
              key={`${c.kind}-${r.x}-${r.y}-${r.width}-${r.height}`}
              data-slot="pdf-diff-rect"
              data-diff-kind={c.kind}
              style={{
                position: "absolute",
                left: `${r.x * scale}px`,
                top: `${r.y * scale}px`,
                width: `${r.width * scale}px`,
                height: `${r.height * scale}px`,
                pointerEvents: "none",
              }}
            />
          )),
        )}
    </Slot>
  );
}
