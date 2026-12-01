/* oxlint-disable next/no-img-element, react/set-state-in-effect */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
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
  type PdfRectPt,
  type PdfSearchMatch,
  type PdfTextSpan,
} from "@zealakit/pdf";
import { diffPdfs, type PdfDiffResult } from "@zealakit/pdf/diff";
import {
  convertHtmlToPdfWithReport,
  convertPdfToHtml,
  type HtmlToPdfWarning,
} from "@zealakit/pdf/html";
import {
  convertLatexToPdfWithReport,
  convertPdfToLatex,
} from "@zealakit/pdf/latex";
import { convertPdfToMarkdown } from "@zealakit/pdf/markdown";
import { renderPage } from "@zealakit/pdf/render";
import {
  createWebCryptoSigner,
  signPdfCryptographic,
  verifyPdfSignatures,
  type PdfSignatureVerificationReport,
} from "@zealakit/pdf/sign";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import { PdfAnnotationLayer } from "@zealakit/pdf-react/annotate";
import { PdfDiffOverlay } from "@zealakit/pdf-react/diff";
import { PdfLayerList } from "@zealakit/pdf-react/layers";
import { PdfOutline } from "@zealakit/pdf-react/outline";
import { PdfSearchBar } from "@zealakit/pdf-react/search";
import { PdfThumbnails } from "@zealakit/pdf-react/thumbnails";
import {
  HTML_PAPER_FORMATS,
  HTML_PRESETS,
  type HtmlPaperFormat,
  type HtmlPresetId,
} from "../../shared/html-presets.js";
import { DEFAULT_LATEX_SAMPLE } from "../../shared/latex-presets.js";
import {
  buildSelfSignedX509WithSpki,
  formatBytes,
  generateDiffPairPdfs,
  generateMultiPageShowcasePdf,
} from "../../shared/workbench-helpers.js";

type WorkbenchTab = "viewer" | "editor" | "html-diff" | "enterprise";
type EditorTool = "select" | "note" | "highlight" | "redact";

type DragDraft = {
  readonly startX: number;
  readonly startY: number;
  readonly curX: number;
  readonly curY: number;
};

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

type HtmlReportMeta = {
  readonly pageCount: number;
  readonly warnings: readonly HtmlToPdfWarning[];
  readonly pageWidthPt: number;
  readonly pageHeightPt: number;
  readonly paper: HtmlPaperFormat;
  readonly orientation: "portrait" | "landscape";
};

