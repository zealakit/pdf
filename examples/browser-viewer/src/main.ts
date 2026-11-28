import { createPdfViewer } from "@zealakit/pdf-vanilla";

export function mountPdfDemo(root: HTMLElement): () => void {
  const viewer = createPdfViewer(root, {
    pageCount: 10,
    initialPage: 0,
    initialZoom: 1,
  });
  return () => viewer.destroy();
}
