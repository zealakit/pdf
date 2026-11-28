"use client";

import {
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import type { PdfOutlineNode } from "@zealakit/pdf";

import { Slot } from "./as-child.js";
import { usePdfContext } from "./context.js";

export type PdfOutlineProps = HTMLAttributes<HTMLElement> & {
  readonly asChild?: boolean | undefined;
  readonly renderItem?:
    | ((node: PdfOutlineNode, navigate: () => void) => ReactNode)
    | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfOutline({
  asChild,
  renderItem,
  children,
  ...rest
}: PdfOutlineProps) {
  const { controller } = usePdfContext();
  const state = useSyncExternalStore(
    controller.store.subscribe,
    controller.store.getSnapshot,
    controller.store.getSnapshot,
  );

  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="nav"
      data-slot="pdf-outline"
      aria-label="Document outline"
    >
      {children ??
        state.outline.map((node) =>
          renderItem ? (
            renderItem(node, () => controller.goToPage(node.pageIndex ?? 0))
          ) : (
            <button
              key={`${node.title}-${node.pageIndex ?? 0}`}
              type="button"
              onClick={() => controller.goToPage(node.pageIndex ?? 0)}
            >
              {node.title}
            </button>
          ),
        )}
    </Slot>
  );
}
