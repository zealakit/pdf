/* oxlint-disable next/no-img-element, react/set-state-in-effect */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  convertToPdfA,
  embedOcrTextLayer,
  extractOutline,
  extractText,
  generatePdf,
  getAnnotations,
  getLayers,
  inspectPdf,
  openPdf,
  optimizePdf,
  searchText,
  validatePdfArchival,
  type PdfAnnotationRecord,
  type PdfArchivalReport,
  type PdfInspection,
  type PdfLayerInfo,
  type PdfOutlineNode,
  type PdfPageText,
  type PdfSearchMatch,
} from "@zealakit/pdf";
import { diffPdfs, type PdfDiffResult } from "@zealakit/pdf/diff";
import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
import { renderPage } from "@zealakit/pdf/render";
import {
  createWebCryptoSigner,
  signPdfCryptographic,
  verifyPdfSignatures,
  type PdfSignatureVerificationReport,
} from "@zealakit/pdf/sign";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import {
  PdfAnnotationLayer,
  PdfRedactionTool,
} from "@zealakit/pdf-react/annotate";
import { PdfDiffOverlay } from "@zealakit/pdf-react/diff";
import { PdfLayerList } from "@zealakit/pdf-react/layers";
import { PdfOutline } from "@zealakit/pdf-react/outline";
import { PdfSearch } from "@zealakit/pdf-react/search";
import { PdfThumbnails } from "@zealakit/pdf-react/thumbnails";
import {
  buildSelfSignedX509WithSpki,
  formatBytes,
  generateDiffPairPdfs,
  generateMultiPageShowcasePdf,
} from "../../shared/workbench-helpers.js";

async function generateEphemeralP256KeyMaterial(): Promise<{
  readonly privateKey: CryptoKey;
  readonly spki: Uint8Array;
}> {
  const keyPair = await crypto.subtle.generateKey(
    { name: "ECDSA", namedCurve: "P-256" },
    true,
    ["sign", "verify"],
  );
  const spkiDer = new Uint8Array(
    await crypto.subtle.exportKey("spki", keyPair.publicKey),
  );
  return {
    privateKey: keyPair.privateKey,
    spki: buildSelfSignedX509WithSpki(spkiDer),
  };
}

function downloadPdfBytes(bytes: Uint8Array, filename: string): void {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const url = URL.createObjectURL(
    new Blob([copy.buffer], { type: "application/pdf" }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

type WorkbenchTab = "viewer" | "editor" | "html-diff" | "enterprise";

const DEFAULT_HTML = `<article style="font-family: sans-serif; color: #0f172a; padding: 12px;">
  <h1 style="color: #1d4ed8; margin-bottom: 8px;">Báo cáo Kỹ thuật Vector HTML-to-PDF</h1>
  <p style="margin-bottom: 12px;">Xuất PDF chuẩn vector với đầy đủ dấu Tiếng Việt (ă, â, đ, ê, ô, ơ, ư) và bảng biểu linh hoạt.</p>
  <table style="width: 100%; border-collapse: collapse;">
    <thead>
      <tr style="background: #e2e8f0;">
        <th style="padding: 8px; text-align: left;">Thành phần</th>
        <th style="padding: 8px; text-align: left;">Động cơ</th>
        <th style="padding: 8px; text-align: left;">Trạng thái</th>
      </tr>
    </thead>
    <tbody>
      <tr><td style="padding: 8px;">Core &amp; Diff</td><td style="padding: 8px;">Rust / Wasm</td><td style="padding: 8px;">Sẵn sàng</td></tr>
      <tr><td style="padding: 8px;">PAdES Sign</td><td style="padding: 8px;">ECDSA P-256</td><td style="padding: 8px;">Xác thực</td></tr>
    </tbody>
  </table>
</article>`;

function PdfCanvasPage({
  pdfBytes,
  pageIndex,
  scale,
  hiddenLayerIds,
}: {
  readonly pdfBytes: Uint8Array;
  readonly pageIndex: number;
  readonly scale: number;
  readonly hiddenLayerIds?: readonly string[] | undefined;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      const rendered = await renderPage(pdfBytes, pageIndex, {
        format: "raw-rgba",
        scale,
        hiddenLayerIds,
      });
      if (cancelled || rendered.format !== "raw-rgba") return;
      const canvas = canvasRef.current;
      if (!canvas) return;
      canvas.width = rendered.widthPx;
      canvas.height = rendered.heightPx;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const imgData = new ImageData(
        new Uint8ClampedArray(rendered.rgba),
        rendered.widthPx,
        rendered.heightPx,
      );
      ctx.putImageData(imgData, 0, 0);
    })();
    return () => {
      cancelled = true;
    };
  }, [pdfBytes, pageIndex, scale, hiddenLayerIds]);

  return <canvas ref={canvasRef} />;
}

