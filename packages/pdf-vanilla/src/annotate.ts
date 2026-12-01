import type { PdfAnnotationRecord } from "@zealakit/pdf";

export function attachPdfAnnotationLayer(
  container: HTMLElement,
  annotations: readonly PdfAnnotationRecord[] = [],
): () => void {
  container.setAttribute("data-slot", "pdf-annotation-layer");
  container.setAttribute("data-annotation-count", String(annotations.length));
  return () => {};
}
