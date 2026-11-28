import {
  createPdfViewerController,
  type PdfViewerController,
} from "@zealakit/pdf-ui-core";

export type PdfVanillaViewerOptions = {
  readonly pageCount?: number | undefined;
  readonly initialPage?: number | undefined;
  readonly initialZoom?: number | undefined;
};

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

  const sync = () => {
    const st = controller.store.getSnapshot();
    root.setAttribute("data-state", st.status);
    root.setAttribute("data-current-page", String(st.currentPage));
    root.setAttribute("data-page-count", String(st.pageCount));
    root.setAttribute("data-zoom", String(st.zoom));
  };
  sync();
  const unsub = controller.store.subscribe(sync);

  return {
    controller,
    destroy() {
      unsub();
      unbind();
      controller.destroy();
    },
  };
}
