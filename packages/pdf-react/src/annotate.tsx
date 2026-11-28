"use client";

import {
  useEffect,
  useMemo,
  useSyncExternalStore,
  type HTMLAttributes,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from "react";
import type { PdfAnnotationRecord } from "@zealakit/pdf";
import {
  createPdfEditorExtensions,
  type PdfEditorExtensions,
} from "@zealakit/pdf-ui-core/extensions";

import { Slot } from "./as-child.js";

export type PdfAnnotationLayerProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly extensions?: PdfEditorExtensions | undefined;
  readonly existingAnnotations?: readonly PdfAnnotationRecord[] | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfAnnotationLayer({
  asChild,
  extensions: externalExt,
  existingAnnotations,
  children,
  ...rest
}: PdfAnnotationLayerProps) {
  const ext = useMemo(
    () => externalExt ?? createPdfEditorExtensions(),
    [externalExt],
  );
  useEffect(() => {
    if (existingAnnotations !== undefined) {
      ext.hydrateAnnotations(existingAnnotations);
    }
  }, [ext, existingAnnotations]);
  const state = useSyncExternalStore(
    ext.store.subscribe,
    ext.store.getSnapshot,
    ext.store.getSnapshot,
  );
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-annotation-layer"
      data-tool={state.activeTool}
      data-annotation-count={state.annotations.length}
      data-redaction-count={state.redactions.length}
    >
      {children}
    </Slot>
  );
}

export type PdfRedactionToolProps = HTMLAttributes<HTMLButtonElement> & {
  readonly asChild?: boolean | undefined;
  readonly extensions?: PdfEditorExtensions | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfRedactionTool({
  asChild,
  extensions: externalExt,
  onClick,
  children,
  ...rest
}: PdfRedactionToolProps) {
  const ext = useMemo(
    () => externalExt ?? createPdfEditorExtensions(),
    [externalExt],
  );
  const state = useSyncExternalStore(
    ext.store.subscribe,
    ext.store.getSnapshot,
    ext.store.getSnapshot,
  );
  const active = state.activeTool === "redact";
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
          ext.setTool(active ? "select" : "redact");
        }
      }}
    >
      {children}
    </Slot>
  );
}
