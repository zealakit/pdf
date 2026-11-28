import "./styles.css";
import { createPdfViewer } from "@zealakit/pdf-vanilla";

const root = document.getElementById("pdf-viewer");
const prevBtn = document.getElementById("prev-page");
const nextBtn = document.getElementById("next-page");
const indicator = document.getElementById("page-indicator");

if (root !== null) {
  const viewer = createPdfViewer(root, {
    pageCount: 5,
    initialPage: 0,
    initialZoom: 1,
  });
  const sync = () => {
    const st = viewer.controller.store.getSnapshot();
    if (indicator !== null) {
      indicator.textContent = `Page ${st.currentPage + 1} / ${st.pageCount}`;
    }
  };
  sync();
  viewer.controller.store.subscribe(sync);
  prevBtn?.addEventListener("click", () => {
    const st = viewer.controller.store.getSnapshot();
    viewer.controller.goToPage(st.currentPage - 1);
  });
  nextBtn?.addEventListener("click", () => {
    const st = viewer.controller.store.getSnapshot();
    viewer.controller.goToPage(st.currentPage + 1);
  });
}
