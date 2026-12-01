import type { PdfViewerController } from "@zealakit/pdf-ui-core";

export function attachPdfOutline(
  container: HTMLElement,
  controller: PdfViewerController,
): () => void {
  container.setAttribute("data-slot", "pdf-outline");
  container.setAttribute("aria-label", "Document outline");
  const created: HTMLElement[] = [];

  const render = () => {
    for (const el of created.splice(0)) el.remove();
    for (const node of controller.store.getSnapshot().outline) {
      const btn = container.ownerDocument.createElement("button");
      btn.type = "button";
      btn.textContent = node.title;
      btn.addEventListener("click", () =>
        controller.goToPage(node.pageIndex ?? 0),
      );
      container.appendChild(btn);
      created.push(btn);
    }
  };
  render();
  const unsub = controller.store.subscribe(render);

  return () => {
    unsub();
    for (const el of created) el.remove();
  };
}
