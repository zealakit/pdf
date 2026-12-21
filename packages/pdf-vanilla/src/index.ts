import {
  createPdfViewerController,
  type PdfViewerController,
} from "@zealakit/pdf-ui-core";

export type PdfVanillaViewerOptions = {
  readonly pageCount?: number | undefined;
  readonly initialPage?: number | undefined;
  readonly initialZoom?: number | undefined;
  readonly viewport?: HTMLElement | undefined;
};

export function attachPdfViewport(
  viewport: HTMLElement,
  controller: PdfViewerController,
): () => void {
  viewport.setAttribute("data-slot", "pdf-viewport");
  const syncZoom = () => {
    viewport.setAttribute(
      "data-zoom",
      String(controller.store.getSnapshot().zoom),
    );
  };
  syncZoom();
  const onScroll = () => {
    controller.setScrollViewport(viewport.scrollTop, viewport.clientHeight);
  };
  viewport.addEventListener("scroll", onScroll);
  const unsub = controller.store.subscribe(syncZoom);
  return () => {
    viewport.removeEventListener("scroll", onScroll);
    unsub();
  };
}

export function createPdfViewer(
  root: HTMLElement,
  options?: PdfVanillaViewerOptions,
): {
  readonly controller: PdfViewerController;
  readonly destroy: () => void;
} {
  const controller = createPdfViewerController({
    pageCount: options?.pageCount,
    initialPage: options?.initialPage,
    initialZoom: options?.initialZoom,
  });

  root.setAttribute("data-slot", "pdf-root");
  root.setAttribute("role", "region");
  root.setAttribute("tabindex", root.getAttribute("tabindex") ?? "0");
  const unbind = controller.bindRegion(root);

  const viewportEl =
    options?.viewport ??
    root.querySelector<HTMLElement>('[data-slot="pdf-viewport"]');
  const unbindViewport =
    viewportEl !== null ? attachPdfViewport(viewportEl, controller) : null;

  let lastPage = -1;
  const sync = () => {
    const st = controller.store.getSnapshot();
    root.setAttribute("data-state", st.status);
    root.setAttribute("data-current-page", String(st.currentPage));
    root.setAttribute("data-page-count", String(st.pageCount));
    root.setAttribute("data-zoom", String(st.zoom));
    if (st.currentPage !== lastPage) {
      lastPage = st.currentPage;
      const pageEls = root.querySelectorAll<HTMLElement>(
        '[data-slot="pdf-page"][data-page-index]',
      );
      for (const pageEl of pageEls) {
        const idx = Number(pageEl.getAttribute("data-page-index"));
        pageEl.setAttribute(
          "data-active",
          idx === st.currentPage ? "true" : "false",
        );
      }
    }
  };
  sync();
  const unsub = controller.store.subscribe(sync);

  return {
    controller,
    destroy() {
      unsub();
      unbindViewport?.();
      unbind();
      controller.destroy();
    },
  };
}