export function App() {
  const [tab, setTab] = useState<WorkbenchTab>("viewer");
  const [pdfBytes, setPdfBytes] = useState<Uint8Array | null>(null);
  const [pdfLabel, setPdfLabel] = useState("sample (1).pdf");
  const [inspection, setInspection] = useState<PdfInspection | null>(null);
  const [pageTexts, setPageTexts] = useState<readonly PdfPageText[]>([]);
  const [outline, setOutline] = useState<readonly PdfOutlineNode[]>([]);
  const [annotations, setAnnotations] = useState<
    readonly PdfAnnotationRecord[]
  >([]);
  const [layers, setLayers] = useState<readonly PdfLayerInfo[]>([]);
  const [hiddenLayerIds, setHiddenLayerIds] = useState<readonly string[]>([]);
  const [thumbs, setThumbs] = useState<readonly string[]>([]);
  const [currentPage, setCurrentPage] = useState(0);
  const [zoom, setZoom] = useState(1.1);
  const [searchQuery, setSearchQuery] = useState("Lorem");
  const [matches, setMatches] = useState<readonly PdfSearchMatch[]>([]);
  const [status, setStatus] = useState("Loading _sample/sample (1).pdf…");

  // HTML + Diff state
  const [htmlInput, setHtmlInput] = useState(DEFAULT_HTML);
  const [htmlPdfBytes, setHtmlPdfBytes] = useState<Uint8Array | null>(null);
  const [diffResult, setDiffResult] = useState<PdfDiffResult | null>(null);
  const [diffRevisedBytes, setDiffRevisedBytes] = useState<Uint8Array | null>(
    null,
  );

  // Enterprise state
  const [sigReport, setSigReport] =
    useState<PdfSignatureVerificationReport | null>(null);
  const [archivalReport, setArchivalReport] =
    useState<PdfArchivalReport | null>(null);

  const loadPdfDocument = useCallback(
    async (bytes: Uint8Array, label: string) => {
      setPdfBytes(bytes);
      setPdfLabel(label);
      setCurrentPage(0);
      const [info, texts, outl, annots, ocgs] = await Promise.all([
        inspectPdf(bytes),
        extractText(bytes, { includeSpans: false }),
        extractOutline(bytes),
        getAnnotations(bytes),
        getLayers(bytes),
      ]);
      setInspection(info);
      setPageTexts(texts);
      setOutline(outl);
      setAnnotations(annots);
      setLayers(ocgs);
      setHiddenLayerIds([]);

      const thumbUrls: string[] = [];
      for (let i = 0; i < Math.min(info.pageCount, 6); i += 1) {
        const r = await renderPage(bytes, i, {
          format: "png",
          maxDimension: 120,
        });
        if (r.format === "png") {
          thumbUrls.push(
            URL.createObjectURL(
              new Blob([r.data.slice().buffer], { type: "image/png" }),
            ),
          );
        }
      }
      setThumbs(thumbUrls);

      const sig = await verifyPdfSignatures(bytes);
      setSigReport(sig);
      setStatus(
        `Loaded ${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)} · ${texts.reduce((a, t) => a + t.text.length, 0)} chars`,
      );
    },
    [],
  );

  const loadSamplePdf = useCallback(async () => {
    const resp = await fetch("/__samples/sample.pdf");
    const bytes = new Uint8Array(await resp.arrayBuffer());
    await loadPdfDocument(bytes, "sample (1).pdf");
  }, [loadPdfDocument]);

  useEffect(() => {
    void loadSamplePdf().catch((e: unknown) => {
      setStatus(`Failed to load sample.pdf: ${String(e)}`);
    });
  }, [loadSamplePdf]);

  useEffect(() => {
    if (!pdfBytes || !searchQuery.trim()) {
      setMatches([]);
      return;
    }
    void searchText(pdfBytes, { query: searchQuery.trim(), maxMatches: 25 })
      .then(setMatches)
      .catch(() => setMatches([]));
  }, [pdfBytes, searchQuery]);

  const addSampleNoteAndExport = useCallback(async () => {
    if (!pdfBytes) return;
    const doc = await openPdf(pdfBytes);
    const updated = await doc.applyEditsAndExport({
      annotations: [
        {
          kind: "note",
          id: `note-${Date.now()}`,
          pageUid: `p${currentPage}`,
          pageIndex: currentPage,
          pointPt: { x: 72, y: 700 },
          content: "Verified locally in @zealakit/pdf",
          color: "#facc15",
        },
      ],
    });
    await doc.dispose();
    await loadPdfDocument(updated, `${pdfLabel} (annotated)`);
  }, [pdfBytes, currentPage, pdfLabel, loadPdfDocument]);

  const redactHeaderAndExport = useCallback(async () => {
    if (!pdfBytes) return;
    const doc = await openPdf(pdfBytes);
    const updated = await doc.applyEditsAndExport({
      saveMode: "rewrite",
      redactions: [
        {
          pageIndex: currentPage,
          rectsPt: [{ x: 40, y: 690, width: 520, height: 60 }],
          overlayText: "REDACTED",
        },
      ],
    });
    await doc.dispose();
    await loadPdfDocument(updated, `${pdfLabel} (redacted)`);
  }, [pdfBytes, currentPage, pdfLabel, loadPdfDocument]);

  const runOptimize = useCallback(async () => {
    if (!pdfBytes) return;
    const res = await optimizePdf(pdfBytes, { preset: "web" });
    await loadPdfDocument(res.pdfBytes, `${pdfLabel} (optimized)`);
    setStatus(
      `Optimized PDF: ${formatBytes(res.originalByteLength)} -> ${formatBytes(res.optimizedByteLength)} (${(res.savingsRatio * 100).toFixed(1)}% saved)`,
    );
  }, [pdfBytes, pdfLabel, loadPdfDocument]);

  const runHtmlToPdf = useCallback(async () => {
    const rep = await convertHtmlToPdfWithReport(htmlInput, {
      title: "Vector HTML Report",
    });
    setHtmlPdfBytes(rep.pdfBytes);
    setStatus(
      `HTML-to-PDF: ${rep.pageCount} page(s), ${formatBytes(rep.pdfBytes.byteLength)}, ${rep.warnings.length} warning(s)`,
    );
  }, [htmlInput]);

  const runRevisionDiff = useCallback(async () => {
    const { basePdf, revisedPdf } = await generateDiffPairPdfs(generatePdf);
    const diff = await diffPdfs(basePdf, revisedPdf, {
      detectNumericChanges: true,
    });
    setDiffResult(diff);
    setDiffRevisedBytes(revisedPdf);
    setStatus(
      `Diff complete: ${diff.changes.length} change(s) detected across revisions`,
    );
  }, []);

  const runPadesSign = useCallback(async () => {
    if (!pdfBytes) return;
    const { privateKey, spki } = await generateEphemeralP256KeyMaterial();
    const signer = createWebCryptoSigner(privateKey, [spki], {
      signatureAlgorithm: "ECDSA",
      hashAlgorithm: "SHA-256",
    });
    const signed = await signPdfCryptographic(pdfBytes, {
      signer,
      padesLevel: "B-B",
      reason: "Approved in @zealakit/pdf Workbench",
      location: "Local Browser",
      visibleSignature: {
        pageIndex: currentPage,
        rectPt: { x: 60, y: 60, width: 220, height: 48 },
        label: "Digitally Signed (ECDSA P-256)",
      },
    });
    await loadPdfDocument(signed, `${pdfLabel} (signed)`);
  }, [pdfBytes, currentPage, pdfLabel, loadPdfDocument]);

  const runOcrAndPdfA = useCallback(async () => {
    if (!pdfBytes) return;
    const withOcr = await embedOcrTextLayer(pdfBytes, {
      pages: [
        {
          pageIndex: currentPage,
          words: [
            {
              text: "OCR-INDEXED-WATERMARK",
              rectPt: { x: 72, y: 740, width: 160, height: 14 },
              confidence: 0.99,
            },
          ],
        },
      ],
    });
    const pdfA = await convertToPdfA(withOcr, { profile: "PDF/A-2b" });
    const report = await validatePdfArchival(pdfA.pdfBytes, {
      profile: "PDF/A-2b",
    });
    setArchivalReport(report);
    await loadPdfDocument(pdfA.pdfBytes, `${pdfLabel} (PDF/A-2b)`);
  }, [pdfBytes, currentPage, pdfLabel, loadPdfDocument]);

  const pageMatches = matches.filter((m) => m.pageIndex === currentPage);
  const pageText =
    pageTexts.find((p) => p.pageIndex === currentPage)?.text ?? "";

  return (
    <main className="workbench">
      <header className="masthead">
        <div>
          <p className="eyebrow">@zealakit/pdf · Rust/Wasm + UI-Engine</p>
          <h1>PDF Enterprise Workbench</h1>
          <p className="lede">
            Preloaded with <code>_sample/sample (1).pdf</code> — local
            rendering, search, redaction, HTML-to-PDF, revision diff, and PAdES
            signatures.
          </p>
        </div>
        <div className="tab-bar" role="tablist">
          <button
            type="button"
            data-active={tab === "viewer"}
            onClick={() => setTab("viewer")}
          >
            Viewer &amp; Search
          </button>
          <button
            type="button"
            data-active={tab === "editor"}
            onClick={() => setTab("editor")}
          >
            Annotate &amp; Redact
          </button>
          <button
            type="button"
            data-active={tab === "html-diff"}
            onClick={() => setTab("html-diff")}
          >
            HTML-to-PDF &amp; Diff
          </button>
          <button
            type="button"
            data-active={tab === "enterprise"}
            onClick={() => setTab("enterprise")}
          >
            PAdES Sign &amp; PDF/A
          </button>
        </div>
      </header>

      <div className="panel" style={{ marginBottom: 16 }}>
        <div
          className="toolbar-row"
          style={{ justifyContent: "space-between" }}
        >
          <div className="toolbar-row">
            <label className="file-btn">
              Upload PDF
              <input
                type="file"
                accept="application/pdf"
                onChange={async (e) => {
                  const f = e.target.files?.[0];
                  if (f)
                    await loadPdfDocument(
                      new Uint8Array(await f.arrayBuffer()),
                      f.name,
                    );
                }}
              />
            </label>
            <button type="button" onClick={() => void loadSamplePdf()}>
              Sample PDF
            </button>
            <button
              type="button"
              onClick={() =>
                void generateMultiPageShowcasePdf(generatePdf).then((b) =>
                  loadPdfDocument(b, "multi-page-blueprint.pdf"),
                )
              }
            >
              Generate Multi-Page PDF
            </button>
            {pdfBytes && (
              <button
                type="button"
                onClick={() => downloadPdfBytes(pdfBytes, pdfLabel)}
              >
                Download PDF
              </button>
            )}
          </div>
          <div className="toolbar-row">
            <button
              type="button"
              disabled={currentPage <= 0}
              onClick={() => setCurrentPage((p) => Math.max(0, p - 1))}
            >
              Prev
            </button>
            <span className="pill">
              Page {currentPage + 1} / {inspection?.pageCount ?? 1}
            </span>
            <button
              type="button"
              disabled={currentPage >= (inspection?.pageCount ?? 1) - 1}
              onClick={() => setCurrentPage((p) => p + 1)}
            >
              Next
            </button>
            <button
              type="button"
              onClick={() =>
                setZoom((z) => Math.max(0.5, Number((z - 0.15).toFixed(2))))
              }
            >
              -
            </button>
            <span className="pill">{Math.round(zoom * 100)}%</span>
            <button
              type="button"
              onClick={() =>
                setZoom((z) => Math.min(2.2, Number((z + 0.15).toFixed(2))))
              }
            >
              +
            </button>
          </div>
        </div>
        <div className="status-banner">{status}</div>
      </div>

      {tab === "viewer" && (
        <PdfRoot
          pageCount={inspection?.pageCount ?? 1}
          initialPage={currentPage}
          initialZoom={zoom}
        >
          <section className="viewer-layout">
            <aside className="panel rail">
              <div>
                <h3>Thumbnails ({thumbs.length})</h3>
                <PdfThumbnails className="thumb-list">
                  {thumbs.map((src, idx) => (
                    <button
                      key={src}
                      type="button"
                      className="thumb-btn"
                      data-active={currentPage === idx}
                      onClick={() => setCurrentPage(idx)}
                    >
                      <img src={src} alt={`Page ${idx + 1}`} />
                      <span>Page {idx + 1}</span>
                    </button>
                  ))}
                </PdfThumbnails>
              </div>
              <div>
                <h3>Outline ({outline.length})</h3>
                <PdfOutline>
                  {outline.length === 0 ? (
                    <span className="lede" style={{ fontSize: 12 }}>
                      No bookmarks in document.
                    </span>
                  ) : (
                    outline.map((node) => (
                      <button
                        key={node.title}
                        type="button"
                        onClick={() => setCurrentPage(node.pageIndex ?? 0)}
                      >
                        {node.title}
                      </button>
                    ))
                  )}
                </PdfOutline>
              </div>
              {layers.length > 0 && (
                <div>
                  <h3>CAD / OCG Layers</h3>
                  <PdfLayerList
                    layers={layers}
                    hiddenLayerIds={hiddenLayerIds}
                    onToggleLayer={(id, nextVisible) => {
                      setHiddenLayerIds((prev) =>
                        nextVisible
                          ? prev.filter((x) => x !== id)
                          : [...prev, id],
                      );
                    }}
                  />
                </div>
              )}
            </aside>

            <div className="panel">
              <PdfToolbar className="toolbar-row" style={{ marginBottom: 12 }}>
                <input
                  type="text"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Search text in PDF…"
                  style={{ flex: 1 }}
                />
                <PdfSearch />
                <span className="pill">{matches.length} match(es)</span>
              </PdfToolbar>
              <PdfViewport>
                <PdfPage pageIndex={currentPage} className="page-stage">
                  {pdfBytes && (
                    <PdfCanvasPage
                      pdfBytes={pdfBytes}
                      pageIndex={currentPage}
                      scale={zoom}
                      hiddenLayerIds={hiddenLayerIds}
                    />
                  )}
                  {pageMatches.flatMap((m) =>
                    m.rectsPt.map((r) => (
                      <div
                        key={`${m.matchIndex}-${r.x}-${r.y}`}
                        className="search-highlight"
                        style={{
                          left: `${r.x * zoom}px`,
                          bottom: `${r.y * zoom}px`,
                          width: `${r.width * zoom}px`,
                          height: `${r.height * zoom}px`,
                        }}
                      />
                    )),
                  )}
                </PdfPage>
              </PdfViewport>
            </div>

            <aside className="panel rail">
              <div>
                <h3>Document Metadata</h3>
                <div className="pill-row">
                  {inspection && (
                    <>
                      <span className="pill">PDF {inspection.pdfVersion}</span>
                      <span className="pill">
                        Pages: {inspection.pageCount}
                      </span>
                      <span className="pill">
                        Annotations: {annotations.length}
                      </span>
                    </>
                  )}
                </div>
              </div>
              <div>
                <h3>Extracted Text (Page {currentPage + 1})</h3>
                <div className="text-preview">
                  {pageText || "No selectable text on page."}
                </div>
              </div>
            </aside>
          </section>
        </PdfRoot>
      )}

      {tab === "editor" && (
        <section className="split-layout">
          <div className="panel">
            <h2>Live Page Preview &amp; Annotation Layer</h2>
            <PdfAnnotationLayer existingAnnotations={annotations}>
              <div
                style={{
                  overflow: "auto",
                  display: "flex",
                  justifyContent: "center",
                  padding: 12,
                  background: "#080b10",
                  borderRadius: 12,
                }}
              >
                <div className="page-stage">
                  {pdfBytes && (
                    <PdfCanvasPage
                      pdfBytes={pdfBytes}
                      pageIndex={currentPage}
                      scale={zoom}
                    />
                  )}
                </div>
              </div>
            </PdfAnnotationLayer>
          </div>
          <aside className="panel rail">
            <h3>Round-Trip Mutations</h3>
            <div className="toolbar-row">
              <button
                type="button"
                className="btn-primary"
                onClick={() => void addSampleNoteAndExport()}
              >
                Add Sticky Note &amp; Save
              </button>
              <PdfRedactionTool>Toggle Redact Mode</PdfRedactionTool>
              <button
                type="button"
                onClick={() => void redactHeaderAndExport()}
              >
                Scrub Header (Rewrite)
              </button>
              <button type="button" onClick={() => void runOptimize()}>
                Optimize PDF Size
              </button>
            </div>
            <h3>Active Annotations ({annotations.length})</h3>
            <div className="text-preview">
              {annotations.length === 0
                ? "None yet — click Add Sticky Note."
                : annotations
                    .map(
                      (a) =>
                        `${a.kind} (p${a.pageIndex + 1}): ${"content" in a ? a.content : a.id}`,
                    )
                    .join("\n")}
            </div>
          </aside>
        </section>
      )}

      {tab === "html-diff" && (
        <section className="split-layout">
          <div className="panel rail">
            <h2>HTML-to-PDF (Latin + Vietnamese)</h2>
            <textarea
              rows={10}
              value={htmlInput}
              onChange={(e) => setHtmlInput(e.target.value)}
            />
            <div className="toolbar-row">
              <button
                type="button"
                className="btn-primary"
                onClick={() => void runHtmlToPdf()}
              >
                Convert HTML to PDF
              </button>
              <button type="button" onClick={() => void runRevisionDiff()}>
                Run Revision Diff (v1 vs v2)
              </button>
              {htmlPdfBytes && (
                <button
                  type="button"
                  onClick={() =>
                    downloadPdfBytes(htmlPdfBytes, "html-report.pdf")
                  }
                >
                  Download HTML PDF
                </button>
              )}
            </div>
            {diffResult && (
              <div className="text-preview">
                {`Identical: ${diffResult.identical} | Changes: ${diffResult.changes.length}\n${diffResult.changes.map((c) => `[${c.kind}] ${c.baseText ?? ""} -> ${c.revisedText ?? ""}`).join("\n")}`}
              </div>
            )}
          </div>
          <div className="panel">
            <h2>Rendered Output / Visual Diff Overlay</h2>
            <div
              style={{
                overflow: "auto",
                display: "flex",
                justifyContent: "center",
                padding: 12,
                background: "#080b10",
                borderRadius: 12,
              }}
            >
              <div className="page-stage">
                {diffRevisedBytes ? (
                  <>
                    <PdfCanvasPage
                      pdfBytes={diffRevisedBytes}
                      pageIndex={0}
                      scale={0.95}
                    />
                    {diffResult && (
                      <PdfDiffOverlay
                        changes={diffResult.changes}
                        pageIndex={0}
                        scale={0.95}
                      />
                    )}
                  </>
                ) : htmlPdfBytes ? (
                  <PdfCanvasPage
                    pdfBytes={htmlPdfBytes}
                    pageIndex={0}
                    scale={0.95}
                  />
                ) : (
                  <div style={{ padding: 32, color: "#334155" }}>
                    Click Convert HTML or Run Revision Diff.
                  </div>
                )}
              </div>
            </div>
          </div>
        </section>
      )}

      {tab === "enterprise" && (
        <section className="split-layout">
          <div className="panel rail">
            <h2>PAdES Signatures, OCR &amp; PDF/A-2b</h2>
            <div className="toolbar-row">
              <button
                type="button"
                className="btn-primary"
                onClick={() => void runPadesSign()}
              >
                Sign with Ephemeral ECDSA P-256
              </button>
              <button type="button" onClick={() => void runOcrAndPdfA()}>
                Embed OCR + Convert to PDF/A-2b
              </button>
            </div>
            <div className="pill-row">
              <span
                className={sigReport?.hasSignatures ? "pill pill-good" : "pill"}
              >
                Signatures: {sigReport?.signatures.length ?? 0} (
                {sigReport?.allValid ? "Valid" : "None/Unverified"})
              </span>
              {archivalReport && (
                <span
                  className={
                    archivalReport.compliant
                      ? "pill pill-good"
                      : "pill pill-warn"
                  }
                >
                  {archivalReport.profile}:{" "}
                  {archivalReport.compliant
                    ? "Compliant"
                    : `${archivalReport.violations.length} issue(s)`}
                </span>
              )}
            </div>
            <div className="text-preview">
              {JSON.stringify({ sigReport, archivalReport }, null, 2)}
            </div>
          </div>
          <div className="panel">
            <h2>Signed / Archival Page Render</h2>
            <div
              style={{
                overflow: "auto",
                display: "flex",
                justifyContent: "center",
                padding: 12,
                background: "#080b10",
                borderRadius: 12,
              }}
            >
              <div className="page-stage">
                {pdfBytes && (
                  <PdfCanvasPage
                    pdfBytes={pdfBytes}
                    pageIndex={currentPage}
                    scale={0.95}
                  />
                )}
              </div>
            </div>
          </div>
        </section>
      )}
    </main>
  );
}
