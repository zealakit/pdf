import type { AcroFormField } from "@zealakit/pdf";

export function attachPdfFormLayer(
  container: HTMLElement,
  fields: readonly AcroFormField[] = [],
): () => void {
  container.setAttribute("data-slot", "pdf-form-layer");
  container.setAttribute("data-field-count", String(fields.length));
  return () => {};
}
