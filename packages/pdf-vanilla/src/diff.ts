import type { PdfDiffChange } from "@zealakit/pdf/diff";

export type PdfVanillaDiffOptions = {
  readonly pageIndex: number;
  readonly changes: readonly PdfDiffChange[];
  readonly scale?: number | undefined;
};

export function attachPdfDiff(
  container: HTMLElement,
  options: PdfVanillaDiffOptions,
): () => void {
  const scale = options.scale ?? 1;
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
      const box = container.ownerDocument.createElement("div");
      box.setAttribute("data-slot", "pdf-diff-rect");
      box.setAttribute("data-diff-kind", c.kind);
      box.style.setProperty("position", "absolute");
      box.style.setProperty("left", `${r.x * scale}px`);
      box.style.setProperty("top", `${r.y * scale}px`);
      box.style.setProperty("width", `${r.width * scale}px`);
      box.style.setProperty("height", `${r.height * scale}px`);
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
