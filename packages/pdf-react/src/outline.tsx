"use client";

import {
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import type { PdfOutlineNode } from "@zealakit/pdf";

import { Slot } from "./as-child.js";
import { usePdfContext } from "./context.js";

export type PdfOutlineRenderContext = {
  readonly nodes: readonly PdfOutlineNode[];
  readonly navigateTo: (pageIndex: number) => void;
};

export type PdfOutlineProps = Omit<HTMLAttributes<HTMLElement>, "children"> & {
  readonly asChild?: boolean | undefined;
  readonly children?:
    | ReactNode
    | ((ctx: PdfOutlineRenderContext) => ReactNode)
    | undefined;
};

export function PdfOutline({ asChild, children, ...rest }: PdfOutlineProps) {
  const { controller } = usePdfContext();
  const state = useSyncExternalStore(
    controller.store.subscribe,
    controller.store.getSnapshot,
    controller.store.getSnapshot,
  );
  const navigateTo = (pageIndex: number) => {
    controller.goToPage(pageIndex);
  };

  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="nav"
      data-slot="pdf-outline"
      aria-label="Document outline"
    >
      {typeof children === "function"
        ? children({ nodes: state.outline, navigateTo })
        : (children ??
          state.outline.map((node) => (
            <button
              key={`${node.title}-${node.pageIndex ?? 0}`}
              type="button"
              onClick={() => navigateTo(node.pageIndex ?? 0)}
            >
              {node.title}
            </button>
          )))}
    </Slot>
  );
}
