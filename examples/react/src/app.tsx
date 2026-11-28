import {
  PdfPage,
  PdfRoot,
  PdfToolbar,
  PdfViewport,
  usePdfState,
} from "@zealakit/pdf-react";
import { PdfOutline } from "@zealakit/pdf-react/outline";
import { PdfSearch } from "@zealakit/pdf-react/search";
import { PdfThumbnails } from "@zealakit/pdf-react/thumbnails";

function ToolbarControls() {
  const state = usePdfState();
  return (
    <PdfToolbar>
      <span>
        Page {state.currentPage + 1} / {state.pageCount} (Zoom{" "}
        {Math.round(state.zoom * 100)}%)
      </span>
    </PdfToolbar>
  );
}

export function App() {
  return (
    <main>
      <h1>@zealakit/pdf — React 7-Subpath Headless Viewer</h1>
      <PdfRoot asChild pageCount={3}>
        <section aria-label="PDF document viewer">
          <ToolbarControls />
          <PdfSearch />
          <PdfOutline />
          <PdfThumbnails />
          <PdfViewport>
            <PdfPage pageIndex={0}>Page 1 content</PdfPage>
            <PdfPage pageIndex={1}>Page 2 content</PdfPage>
            <PdfPage pageIndex={2}>Page 3 content</PdfPage>
          </PdfViewport>
        </section>
      </PdfRoot>
    </main>
  );
}
