"use client";

import {
  useMemo,
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import {
  createPdfEditorExtensions,
  type PdfEditorExtensions,
} from "@zealakit/pdf-ui-core/extensions";

import { Slot } from "./as-child.js";

export type PdfAnnotationLayerProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly extensions?: PdfEditorExtensions | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfAnnotationLayer({
  asChild,
  extensions: externalExt,
  children,
  ...rest
}: PdfAnnotationLayerProps) {
  const ext = useMemo(
    () => externalExt ?? createPdfEditorExtensions(),
    [externalExt],
  );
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
    >
      {children}
    </Slot>
  );
}