function PdfTextLayer({
  spans,
  scale,
}: {
  readonly spans: readonly PdfTextSpan[];
  readonly scale: number;
}) {
  const orderedSpans = useMemo(() => {
    return [...spans].sort((a, b) => {
      const dy = b.rectPt.y - a.rectPt.y;
      if (Math.abs(dy) > 2) return dy;
      return a.rectPt.x - b.rectPt.x;
    });
  }, [spans]);

  if (orderedSpans.length === 0) return null;
  return (
    <div className="pdf-text-layer" aria-label="Selectable PDF text">
      {orderedSpans.map((span) => (
        <span
          key={`${span.charOffsetStart}-${span.charOffsetEnd}-${span.rectPt.x}-${span.rectPt.y}`}
          style={{
            left: `${span.rectPt.x * scale}px`,
            bottom: `${(span.rectPt.y - span.fontSizePt * 0.18) * scale}px`,
            height: `${Math.max(8, span.fontSizePt * 1.15 * scale)}px`,
            fontSize: `${Math.max(6, span.fontSizePt * scale)}px`,
          }}
        >
          {span.text}
        </span>
      ))}
    </div>
  );
}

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
    const dpr =
      typeof window !== "undefined"
        ? Math.min(2, window.devicePixelRatio || 1)
        : 1;
    void (async () => {
      const rendered = await renderPage(pdfBytes, pageIndex, {
        format: "raw-rgba",
        scale: scale * dpr,
        hiddenLayerIds,
      });
      if (cancelled || rendered.format !== "raw-rgba") return;
      const canvas = canvasRef.current;
      if (!canvas) return;
      canvas.width = rendered.widthPx;
      canvas.height = rendered.heightPx;
      canvas.style.width = `${Math.round(rendered.widthPx / dpr)}px`;
      canvas.style.height = `${Math.round(rendered.heightPx / dpr)}px`;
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
  const [fitWidth, setFitWidth] = useState(true);
  const [manualZoom, setManualZoom] = useState(1);
  const [viewerWidthPx, setViewerWidthPx] = useState(640);
  const [searchQuery, setSearchQuery] = useState("");
  const [matches, setMatches] = useState<readonly PdfSearchMatch[]>([]);
  const [status, setStatus] = useState("Loading _sample/sample (1).pdf…");

  // Interactive Annotate & Redact state
  const [editorTool, setEditorTool] = useState<EditorTool>("note");
  const [noteDraftText, setNoteDraftText] = useState(
    "Review this section locally",
  );
  const [pendingRedactions, setPendingRedactions] = useState<
    readonly PdfRectPt[]
  >([]);
  const [dragDraft, setDragDraft] = useState<DragDraft | null>(null);
  const [selectedNoteId, setSelectedNoteId] = useState<string | null>(null);
  const editorStageRef = useRef<HTMLDivElement | null>(null);

  // HTML + Diff state
  const [htmlPreset, setHtmlPreset] = useState<HtmlPresetId>("basic");
  const [htmlPaper, setHtmlPaper] = useState<HtmlPaperFormat>("A4");
  const [htmlOrientation, setHtmlOrientation] = useState<
    "portrait" | "landscape"
  >("portrait");
  const [htmlShowHeaderFooter, setHtmlShowHeaderFooter] = useState(true);
  const [htmlInput, setHtmlInput] = useState(HTML_PRESETS.basic.html);
  const [htmlPdfBytes, setHtmlPdfBytes] = useState<Uint8Array | null>(null);
  const [htmlReportMeta, setHtmlReportMeta] = useState<HtmlReportMeta | null>(
    null,
  );
  const [htmlPageIndex, setHtmlPageIndex] = useState(0);
  const [htmlRenderAllPages, setHtmlRenderAllPages] = useState(false);
  const [exportedText, setExportedText] = useState<{
    readonly kind: "html" | "md" | "tex";
    readonly content: string;
  } | null>(null);
  const [latexInput, setLatexInput] = useState(DEFAULT_LATEX_SAMPLE);
  const [diffResult, setDiffResult] = useState<PdfDiffResult | null>(null);
  const [diffRevisedBytes, setDiffRevisedBytes] = useState<Uint8Array | null>(
    null,
  );

  // Enterprise state
  const [sigReport, setSigReport] =
    useState<PdfSignatureVerificationReport | null>(null);
  const [archivalReport, setArchivalReport] =
    useState<PdfArchivalReport | null>(null);

  const viewportBoxRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    const el = viewportBoxRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect.width;
      if (w && w > 120) setViewerWidthPx(w);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [tab]);

  const pageSizePt = useMemo(
    () =>
      inspection?.pages[currentPage] ?? {
        widthPt: 612,
        heightPt: 792,
      },
    [inspection, currentPage],
  );
  const activeZoom = fitWidth
    ? Math.max(
        0.45,
        Math.min(
          1.5,
          Number(((viewerWidthPx - 44) / pageSizePt.widthPt).toFixed(2)),
        ),
      )
    : manualZoom;

  const loadPdfDocument = useCallback(
    async (bytes: Uint8Array, label: string) => {
      setPdfBytes(bytes);
      setPdfLabel(label);
      setCurrentPage(0);
      setPendingRedactions([]);
      setSelectedNoteId(null);
      const [info, texts, outl, annots, ocgs] = await Promise.all([
        inspectPdf(bytes),
        extractText(bytes, { includeSpans: true }),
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
      setThumbs((prev) => {
        prev.forEach((u) => URL.revokeObjectURL(u));
        return thumbUrls;
      });

      const sig = await verifyPdfSignatures(bytes);
      setSigReport(sig);
      setStatus(
        `Loaded ${label}: ${info.pageCount} page(s) · ${Math.round(info.pages[0]?.widthPt ?? 612)}x${Math.round(info.pages[0]?.heightPt ?? 792)} pt · ${formatBytes(bytes.byteLength)} · ${texts.reduce((a, t) => a + t.text.length, 0)} chars`,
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

  const toPdfRect = useCallback(
    (x1Px: number, y1Px: number, x2Px: number, y2Px: number): PdfRectPt => {
      const leftPx = Math.min(x1Px, x2Px);
      const topPx = Math.min(y1Px, y2Px);
      const wPx = Math.max(12, Math.abs(x2Px - x1Px));
      const hPx = Math.max(12, Math.abs(y2Px - y1Px));
      const xPt = leftPx / activeZoom;
      const wPt = wPx / activeZoom;
      const hPt = hPx / activeZoom;
      const yPt = Math.max(0, pageSizePt.heightPt - (topPx + hPx) / activeZoom);
      return { x: xPt, y: yPt, width: wPt, height: hPt };
    },
    [activeZoom, pageSizePt.heightPt],
  );

  const handleStagePointerDown = useCallback(
    async (e: ReactPointerEvent<HTMLDivElement>) => {
      if (!pdfBytes || !editorStageRef.current) return;
      const rect = editorStageRef.current.getBoundingClientRect();
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;

      if (editorTool === "note") {
        const xPt = Math.max(
          12,
          Math.min(pageSizePt.widthPt - 28, px / activeZoom),
        );
        const yPt = Math.max(
          12,
          Math.min(
            pageSizePt.heightPt - 28,
            pageSizePt.heightPt - py / activeZoom,
          ),
        );
        const doc = await openPdf(pdfBytes);
        const id = `note-${Date.now()}`;
        const updated = await doc.applyEditsAndExport({
          annotations: [
            {
              kind: "note",
              id,
              pageUid: `p${currentPage}`,
              pageIndex: currentPage,
              pointPt: { x: xPt, y: yPt },
              content: noteDraftText.trim() || "Sticky note",
              color: "#facc15",
            },
          ],
        });
        await doc.dispose();
        await loadPdfDocument(updated, `${pdfLabel} (noted)`);
        setSelectedNoteId(id);
        setStatus(
          `Added sticky note at (${Math.round(xPt)}, ${Math.round(yPt)}) pt`,
        );
        return;
      }

      if (editorTool === "highlight" || editorTool === "redact") {
        setDragDraft({ startX: px, startY: py, curX: px, curY: py });
      }
    },
    [
      pdfBytes,
      editorTool,
      activeZoom,
      pageSizePt,
      currentPage,
      noteDraftText,
      pdfLabel,
      loadPdfDocument,
    ],
  );

  const handleStagePointerMove = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>) => {
      if (!dragDraft || !editorStageRef.current) return;
      const rect = editorStageRef.current.getBoundingClientRect();
      setDragDraft((prev) =>
        prev
          ? { ...prev, curX: e.clientX - rect.left, curY: e.clientY - rect.top }
          : null,
      );
    },
    [dragDraft],
  );

  const handleStagePointerUp = useCallback(async () => {
    if (!dragDraft || !pdfBytes) {
      setDragDraft(null);
      return;
    }
    const rectPt = toPdfRect(
      dragDraft.startX,
      dragDraft.startY,
      dragDraft.curX,
      dragDraft.curY,
    );
    const toolUsed = editorTool;
    setDragDraft(null);

    if (toolUsed === "redact") {
      setPendingRedactions((prev) => [...prev, rectPt]);
      setStatus(
        `Staged redaction box (${Math.round(rectPt.width)}x${Math.round(rectPt.height)} pt). Click "Apply Redactions" to scrub text.`,
      );
    } else if (toolUsed === "highlight") {
      const doc = await openPdf(pdfBytes);
      const updated = await doc.applyEditsAndExport({
        annotations: [
          {
            kind: "highlight",
            id: `hl-${Date.now()}`,
            pageUid: `p${currentPage}`,
            pageIndex: currentPage,
            rectsPt: [rectPt],
            color: "#facc15",
            opacity: 0.4,
          },
        ],
      });
      await doc.dispose();
      await loadPdfDocument(updated, `${pdfLabel} (highlighted)`);
      setStatus("Saved highlight annotation to PDF.");
    }
  }, [
    dragDraft,
    pdfBytes,
    toPdfRect,
    editorTool,
    currentPage,
    pdfLabel,
    loadPdfDocument,
  ]);

  const applyPendingRedactions = useCallback(async () => {
    if (!pdfBytes || pendingRedactions.length === 0) return;
    const doc = await openPdf(pdfBytes);
    const updated = await doc.applyEditsAndExport({
      saveMode: "rewrite",
      redactions: [
        {
          pageIndex: currentPage,
          rectsPt: pendingRedactions,
          overlayText: "REDACTED",
        },
      ],
    });
    await doc.dispose();
    await loadPdfDocument(updated, `${pdfLabel} (redacted)`);
    setStatus(
      `Permanently scrubbed ${pendingRedactions.length} region(s) via saveMode: "rewrite".`,
    );
  }, [pdfBytes, pendingRedactions, currentPage, pdfLabel, loadPdfDocument]);

  const deleteAnnotationById = useCallback(
    async (id: string) => {
      if (!pdfBytes) return;
      const doc = await openPdf(pdfBytes);
      const updated = await doc.applyEditsAndExport({
        deleteAnnotationIds: [id],
      });
      await doc.dispose();
      await loadPdfDocument(updated, pdfLabel);
      setStatus(`Deleted annotation ${id}.`);
    },
    [pdfBytes, pdfLabel, loadPdfDocument],
  );

  const runOptimize = useCallback(async () => {
    if (!pdfBytes) return;
    const res = await optimizePdf(pdfBytes, { preset: "web" });
    await loadPdfDocument(res.pdfBytes, `${pdfLabel} (optimized)`);
    setStatus(
      `Optimized PDF: ${formatBytes(res.originalByteLength)} -> ${formatBytes(res.optimizedByteLength)} (${(res.savingsRatio * 100).toFixed(1)}% saved)`,
    );
  }, [pdfBytes, pdfLabel, loadPdfDocument]);

  const runHtmlToPdf = useCallback(async () => {
    const paperSpec = HTML_PAPER_FORMATS[htmlPaper];
    const rep = await convertHtmlToPdfWithReport(htmlInput, {
      title: `Vector HTML Report (${htmlPaper})`,
      pageSize: paperSpec.pageSize,
      orientation: htmlOrientation,
      marginsPt:
        htmlPaper === "A5"
          ? { top: 36, right: 28, bottom: 36, left: 28 }
          : { top: 44, right: 40, bottom: 44, left: 40 },
      headerText: htmlShowHeaderFooter
        ? `Zealakit PDF · ${htmlPaper} ${htmlOrientation}`
        : undefined,
      footerText: htmlShowHeaderFooter
        ? "Auto Pagination Test · Page {{page}} / {{totalPages}}"
        : undefined,
    });
    const insp = await inspectPdf(rep.pdfBytes);
    const firstPage = insp.pages[0];
    setDiffResult(null);
    setDiffRevisedBytes(null);
    setHtmlPdfBytes(rep.pdfBytes);
    setHtmlPageIndex(0);
    setHtmlReportMeta({
      pageCount: rep.pageCount,
      warnings: rep.warnings,
      pageWidthPt: Math.round(firstPage?.widthPt ?? 0),
      pageHeightPt: Math.round(firstPage?.heightPt ?? 0),
      paper: htmlPaper,
      orientation: htmlOrientation,
    });
    setStatus(
      `HTML-to-PDF (${htmlPaper} ${htmlOrientation}): ${rep.pageCount} page(s), ${Math.round(firstPage?.widthPt ?? 0)}×${Math.round(firstPage?.heightPt ?? 0)} pt, ${formatBytes(rep.pdfBytes.byteLength)}, ${rep.warnings.length} warning(s)`,
    );
  }, [htmlInput, htmlPaper, htmlOrientation, htmlShowHeaderFooter]);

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
  const currentPageText = pageTexts.find((p) => p.pageIndex === currentPage);
  const pageText = currentPageText?.text ?? "";
  const pageSpans = currentPageText?.spans ?? [];
  const pageAnnotations = annotations.filter(
    (a) => a.pageIndex === currentPage,
  );

  return (
    <main className="workbench">
      <header className="masthead">
        <div>
          <p className="eyebrow">@zealakit/pdf · Rust/Wasm + UI-Engine</p>
          <h1>PDF Enterprise Workbench</h1>
          <p className="lede">
            Preloaded with <code>_sample/sample (1).pdf</code> — local
            rendering, search, interactive annotation &amp; redaction,
            HTML-to-PDF, revision diff, and PAdES signatures.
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

      <div className="panel" style={{ marginBottom: 14 }}>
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
              data-active={fitWidth}
              onClick={() => setFitWidth(true)}
            >
              Fit Width
            </button>
            <button
              type="button"
              data-active={!fitWidth && manualZoom === 1}
              onClick={() => {
                setFitWidth(false);
                setManualZoom(1);
              }}
            >
              100%
            </button>
            <button
              type="button"
              onClick={() => {
                setFitWidth(false);
                setManualZoom(
                  Math.max(0.45, Number((activeZoom - 0.15).toFixed(2))),
                );
              }}
            >
              -
            </button>
            <span className="pill">{Math.round(activeZoom * 100)}%</span>
            <button
              type="button"
              onClick={() => {
                setFitWidth(false);
                setManualZoom(
                  Math.min(2.2, Number((activeZoom + 0.15).toFixed(2))),
                );
              }}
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
          initialZoom={activeZoom}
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

            <div className="panel" ref={viewportBoxRef}>
              <PdfToolbar className="toolbar-row" style={{ marginBottom: 12 }}>
                <input
                  type="text"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Search text in PDF…"
                  style={{ flex: 1 }}
                />
                <PdfSearchBar />
                <span className="pill">{matches.length} match(es)</span>
              </PdfToolbar>
              <PdfViewport>
                <PdfPage pageIndex={currentPage} className="page-stage">
                  {pdfBytes && (
                    <>
                      <PdfCanvasPage
                        pdfBytes={pdfBytes}
                        pageIndex={currentPage}
                        scale={activeZoom}
                        hiddenLayerIds={hiddenLayerIds}
                      />
                      <PdfTextLayer spans={pageSpans} scale={activeZoom} />
                    </>
                  )}
                  {pageMatches.flatMap((m) =>
                    m.rectsPt.map((r) => (
                      <div
                        key={`${m.matchIndex}-${r.x}-${r.y}`}
                        className="search-highlight"
                        style={{
                          left: `${r.x * activeZoom}px`,
                          bottom: `${r.y * activeZoom}px`,
                          width: `${r.width * activeZoom}px`,
                          height: `${r.height * activeZoom}px`,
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
          <div className="panel" ref={viewportBoxRef}>
            <div
              className="toolbar-row"
              style={{ justifyContent: "space-between", marginBottom: 10 }}
            >
              <div className="toolbar-row">
                <button
                  type="button"
                  data-active={editorTool === "select"}
                  onClick={() => setEditorTool("select")}
                >
                  Select
                </button>
                <button
                  type="button"
                  data-active={editorTool === "note"}
                  onClick={() => setEditorTool("note")}
                >
                  + Sticky Note (Click Page)
                </button>
                <button
                  type="button"
                  data-active={editorTool === "highlight"}
                  onClick={() => setEditorTool("highlight")}
                >
                  Highlight (Drag)
                </button>
                <button
                  type="button"
                  data-slot="pdf-redaction-tool"
                  data-active={editorTool === "redact"}
                  aria-pressed={editorTool === "redact"}
                  onClick={() =>
                    setEditorTool((t) => (t === "redact" ? "select" : "redact"))
                  }
                >
                  Redact (Drag Area)
                </button>
              </div>
            </div>

            <div className="help-box" style={{ marginBottom: 12 }}>
              {editorTool === "note" &&
                "Click anywhere on the page below to drop a sticky note at that exact spot."}
              {editorTool === "highlight" &&
                "Click and drag across text on the page to add a yellow highlight annotation."}
              {editorTool === "redact" &&
                "Drag boxes over sensitive text, then click 'Apply Redactions (Rewrite)' on the right to permanently scrub underlying text."}
              {editorTool === "select" &&
                "Click any yellow note pin on the page to inspect or delete it."}
            </div>

            <PdfAnnotationLayer existingAnnotations={annotations}>
              <div className="pdf-scroll-box">
                <div
                  ref={editorStageRef}
                  className="page-stage"
                  data-tool={editorTool}
                  onPointerDown={(e) => void handleStagePointerDown(e)}
                  onPointerMove={handleStagePointerMove}
                  onPointerUp={() => void handleStagePointerUp()}
                >
                  {pdfBytes && (
                    <>
                      <PdfCanvasPage
                        pdfBytes={pdfBytes}
                        pageIndex={currentPage}
                        scale={activeZoom}
                      />
                      {editorTool === "select" && (
                        <PdfTextLayer spans={pageSpans} scale={activeZoom} />
                      )}
                    </>
                  )}

                  {pageAnnotations.map((a, idx) =>
                    a.kind === "note" ? (
                      <button
                        key={a.id}
                        type="button"
                        className="note-pin-badge"
                        title={a.content}
                        style={{
                          left: `${a.pointPt.x * activeZoom}px`,
                          bottom: `${a.pointPt.y * activeZoom}px`,
                        }}
                        onPointerDown={(ev) => ev.stopPropagation()}
                        onClick={() => setSelectedNoteId(a.id)}
                      >
                        {idx + 1}
                      </button>
                    ) : null,
                  )}

                  {pendingRedactions.map((r) => (
                    <div
                      key={`${r.x}-${r.y}-${r.width}-${r.height}`}
                      className="pending-redact-box"
                      style={{
                        left: `${r.x * activeZoom}px`,
                        bottom: `${r.y * activeZoom}px`,
                        width: `${r.width * activeZoom}px`,
                        height: `${r.height * activeZoom}px`,
                      }}
                    >
                      REDACTED
                    </div>
                  ))}

                  {dragDraft && (
                    <div
                      className={
                        editorTool === "redact"
                          ? "pending-redact-box"
                          : "pending-highlight-box"
                      }
                      style={{
                        left: `${Math.min(dragDraft.startX, dragDraft.curX)}px`,
                        top: `${Math.min(dragDraft.startY, dragDraft.curY)}px`,
                        width: `${Math.abs(dragDraft.curX - dragDraft.startX)}px`,
                        height: `${Math.abs(dragDraft.curY - dragDraft.startY)}px`,
                      }}
                    />
                  )}
                </div>
              </div>
            </PdfAnnotationLayer>
          </div>

          <aside className="panel rail">
            <div>
              <h3>1. Sticky Note Text</h3>
              <input
                type="text"
                value={noteDraftText}
                onChange={(e) => setNoteDraftText(e.target.value)}
                placeholder="Note content when clicking page…"
                style={{ width: "100%" }}
              />
            </div>

            <div>
              <h3>
                2. Permanent Redactions ({pendingRedactions.length} staged)
              </h3>
              <p className="lede" style={{ fontSize: 12, marginBottom: 8 }}>
                Unlike annotations, redaction rewrites the PDF content stream to
                permanently delete intersecting text &amp; graphics.
              </p>
              <div className="toolbar-row">
                <button
                  type="button"
                  className="btn-danger"
                  disabled={pendingRedactions.length === 0}
                  onClick={() => void applyPendingRedactions()}
                >
                  Apply Redactions (Rewrite)
                </button>
                <button
                  type="button"
                  disabled={pendingRedactions.length === 0}
                  onClick={() => setPendingRedactions([])}
                >
                  Clear Staged
                </button>
                <button type="button" onClick={() => void runOptimize()}>
                  Optimize PDF Size
                </button>
              </div>
            </div>

            <div>
              <h3>3. Saved Annotations ({annotations.length})</h3>
              {annotations.length === 0 ? (
                <div className="text-preview">
                  Click on the page in Sticky Note or Highlight mode to add
                  annotations.
                </div>
              ) : (
                <div className="rail" style={{ gap: 8 }}>
                  {annotations.map((a) => (
                    <div
                      key={a.id}
                      className="item-card"
                      style={
                        selectedNoteId === a.id
                          ? { borderColor: "var(--accent)" }
                          : undefined
                      }
                    >
                      <span>
                        <strong>{a.kind.toUpperCase()}</strong> (p
                        {a.pageIndex + 1}):{" "}
                        {"content" in a
                          ? a.content
                          : "rectsPt" in a
                            ? `${a.rectsPt.length} rect(s)`
                            : a.id}
                      </span>
                      <button
                        type="button"
                        onClick={() => void deleteAnnotationById(a.id)}
                      >
                        Delete
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div>
              <h3>4. Live Extracted Text (Verifies Redaction)</h3>
              <div className="text-preview">
                {pageText || "No selectable text on page."}
              </div>
            </div>
          </aside>
        </section>
      )}

      {tab === "html-diff" && (
        <section className="split-layout">
          <div className="panel rail">
            <h2>HTML-to-PDF (A4 / A5 · Auto Page Break)</h2>

            <div className="toolbar-row">
              {(Object.keys(HTML_PRESETS) as readonly HtmlPresetId[]).map(
                (id) => (
                  <button
                    key={id}
                    type="button"
                    data-active={htmlPreset === id}
                    onClick={() => {
                      setHtmlPreset(id);
                      setHtmlInput(HTML_PRESETS[id].html);
                    }}
                  >
                    {HTML_PRESETS[id].label}
                  </button>
                ),
              )}
            </div>

            <div className="toolbar-row">
              {(
                Object.keys(HTML_PAPER_FORMATS) as readonly HtmlPaperFormat[]
              ).map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  data-active={htmlPaper === fmt}
                  onClick={() => setHtmlPaper(fmt)}
                >
                  {HTML_PAPER_FORMATS[fmt].label}
                </button>
              ))}
              <button
                type="button"
                data-active={htmlOrientation === "portrait"}
                onClick={() => setHtmlOrientation("portrait")}
              >
                Portrait
              </button>
              <button
                type="button"
                data-active={htmlOrientation === "landscape"}
                onClick={() => setHtmlOrientation("landscape")}
              >
                Landscape
              </button>
              <button
                type="button"
                data-active={htmlShowHeaderFooter}
                onClick={() => setHtmlShowHeaderFooter((v) => !v)}
              >
                {htmlShowHeaderFooter
                  ? "Header/Footer: On"
                  : "Header/Footer: Off"}
              </button>
            </div>

            <textarea
              rows={12}
              value={htmlInput}
              onChange={(e) => setHtmlInput(e.target.value)}
            />

            {htmlReportMeta && (
              <div className="pill-row">
                <span className="pill pill-good">
                  {htmlReportMeta.paper} {htmlReportMeta.orientation}:{" "}
                  {htmlReportMeta.pageWidthPt}×{htmlReportMeta.pageHeightPt} pt
                </span>
                <span className="pill">Pages: {htmlReportMeta.pageCount}</span>
                <span className="pill">
                  Warnings: {htmlReportMeta.warnings.length}
                </span>
              </div>
            )}

            {htmlReportMeta && htmlReportMeta.warnings.length > 0 && (
              <pre className="text-preview">
                {htmlReportMeta.warnings
                  .map(
                    (w) =>
                      `[${w.code}] ${w.message}${w.target ? ` (${w.target})` : ""}`,
                  )
                  .join("\n")}
              </pre>
            )}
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
              {pdfBytes && (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      void convertPdfToHtml(pdfBytes, {
                        mode: "semantic",
                        standalone: true,
                      }).then((res) => {
                        setExportedText({ kind: "html", content: res.html });
                        setStatus(
                          `Exported PDF to HTML (${res.pageCount} pages, ${res.assets.length} assets).`,
                        );
                      });
                    }}
                  >
                    Export PDF -&gt; HTML
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      void convertPdfToMarkdown(pdfBytes, {
                        includeFrontmatter: true,
                      }).then((res) => {
                        setExportedText({ kind: "md", content: res.markdown });
                        setStatus(
                          `Exported PDF to Markdown (${res.pageCount} pages).`,
                        );
                      });
                    }}
                  >
                    Export PDF -&gt; Markdown
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      void convertPdfToLatex(pdfBytes, {
                        includePreamble: true,
                        tableStyle: "booktabs",
                      }).then((res) => {
                        setExportedText({ kind: "tex", content: res.latex });
                        setStatus(
                          `Exported PDF to LaTeX (${res.pageCount} pages, best-effort reflow).`,
                        );
                      });
                    }}
                  >
                    Export PDF -&gt; LaTeX
                  </button>
                </>
              )}
            </div>
            <div className="rail" style={{ gap: 6, marginTop: 10 }}>
              <label htmlFor="latex-editor" style={{ fontWeight: 600 }}>
                LaTeX -&gt; PDF Sandbox Compiler (@zealakit/pdf/latex)
              </label>
              <textarea
                id="latex-editor"
                rows={8}
                value={latexInput}
                onChange={(e) => setLatexInput(e.target.value)}
              />
              <div className="toolbar-row">
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => {
                    void convertLatexToPdfWithReport(latexInput)
                      .then(async (res) => {
                        await loadPdfDocument(
                          res.pdfBytes,
                          "latex-compiled.pdf",
                        );
                        setStatus(
                          `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics, ${res.warnings.length} warnings).`,
                        );
                      })
                      .catch((err: unknown) => {
                        setStatus(
                          err instanceof Error ? err.message : String(err),
                        );
                      });
                  }}
                >
                  Compile LaTeX -&gt; PDF (Load in Viewer)
                </button>
              </div>
            </div>
            <div className="rail" style={{ gap: 6, marginTop: 10 }}>
              <label htmlFor="latex-editor" style={{ fontWeight: 600 }}>
                LaTeX -&gt; PDF Sandbox Compiler (@zealakit/pdf/latex)
              </label>
              <textarea
                id="latex-editor"
                rows={8}
                value={latexInput}
                onChange={(e) => setLatexInput(e.target.value)}
              />
              <div className="toolbar-row">
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => {
                    void convertLatexToPdfWithReport(latexInput)
                      .then(async (res) => {
                        await loadPdfDocument(
                          res.pdfBytes,
                          "latex-compiled.pdf",
                        );
                        setStatus(
                          `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics, ${res.warnings.length} warnings).`,
                        );
                      })
                      .catch((err: unknown) => {
                        setStatus(
                          err instanceof Error ? err.message : String(err),
                        );
                      });
                  }}
                >
                  Compile LaTeX -&gt; PDF (Load in Viewer)
                </button>
              </div>
            </div>
            {exportedText && (
              <div className="rail" style={{ gap: 6 }}>
                <div className="toolbar-row">
                  <button
                    type="button"
                    onClick={() => {
                      const mime =
                        exportedText.kind === "html"
                          ? "text/html;charset=utf-8"
                          : exportedText.kind === "tex"
                            ? "application/x-latex;charset=utf-8"
                            : "text/markdown;charset=utf-8";
                      const blob = new Blob([exportedText.content], {
                        type: mime,
                      });
                      const url = URL.createObjectURL(blob);
                      const a = document.createElement("a");
                      a.href = url;
                      a.download =
                        exportedText.kind === "html"
                          ? "exported.html"
                          : exportedText.kind === "tex"
                            ? "exported.tex"
                            : "exported.md";
                      a.click();
                      setTimeout(() => URL.revokeObjectURL(url), 1000);
                    }}
                  >
                    Download .{exportedText.kind}
                  </button>
                </div>
                <pre className="text-preview">{exportedText.content}</pre>
              </div>
            )}
            {diffResult && (
              <div className="text-preview">
                {`Identical: ${diffResult.identical} | Changes: ${diffResult.changes.length}\n${diffResult.changes.map((c) => `[${c.kind}] ${c.baseText ?? ""} -> ${c.revisedText ?? ""}`).join("\n")}`}
              </div>
            )}
          </div>
          <div className="panel">
            <div
              className="toolbar-row"
              style={{ justifyContent: "space-between", marginBottom: 10 }}
            >
              <h2 style={{ margin: 0 }}>
                Rendered Output / Visual Diff Overlay
              </h2>
              {!diffRevisedBytes && htmlPdfBytes && htmlReportMeta && (
                <div className="toolbar-row">
                  <button
                    type="button"
                    disabled={htmlRenderAllPages || htmlPageIndex <= 0}
                    onClick={() => setHtmlPageIndex((p) => Math.max(0, p - 1))}
                  >
                    Prev
                  </button>
                  <span className="pill">
                    Page {htmlPageIndex + 1} / {htmlReportMeta.pageCount}
                  </span>
                  <button
                    type="button"
                    disabled={
                      htmlRenderAllPages ||
                      htmlPageIndex >= htmlReportMeta.pageCount - 1
                    }
                    onClick={() =>
                      setHtmlPageIndex((p) =>
                        Math.min(htmlReportMeta.pageCount - 1, p + 1),
                      )
                    }
                  >
                    Next
                  </button>
                  <button
                    type="button"
                    data-active={htmlRenderAllPages}
                    onClick={() => setHtmlRenderAllPages((v) => !v)}
                  >
                    {htmlRenderAllPages ? "Single Page" : "Show All Pages"}
                  </button>
                </div>
              )}
            </div>
            <div className="pdf-scroll-box">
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
                  htmlRenderAllPages && htmlReportMeta ? (
                    <div className="rail" style={{ gap: 16 }}>
                      {Array.from(
                        { length: htmlReportMeta.pageCount },
                        (_, idx) => (
                          <div key={idx}>
                            <div
                              style={{
                                fontSize: 12,
                                color: "#475569",
                                marginBottom: 4,
                              }}
                            >
                              Page {idx + 1} of {htmlReportMeta.pageCount} (
                              {htmlReportMeta.paper}{" "}
                              {htmlReportMeta.orientation})
                            </div>
                            <PdfCanvasPage
                              pdfBytes={htmlPdfBytes}
                              pageIndex={idx}
                              scale={0.9}
                            />
                          </div>
                        ),
                      )}
                    </div>
                  ) : (
                    <PdfCanvasPage
                      pdfBytes={htmlPdfBytes}
                      pageIndex={htmlPageIndex}
                      scale={0.95}
                    />
                  )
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
            <div className="pdf-scroll-box">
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
