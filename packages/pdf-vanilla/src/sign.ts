import type { PdfSignatureVerificationItem } from "@zealakit/pdf/sign";

export function attachPdfSignatureLayer(
  container: HTMLElement,
  signatures: readonly PdfSignatureVerificationItem[] = [],
): () => void {
  container.setAttribute("data-slot", "pdf-signature-layer");
  container.setAttribute("data-signature-count", String(signatures.length));
  return () => {};
}
