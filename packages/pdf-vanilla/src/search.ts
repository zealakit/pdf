import type { PdfViewerController } from "@zealakit/pdf-ui-core";

export function attachPdfSearchBar(
  container: HTMLElement,
  controller: PdfViewerController,
): () => void {
  container.setAttribute("data-slot", "pdf-search-bar");
  container.setAttribute("role", "search");
  const sync = () => {
    const st = controller.store.getSnapshot();
    container.setAttribute("data-hit-count", String(st.searchHits.length));
    container.setAttribute("data-active-hit", String(st.activeHitIndex));
  };
  sync();
  return controller.store.subscribe(sync);
}
