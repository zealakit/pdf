"use client";

import {
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import {
  createPdfViewerController,
  type PdfViewerController,
  type PdfViewerState,
} from "@zealakit/pdf-ui-core/view";

import { Slot } from "./as-child.js";
import { PdfContext, usePdfContext } from "./context.js";

export type PdfRootProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly pageCount?: number | undefined;
  readonly initialPage?: number | undefined;
  readonly initialZoom?: number | undefined;
  readonly controller?: PdfViewerController | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfRoot({
  asChild,
  pageCount,
  initialPage,
  initialZoom,
  controller: externalController,
  children,
  ...rest
}: PdfRootProps) {
  const [rootEl, setRootEl] = useState<HTMLElement | null>(null);
  const controller = useMemo(
    () =>
      externalController ??
      createPdfViewerController({ pageCount, initialPage, initialZoom }),
    [externalController, pageCount, initialPage, initialZoom],
  );
  const state = useSyncExternalStore(
    controller.store.subscribe,
    controller.store.getSnapshot,
    controller.store.getSnapshot,
  );

  useEffect(() => {
    if (rootEl === null) return;
    return controller.bindRegion(rootEl);
  }, [controller, rootEl]);

  useEffect(() => {
    return () => {
      if (externalController === undefined) controller.destroy();
    };
  }, [controller, externalController]);

  const ctx = useMemo(
    () => ({ controller, getRootElement: () => rootEl }),
    [controller, rootEl],
  );

  return (
    <PdfContext.Provider value={ctx}>
      <Slot
        {...rest}
        asChild={asChild}
        defaultTag="div"
        onNode={(node) => {
          setRootEl(node instanceof HTMLElement ? node : null);
        }}
        data-slot="pdf-root"
        data-state={state.status}
        data-current-page={state.currentPage}
        data-page-count={state.pageCount}
        tabIndex={rest.tabIndex ?? 0}
        slotRole="region"
      >
        {children}
      </Slot>
    </PdfContext.Provider>
  );
}

export type PdfViewportProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfViewport({ asChild, children, ...rest }: PdfViewportProps) {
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
      data-slot="pdf-viewport"
      data-zoom={state.zoom}
      onScroll={(e: React.UIEvent<HTMLDivElement>) => {
        const el = e.currentTarget;
        controller.setScrollViewport(el.scrollTop, el.clientHeight);
      }}
    >
      {children}
    </Slot>
  );
}

export type PdfPageProps = HTMLAttributes<HTMLDivElement> & {
  readonly pageIndex: number;
  readonly asChild?: boolean | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfPage({
  pageIndex,
  asChild,
  children,
  ...rest
}: PdfPageProps) {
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
      data-slot="pdf-page"
      data-page-index={pageIndex}
      data-active={state.currentPage === pageIndex ? "true" : "false"}
    >
      {children}
    </Slot>
  );
}

export type PdfToolbarProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfToolbar({ asChild, children, ...rest }: PdfToolbarProps) {
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-toolbar"
      slotRole="toolbar"
    >
      {children}
    </Slot>
  );
}

export function usePdfState(): PdfViewerState {
  const { controller } = usePdfContext();
  return useSyncExternalStore(
    controller.store.subscribe,
    controller.store.getSnapshot,
    controller.store.getSnapshot,
  );
}
