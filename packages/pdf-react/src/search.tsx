"use client";

import {
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";

import { Slot } from "./as-child.js";
import { usePdfContext } from "./context.js";

export type PdfSearchBarProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfSearchBar({
  asChild,
  children,
  ...rest
}: PdfSearchBarProps) {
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
      defaultTag="div"
      data-slot="pdf-search-bar"
      data-hit-count={state.searchHits.length}
      data-active-hit={state.activeHitIndex}
      slotRole="search"
    >
      {children}
    </Slot>
  );
}
