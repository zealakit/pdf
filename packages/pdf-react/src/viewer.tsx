"use client";

import {
  useEffect,
  useMemo,
  useRef,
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
  const internalControllerRef = useRef<PdfViewerController | null>(null);
  if (externalController === undefined && internalControllerRef.current === null) {
    internalControllerRef.current = createPdfViewerController({
      pageCount,
      initialPage,
      initialZoom,
    });
  }
  const controller = externalController ?? internalControllerRef.current!;

  useEffect(() => {
    if (pageCount !== undefined) {
      controller.setPageCount(pageCount);
    }
  }, [controller, pageCount]);

  const status = useSyncExternalStore(
    controller.store.subscribe,
    () => controller.store.getSnapshot().status,
    () => controller.store.getSnapshot().status,
  );
  const currentPage = useSyncExternalStore(
    controller.store.subscribe,
    () => controller.store.getSnapshot().currentPage,
    () => controller.store.getSnapshot().currentPage,
  );
  const currentPageCount = useSyncExternalStore(
    controller.store.subscribe,
    () => controller.store.getSnapshot().pageCount,
    () => controller.store.getSnapshot().pageCount,
  );

  useEffect(() => {
    if (rootEl === null) return;
    return controller.bindRegion(rootEl);
  }, [controller, rootEl]);

  useEffect(() => {
    return () => {
      if (externalController === undefined) {
        internalControllerRef.current?.destroy();
        internalControllerRef.current = null;
      }
    };
  }, [externalController]);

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
        data-state={status}
        data-current-page={currentPage}
        data-page-count={currentPageCount}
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
  const zoom = useSyncExternalStore(
    controller.store.subscribe,
    () => controller.store.getSnapshot().zoom,
    () => controller.store.getSnapshot().zoom,
  );
  const userOnScroll = rest.onScroll;
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-viewport"
      data-zoom={zoom}
      onScroll={(e: React.UIEvent<HTMLDivElement>) => {
        const el = e.currentTarget;
        controller.setScrollViewport(el.scrollTop, el.clientHeight);
        userOnScroll?.(e);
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
  const isActive = useSyncExternalStore(
    controller.store.subscribe,
    () => controller.store.getSnapshot().currentPage === pageIndex,
    () => controller.store.getSnapshot().currentPage === pageIndex,
  );
  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-page"
      data-page-index={pageIndex}
      data-active={isActive ? "true" : "false"}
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
