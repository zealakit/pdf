import type { PdfDiffChange } from "@zealakit/pdf/diff";
import { pdfRectPtToCssRect } from "@zealakit/pdf-ui-core";

export type PdfVanillaDiffOptions = {
  readonly pageIndex: number;
  readonly changes: readonly PdfDiffChange[];
  readonly scale?: number | undefined;
  readonly pageHeightPt?: number | undefined;
  readonly pageWidthPt?: number | undefined;
  readonly rotation?: 0 | 90 | 180 | 270 | undefined;
};

export function attachPdfDiff(
  container: HTMLElement,
  options: PdfVanillaDiffOptions,
): () => void {
  const scale = options.scale ?? 1;
  const pageHeightPt = options.pageHeightPt ?? 792;
  const pageWidthPt = options.pageWidthPt ?? 612;
  const rotation = options.rotation ?? 0;
  const pageChanges = options.changes.filter(
    (c) =>
      c.pageIndexBase === options.pageIndex ||
      c.pageIndexRevised === options.pageIndex,
  );
  container.setAttribute("data-slot", "pdf-diff-overlay");
  container.setAttribute("data-page-index", String(options.pageIndex));
  container.setAttribute("data-change-count", String(pageChanges.length));

  const created: HTMLElement[] = [];
  for (const c of pageChanges) {
    const rects =
      c.pageIndexRevised === options.pageIndex
        ? c.revisedRectsPt
        : c.baseRectsPt;
    for (const r of rects) {
      const css = pdfRectPtToCssRect(
        r,
        pageHeightPt,
        scale,
        rotation,
        pageWidthPt,
      );
      const box = container.ownerDocument.createElement("div");
      box.setAttribute("data-slot", "pdf-diff-rect");
      box.setAttribute("data-diff-kind", c.kind);
      box.style.setProperty("position", "absolute");
      box.style.setProperty("left", `${css.left}px`);
      box.style.setProperty("top", `${css.top}px`);
      box.style.setProperty("width", `${css.width}px`);
      box.style.setProperty("height", `${css.height}px`);
      box.style.setProperty("pointer-events", "none");
      container.appendChild(box);
      created.push(box);
    }
  }

  return () => {
    for (const el of created) {
      el.remove();
    }
  };
}
