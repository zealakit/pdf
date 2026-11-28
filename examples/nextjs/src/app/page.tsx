import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import { PdfOutline } from "@zealakit/pdf-react/outline";

// Server Component directly composing @zealakit/pdf-react primitives:
// works because leaf primitives carry "use client" internally.
export default function Page() {
  return (
    <main>
      <h1>@zealakit/pdf — Next.js App Router</h1>
      <PdfRoot asChild pageCount={2}>
        <section aria-label="PDF viewer">
          <PdfToolbar>Toolbar</PdfToolbar>
          <PdfOutline />
          <PdfViewport>
            <PdfPage pageIndex={0}>Page 1</PdfPage>
            <PdfPage pageIndex={1}>Page 2</PdfPage>
          </PdfViewport>
        </section>
      </PdfRoot>
    </main>
  );
}
