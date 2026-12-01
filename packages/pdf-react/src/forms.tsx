"use client";

import type { HTMLAttributes, ReactNode } from "react";
import type { AcroFormField } from "@zealakit/pdf";

import { Slot } from "./as-child.js";

export type PdfFormLayerProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly fields?: readonly AcroFormField[] | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfFormLayer({
  asChild,
  fields = [],
  children,
  ...rest
}: PdfFormLayerProps) {
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-form-layer"
      data-field-count={fields.length}
    >
      {children}
    </Slot>
  );
}
