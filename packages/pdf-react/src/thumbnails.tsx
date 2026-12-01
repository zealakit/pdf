"use client";

import {
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";

import { Slot } from "./as-child.js";
import { usePdfContext } from "./context.js";

export type PdfThumbnailsProps = HTMLAttributes<HTMLElement> & {
  readonly asChild?: boolean | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfThumbnails({
  asChild,
  children,
  ...rest
}: PdfThumbnailsProps) {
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
      defaultTag="aside"
      data-slot="pdf-thumbnails"
      aria-label="Page thumbnails"
    >
      {children ??
        Array.from({ length: state.pageCount }, (_, idx) => (
          <button
            key={idx}
            type="button"
            data-slot="pdf-thumbnail"
            data-page-index={idx}
            aria-current={state.currentPage === idx ? "page" : undefined}
            onClick={() => controller.goToPage(idx)}
          >
            {idx + 1}
          </button>
        ))}
    </Slot>
  );
}
