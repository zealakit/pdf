"use client";

import { useEffect, useRef, useState } from "react";
import {
  extractText,
  generatePdf,
  initPdfWasm,
  inspectPdf,
  searchText,
} from "@zealakit/pdf";
import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
import { renderPage } from "@zealakit/pdf/render";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import {
  formatBytes,
  generateMultiPageShowcasePdf,
} from "../../../shared/workbench-helpers.js";

export function PdfWorkbenchClient() {
  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const [pageCount, setPageCount] = useState(1);
  const [extracted, setExtracted] = useState("");
  const [matchCount, setMatchCount] = useState(0);
  const [status, setStatus] = useState("Initializing Wasm…");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  async function loadPdf(bytes: Uint8Array, label: string) {
    setPdfBytes(bytes);
    const [info, texts, matches] = await Promise.all([
      inspectPdf(bytes),
      extractText(bytes),
      searchText(bytes, { query: "Lorem" }),
    ]);
    setPageCount(info.pageCount);
    setExtracted(texts[0]?.text ?? "");
    setMatchCount(matches.length);
    setStatus(
      `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`,
    );
  }

  useEffect(() => {
    void (async () => {
      await initPdfWasm({ core: "/api/wasm?name=core" });
      const r = await fetch("/api/samples?name=pdf");
      await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
    })();
  }, []);

  useEffect(() => {
    if (!pdfBytes) return;
    void (async () => {
      const rendered = await renderPage(pdfBytes, 0, {
        format: "raw-rgba",
        scale: 1,
      });
      const c = canvasRef.current;
      if (c && rendered.format === "raw-rgba") {
        c.width = rendered.widthPx;
        c.height = rendered.heightPx;
        const ctx = c.getContext("2d");
        if (ctx) {
          ctx.putImageData(
            new ImageData(
              new Uint8ClampedArray(rendered.rgba),
              rendered.widthPx,
              rendered.heightPx,
            ),
            0,
            0,
          );
        }
      }
    })();
  }, [pdfBytes]);

  return (
    <main className="workbench">
      <header className="masthead">
        <div>
          <p className="eyebrow">@zealakit/pdf · Next.js App Router</p>
          <h1>PDF Enterprise Workbench</h1>
          <p className="lede">
            Client-side Wasm served via App Router API routes with
            _sample/sample (1).pdf.
          </p>
        </div>
      </header>

      <div className="panel" style={{ marginBottom: 16 }}>
        <div className="toolbar-row">
          <button
            type="button"
            className="btn-primary"
            onClick={() =>
              void generateMultiPageShowcasePdf(generatePdf).then((b) =>
                loadPdf(b, "blueprint.pdf"),
              )
            }
          >
            Multi-Page Blueprint
          </button>
          <button
            type="button"
            onClick={() =>
              void convertHtmlToPdfWithReport(
                "<h1>Báo cáo Next.js</h1><p>Vector HTML-to-PDF</p>",
              ).then((r) => loadPdf(r.pdfBytes, "html.pdf"))
            }
          >
            HTML-to-PDF
          </button>
          <span className="pill">Lorem matches: {matchCount}</span>
        </div>
        <div className="status-banner">{status}</div>
      </div>

      <PdfRoot pageCount={pageCount}>
        <section className="split-layout">
          <div className="panel">
            <PdfToolbar className="toolbar-row" style={{ marginBottom: 10 }}>
              <span className="pill">Page 1 / {pageCount}</span>
            </PdfToolbar>
            <PdfViewport>
              <PdfPage pageIndex={0} className="page-stage">
                <canvas ref={canvasRef} />
              </PdfPage>
            </PdfViewport>
          </div>
          <aside className="panel">
            <h3>Extracted Text</h3>
            <div className="text-preview">{extracted}</div>
          </aside>
        </section>
      </PdfRoot>
    </main>
  );
}
