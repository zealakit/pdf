import type { PdfViewerController } from "@zealakit/pdf-ui-core";

export function attachPdfThumbnails(
  container: HTMLElement,
  controller: PdfViewerController,
): () => void {
  container.setAttribute("data-slot", "pdf-thumbnail-strip");
  container.setAttribute("aria-label", "Page thumbnails");
  const sync = () => {
    container.setAttribute(
      "data-page-count",
      String(controller.store.getSnapshot().pageCount),
    );
  };
  sync();
  return controller.store.subscribe(sync);
}
