"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import {
  extractText,
  generatePdf,
  initPdfWasm,
  inspectPdf,
  openPdf,
  searchText,
  type PdfRectPt,
} from "@zealakit/pdf";
import {
  convertHtmlToPdfWithReport,
  convertPdfToHtml,
} from "@zealakit/pdf/html";
import {
  convertLatexToPdfWithReport,
  convertPdfToLatex,
} from "@zealakit/pdf/latex";
import { convertPdfToMarkdown } from "@zealakit/pdf/markdown";
import { renderPage } from "@zealakit/pdf/render";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import { DEFAULT_LATEX_SAMPLE } from "../../../shared/latex-presets.js";
import {
  formatBytes,
  generateMultiPageShowcasePdf,
} from "../../../shared/workbench-helpers.js";

function downloadFileBytes(
  bytes: Uint8Array,
  filename: string,
  mime: string,
): void {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const url = URL.createObjectURL(new Blob([copy.buffer], { type: mime }));
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function PdfWorkbenchClient() {
  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const [pageCount, setPageCount] = useState(1);
  const [pageIndex, setPageIndex] = useState(0);
  const [pageWidthPt, setPageWidthPt] = useState(595);
  const [pageHeightPt, setPageHeightPt] = useState(842);
  const [zoom, setZoom] = useState(1);
  const [toolMode, setToolMode] = useState<"pan" | "note" | "redact">("pan");
  const [pendingNotes, setPendingNotes] = useState<
    Array<{
      id: string;
      pageIndex: number;
      pointPt: { x: number; y: number };
      text: string;
    }>
  >([]);
  const [pendingRedacts, setPendingRedacts] = useState<
    Array<{ id: string; pageIndex: number; rectPt: PdfRectPt }>
  >([]);
  const [canvasSize, setCanvasSize] = useState<{ w: number; h: number }>({
    w: 1,
    h: 1,
  });
  const redactStartRef = useRef<{ x: number; y: number } | null>(null);
  const [extracted, setExtracted] = useState("");
  const [exportText, setExportText] = useState(
    "Click PDF -> HTML, Markdown, or LaTeX to convert.",
  );
  const [exportKind, setExportKind] = useState<"html" | "md" | "tex">("html");
  const [matchCount, setMatchCount] = useState(0);
  const [status, setStatus] = useState("Initializing Wasm…");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const viewportWrapRef = useRef<HTMLDivElement | null>(null);

  const loadPdf = useCallback(
    async (bytes: Uint8Array, label: string, fit = true) => {
      setPdfBytes(bytes);
      setPageIndex(0);
      setPendingNotes([]);
      setPendingRedacts([]);
      const [info, texts, matches] = await Promise.all([
        inspectPdf(bytes),
        extractText(bytes),
        searchText(bytes, { query: "Lorem" }),
      ]);
      const wPt = info.pages[0]?.widthPt ?? 595;
      const hPt = info.pages[0]?.heightPt ?? 842;
      setPageCount(info.pageCount);
      setPageWidthPt(wPt);
      setPageHeightPt(hPt);
      if (fit) {
        const avail = Math.max(
          320,
          (viewportWrapRef.current?.clientWidth ?? 700) - 44,
        );
        setZoom(Math.min(2, Math.max(0.5, avail / wPt)));
      }
      setExtracted(texts[0]?.text ?? "");
      setMatchCount(matches.length);
      setStatus(
        `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`,
      );
    },
    [],
  );

  useEffect(() => {
    void (async () => {
      await initPdfWasm({ core: "/api/wasm?name=core" });
      const r = await fetch("/api/samples?name=pdf");
      await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
    })();
  }, [loadPdf]);

  useEffect(() => {
    if (!pdfBytes) return;
    void (async () => {
      const rendered = await renderPage(pdfBytes, pageIndex, {
        format: "raw-rgba",
        scale: zoom,
      });
      const c = canvasRef.current;
      if (c && rendered.format === "raw-rgba") {
        c.width = rendered.widthPx;
        c.height = rendered.heightPx;
        setCanvasSize({ w: rendered.widthPx, h: rendered.heightPx });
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
  }, [pdfBytes, pageIndex, zoom]);

  const toPdfPt = (e: React.PointerEvent) => {
    const c = canvasRef.current;
    if (!c) return { x: 0, y: 0 };
    const rect = c.getBoundingClientRect();
    const nx = Math.max(
      0,
      Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)),
    );
    const ny = Math.max(
      0,
      Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)),
    );
    return { x: nx * pageWidthPt, y: (1 - ny) * pageHeightPt };
  };

  const applyEdits = async () => {
    if (!pdfBytes) return;
    let working = pdfBytes;
    if (pendingNotes.length > 0 || pendingRedacts.length > 0) {
      const doc = await openPdf(working);
      const byPage = new Map<number, PdfRectPt[]>();
      for (const r of pendingRedacts) {
        const list = byPage.get(r.pageIndex) ?? [];
        list.push(r.rectPt);
        byPage.set(r.pageIndex, list);
      }
      working = await doc.applyEditsAndExport({
        saveMode: pendingRedacts.length > 0 ? "rewrite" : undefined,
        annotations: pendingNotes.map((n, i) => ({
          kind: "note" as const,
          id: `nx-${Date.now()}-${i}`,
          pageUid: `p${n.pageIndex}`,
          pageIndex: n.pageIndex,
          pointPt: n.pointPt,
          content: n.text,
          color: "#facc15",
        })),
        redactions: Array.from(byPage.entries()).map(([pIdx, rectsPt]) => ({
          pageIndex: pIdx,
          rectsPt,
          fillColor: "#000000",
        })),
      });
      await doc.dispose();
    }
    await loadPdf(working, "saved.pdf", false);
  };

  const cw = canvasSize.w;
  const ch = canvasSize.h;

  return (
    <main className="workbench">
      <header className="masthead">
        <div>
          <p className="eyebrow">@zealakit/pdf · Next.js App Router</p>
          <h1>PDF Enterprise Workbench</h1>
          <p className="lede">
            Fit-Width viewer, interactive sticky notes & redactions,
            HTML/Markdown conversion with _sample/sample (1).pdf.
          </p>
        </div>
      </header>

      <div className="panel" style={{ marginBottom: 16 }}>
        <div className="toolbar-row">
          <button
            type="button"
            data-active={toolMode === "note"}
            onClick={() => setToolMode((m) => (m === "note" ? "pan" : "note"))}
          >
            Place Note
          </button>
          <button
            type="button"
            data-active={toolMode === "redact"}
            onClick={() =>
              setToolMode((m) => (m === "redact" ? "pan" : "redact"))
            }
          >
            Draw Redact
          </button>
          <button
            type="button"
            className="btn-primary"
            onClick={() => void applyEdits()}
          >
            Apply & Save PDF
          </button>
          <button
            type="button"
            onClick={() => {
              if (pdfBytes)
                downloadFileBytes(
                  pdfBytes,
                  "nextjs-output.pdf",
                  "application/pdf",
                );
            }}
          >
            Download PDF
          </button>
          <button
            type="button"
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
          <div className="panel" ref={viewportWrapRef}>
            <PdfToolbar className="toolbar-row" style={{ marginBottom: 10 }}>
              <button
                type="button"
                disabled={pageIndex <= 0}
                onClick={() => setPageIndex((p) => Math.max(0, p - 1))}
              >
                Prev
              </button>
              <span className="pill">
                Page {pageIndex + 1} / {pageCount}
              </span>
              <button
                type="button"
                disabled={pageIndex + 1 >= pageCount}
                onClick={() =>
                  setPageIndex((p) => Math.min(pageCount - 1, p + 1))
                }
              >
                Next
              </button>
              <button
                type="button"
                onClick={() => {
                  const avail = Math.max(
                    320,
                    (viewportWrapRef.current?.clientWidth ?? 700) - 44,
                  );
                  setZoom(Math.min(2, Math.max(0.5, avail / pageWidthPt)));
                }}
              >
                Fit Width
              </button>
              <button
                type="button"
                onClick={() => setZoom((z) => Math.max(0.4, z - 0.15))}
              >
                −
              </button>
              <span className="pill">{Math.round(zoom * 100)}%</span>
              <button
                type="button"
                onClick={() => setZoom((z) => Math.min(2.5, z + 0.15))}
              >
                +
              </button>
            </PdfToolbar>
            <PdfViewport>
              <PdfPage
                pageIndex={pageIndex}
                className="page-stage"
                data-tool={toolMode}
                onPointerDown={(e) => {
                  const pt = toPdfPt(e);
                  if (toolMode === "note") {
                    setPendingNotes((prev) => [
                      ...prev,
                      {
                        id: `nx-note-${Date.now()}-${prev.length}`,
                        pageIndex,
                        pointPt: pt,
                        text: `Next.js note #${prev.length + 1}`,
                      },
                    ]);
                  } else if (toolMode === "redact") {
                    redactStartRef.current = pt;
                  }
                }}
                onPointerUp={(e) => {
                  if (toolMode !== "redact" || !redactStartRef.current) return;
                  const pt = toPdfPt(e);
                  const s = redactStartRef.current;
                  redactStartRef.current = null;
                  setPendingRedacts((prev) => [
                    ...prev,
                    {
                      id: `nx-redact-${Date.now()}-${prev.length}`,
                      pageIndex,
                      rectPt: {
                        x: Math.min(s.x, pt.x),
                        y: Math.min(s.y, pt.y),
                        width: Math.max(24, Math.abs(pt.x - s.x)),
                        height: Math.max(16, Math.abs(pt.y - s.y)),
                      },
                    },
                  ]);
                }}
              >
                <canvas ref={canvasRef} />
                {pendingNotes
                  .filter((n) => n.pageIndex === pageIndex)
                  .map((n) => (
                    <div
                      key={n.id}
                      className="note-pin-badge"
                      style={{
                        left: `${(n.pointPt.x / pageWidthPt) * cw}px`,
                        top: `${((pageHeightPt - n.pointPt.y) / pageHeightPt) * ch}px`,
                      }}
                      title={n.text}
                    >
                      N
                    </div>
                  ))}
                {pendingRedacts
                  .filter((r) => r.pageIndex === pageIndex)
                  .map((r) => (
                    <div
                      key={r.id}
                      className="pending-redact-box"
                      style={{
                        left: `${(r.rectPt.x / pageWidthPt) * cw}px`,
                        top: `${((pageHeightPt - (r.rectPt.y + r.rectPt.height)) / pageHeightPt) * ch}px`,
                        width: `${(r.rectPt.width / pageWidthPt) * cw}px`,
                        height: `${(r.rectPt.height / pageHeightPt) * ch}px`,
                      }}
                    >
                      REDACT
                    </div>
                  ))}
              </PdfPage>
            </PdfViewport>
          </div>
          <aside className="panel">
            <h3>Extracted Text</h3>
            <div className="text-preview">{extracted}</div>
            <h3 style={{ marginTop: 14 }}>PDF ↔ HTML / Markdown / LaTeX</h3>
            <div className="toolbar-row" style={{ marginBottom: 8 }}>
              <button
                type="button"
                onClick={async () => {
                  if (!pdfBytes) return;
                  const r = await convertPdfToHtml(pdfBytes);
                  setExportKind("html");
                  setExportText(r.html);
                }}
              >
                PDF → HTML
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (!pdfBytes) return;
                  const r = await convertPdfToMarkdown(pdfBytes);
                  setExportKind("md");
                  setExportText(r.markdown);
                }}
              >
                PDF → Markdown
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (!pdfBytes) return;
                  const r = await convertPdfToLatex(pdfBytes, {
                    includePreamble: true,
                    tableStyle: "booktabs",
                  });
                  setExportKind("tex");
                  setExportText(r.latex);
                }}
              >
                PDF → LaTeX
              </button>
              <button
                type="button"
                onClick={async () => {
                  const res =
                    await convertLatexToPdfWithReport(DEFAULT_LATEX_SAMPLE);
                  await loadPdf(res.pdfBytes, "latex-compiled.pdf");
                  setStatus(
                    `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics)`,
                  );
                }}
              >
                LaTeX → PDF
              </button>
              <button
                type="button"
                onClick={() =>
                  downloadFileBytes(
                    new TextEncoder().encode(exportText),
                    exportKind === "html"
                      ? "nextjs-export.html"
                      : exportKind === "tex"
                        ? "nextjs-export.tex"
                        : "nextjs-export.md",
                    exportKind === "html"
                      ? "text/html"
                      : exportKind === "tex"
                        ? "application/x-latex"
                        : "text/markdown",
                  )
                }
              >
                Download
              </button>
            </div>
            <div className="text-preview">{exportText}</div>
          </aside>
        </section>
      </PdfRoot>
    </main>
  );
}
