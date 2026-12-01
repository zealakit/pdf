"use client";

import type { HTMLAttributes, ReactNode } from "react";
import type { PdfSignatureVerificationItem } from "@zealakit/pdf/sign";

import { Slot } from "./as-child.js";

export type PdfSignatureLayerProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly signatures?: readonly PdfSignatureVerificationItem[] | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfSignatureLayer({
  asChild,
  signatures = [],
  children,
  ...rest
}: PdfSignatureLayerProps) {
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-signature-layer"
      data-signature-count={signatures.length}
    >
      {children}
    </Slot>
  );
}
