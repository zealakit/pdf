"use client";

import {
  useState,
  type HTMLAttributes,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from "react";
import type { PdfAnnotationRecord } from "@zealakit/pdf";

import { Slot } from "./as-child.js";

export type PdfAnnotationLayerProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly existingAnnotations?: readonly PdfAnnotationRecord[] | undefined;
  readonly redactionCount?: number | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfAnnotationLayer({
  asChild,
  existingAnnotations = [],
  redactionCount = 0,
  children,
  ...rest
}: PdfAnnotationLayerProps) {
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-annotation-layer"
      data-existing={existingAnnotations.length > 0 ? "true" : "false"}
      data-annotation-count={existingAnnotations.length}
      data-redaction-count={redactionCount}
    >
      {children}
    </Slot>
  );
}

export type PdfRedactionToolProps = HTMLAttributes<HTMLButtonElement> & {
  readonly asChild?: boolean | undefined;
  readonly active?: boolean | undefined;
  readonly onToggle?: ((nextActive: boolean) => void) | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfRedactionTool({
  asChild,
  active: controlledActive,
  onToggle,
  onClick,
  children,
  ...rest
}: PdfRedactionToolProps) {
  const [uncontrolledActive, setUncontrolledActive] = useState(false);
  const active = controlledActive ?? uncontrolledActive;
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="button"
      data-slot="pdf-redaction-tool"
      data-state={active ? "active" : "idle"}
      aria-pressed={active}
      onClick={(e: ReactMouseEvent<HTMLButtonElement>) => {
        onClick?.(e);
        if (!e.defaultPrevented) {
          const next = !active;
          if (controlledActive === undefined) {
            setUncontrolledActive(next);
          }
          onToggle?.(next);
        }
      }}
    >
      {children}
    </Slot>
  );
}
