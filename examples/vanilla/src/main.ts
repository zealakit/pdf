import "./styles.css";
import {
  extractText,
  generatePdf,
  inspectPdf,
  openPdf,
  optimizePdf,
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
import { createPdfViewer } from "@zealakit/pdf-vanilla";
import { DEFAULT_LATEX_SAMPLE } from "../../shared/latex-presets.js";
import {
  formatBytes,
  generateMultiPageShowcasePdf,
} from "../../shared/workbench-helpers.js";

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

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, string> = {},
  children: Array<Node | string> = [],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  for (const child of children) {
    node.append(
      typeof child === "string" ? document.createTextNode(child) : child,
    );
  }
  return node;
}

const app = document.getElementById("app");
if (!app) throw new Error("#app missing");

const canvas = el("canvas");
const pageStage = el("div", { class: "page-stage" }, [canvas]);
const viewport = el("div", { "data-slot": "pdf-viewport" }, [pageStage]);
const viewer = createPdfViewer(viewport, { pageCount: 1, initialZoom: 1 });
void viewer;
const statusBanner = el("div", { class: "status-banner" }, [
  "Loading _sample/sample (1).pdf…",
]);
const textPreview = el("div", { class: "text-preview" }, [""]);
const exportPreview = el("div", { class: "text-preview" }, [
  "Click PDF -> HTML or PDF -> Markdown to convert the active document.",
]);
const searchInput = el("input", {
  type: "text",
  value: "Lorem",
  placeholder: "Search PDF text…",
});
const matchPill = el("span", { class: "pill" }, ["0 matches"]);
const pagePill = el("span", { class: "pill" }, ["Page 1 / 1"]);
const zoomPill = el("span", { class: "pill" }, ["100%"]);

let currentBytes: Uint8Array = new Uint8Array(0);
let currentPage = 0;
let totalPages = 1;
let pageWidthPt = 595;
let pageHeightPt = 842;
let zoom = 1;
let toolMode: "pan" | "note" | "redact" = "pan";
let pendingNotes: Array<{
  pageIndex: number;
  pointPt: { x: number; y: number };
  text: string;
}> = [];
let pendingRedacts: Array<{ pageIndex: number; rectPt: PdfRectPt }> = [];
let redactDragStart: { x: number; y: number } | null = null;
let lastExportText = "";
let lastExportKind: "html" | "md" | "tex" = "html";

function renderOverlays() {
  for (const old of pageStage.querySelectorAll(
    ".note-pin-badge, .pending-redact-box",
  )) {
    old.remove();
  }
  const cw = canvas.width || 1;
  const ch = canvas.height || 1;
  for (const n of pendingNotes) {
    if (n.pageIndex !== currentPage) continue;
    const px = (n.pointPt.x / pageWidthPt) * cw;
    const py = ((pageHeightPt - n.pointPt.y) / pageHeightPt) * ch;
    const pin = el(
      "div",
      {
        class: "note-pin-badge",
        style: `left:${px}px;top:${py}px;`,
        title: n.text,
      },
      ["N"],
    );
    pageStage.append(pin);
  }
  for (const r of pendingRedacts) {
    if (r.pageIndex !== currentPage) continue;
    const left = (r.rectPt.x / pageWidthPt) * cw;
    const top =
      ((pageHeightPt - (r.rectPt.y + r.rectPt.height)) / pageHeightPt) * ch;
    const w = (r.rectPt.width / pageWidthPt) * cw;
    const h = (r.rectPt.height / pageHeightPt) * ch;
    const box = el(
      "div",
      {
        class: "pending-redact-box",
        style: `left:${left}px;top:${top}px;width:${w}px;height:${h}px;`,
      },
      ["REDACT"],
    );
    pageStage.append(box);
  }
}

async function renderCurrent() {
  if (currentBytes.byteLength === 0) return;
  const rendered = await renderPage(currentBytes, currentPage, {
    format: "raw-rgba",
    scale: zoom,
  });
  if (rendered.format !== "raw-rgba") return;
  canvas.width = rendered.widthPx;
  canvas.height = rendered.heightPx;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.putImageData(
    new ImageData(
      new Uint8ClampedArray(rendered.rgba),
      rendered.widthPx,
      rendered.heightPx,
    ),
    0,
    0,
  );
  pagePill.textContent = `Page ${currentPage + 1} / ${totalPages}`;
  zoomPill.textContent = `${Math.round(zoom * 100)}%`;
  renderOverlays();
}

async function loadPdf(bytes: Uint8Array, label: string, fit = true) {
  currentBytes = bytes;
  currentPage = 0;
  pendingNotes = [];
  pendingRedacts = [];
  const [info, texts, matches] = await Promise.all([
    inspectPdf(bytes),
    extractText(bytes),
    searchText(bytes, { query: searchInput.value.trim() || "Lorem" }),
  ]);
  totalPages = info.pageCount;
  pageWidthPt = info.pages[0]?.widthPt ?? 595;
  pageHeightPt = info.pages[0]?.heightPt ?? 842;
  if (fit) {
    const avail = Math.max(320, viewport.clientWidth - 44);
    zoom = Math.min(2, Math.max(0.5, avail / pageWidthPt));
  }
  textPreview.textContent = texts[0]?.text ?? "";
  matchPill.textContent = `${matches.length} match(es)`;
  statusBanner.textContent = `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`;
  await renderCurrent();
}

const fileInput = el("input", { type: "file", accept: "application/pdf" });
fileInput.addEventListener("change", async () => {
  const f = fileInput.files?.[0];
  if (f) await loadPdf(new Uint8Array(await f.arrayBuffer()), f.name);
});

const btnSample = el("button", { type: "button" }, ["Sample PDF"]);
btnSample.addEventListener("click", async () => {
  const r = await fetch("/__samples/sample.pdf");
  await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
});

const btnGen = el("button", { type: "button" }, ["Generate Multi-Page"]);
btnGen.addEventListener("click", async () => {
  await loadPdf(
    await generateMultiPageShowcasePdf(generatePdf),
    "generated-blueprint.pdf",
  );
});

const btnHtml = el("button", { type: "button" }, ["HTML-to-PDF (VN)"]);
btnHtml.addEventListener("click", async () => {
  const rep = await convertHtmlToPdfWithReport(
    "<h1>Báo cáo Tiếng Việt</h1><p>Xuất PDF từ HTML cục bộ.</p>",
  );
  await loadPdf(rep.pdfBytes, "html-to-pdf.pdf");
});

pageStage.addEventListener("pointerdown", (e) => {
  const rect = canvas.getBoundingClientRect();
  const nx = Math.max(
    0,
    Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)),
  );
  const ny = Math.max(
    0,
    Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)),
  );
  const ptX = nx * pageWidthPt;
  const ptY = (1 - ny) * pageHeightPt;
  if (toolMode === "note") {
    pendingNotes.push({
      pageIndex: currentPage,
      pointPt: { x: ptX, y: ptY },
      text: `Note #${pendingNotes.length + 1}`,
    });
    statusBanner.textContent = `Placed sticky note at (${Math.round(ptX)}, ${Math.round(ptY)}). Click Apply & Save PDF.`;
    renderOverlays();
  } else if (toolMode === "redact") {
    redactDragStart = { x: ptX, y: ptY };
  }
});

pageStage.addEventListener("pointerup", (e) => {
  if (toolMode !== "redact" || !redactDragStart) return;
  const rect = canvas.getBoundingClientRect();
  const nx = Math.max(
    0,
    Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)),
  );
  const ny = Math.max(
    0,
    Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)),
  );
  const ptX = nx * pageWidthPt;
  const ptY = (1 - ny) * pageHeightPt;
  const x = Math.min(redactDragStart.x, ptX);
  const y = Math.min(redactDragStart.y, ptY);
  const width = Math.max(24, Math.abs(ptX - redactDragStart.x));
  const height = Math.max(16, Math.abs(ptY - redactDragStart.y));
  pendingRedacts.push({
    pageIndex: currentPage,
    rectPt: { x, y, width, height },
  });
  redactDragStart = null;
  statusBanner.textContent = `Added redaction box (${Math.round(width)}x${Math.round(height)}pt). Click Apply & Save PDF.`;
  renderOverlays();
});

const btnPrev = el("button", { type: "button" }, ["Prev"]);
btnPrev.addEventListener("click", () => {
  if (currentPage > 0) {
    currentPage -= 1;
    void renderCurrent();
  }
});
const btnNext = el("button", { type: "button" }, ["Next"]);
btnNext.addEventListener("click", () => {
  if (currentPage + 1 < totalPages) {
    currentPage += 1;
    void renderCurrent();
  }
});
const btnFit = el("button", { type: "button" }, ["Fit Width"]);
btnFit.addEventListener("click", () => {
  const avail = Math.max(320, viewport.clientWidth - 44);
  zoom = Math.min(2, Math.max(0.5, avail / pageWidthPt));
  void renderCurrent();
});
const btnZoomOut = el("button", { type: "button" }, ["−"]);
btnZoomOut.addEventListener("click", () => {
  zoom = Math.max(0.4, zoom - 0.15);
  void renderCurrent();
});
const btnZoomIn = el("button", { type: "button" }, ["+"]);
btnZoomIn.addEventListener("click", () => {
  zoom = Math.min(2.5, zoom + 0.15);
  void renderCurrent();
});

const btnModeNote = el("button", { type: "button" }, ["Place Note"]);
const btnModeRedact = el("button", { type: "button" }, ["Draw Redact"]);
const syncToolMode = (next: "pan" | "note" | "redact") => {
  toolMode = toolMode === next ? "pan" : next;
  pageStage.setAttribute("data-tool", toolMode);
  btnModeNote.setAttribute("data-active", String(toolMode === "note"));
  btnModeRedact.setAttribute("data-active", String(toolMode === "redact"));
};
btnModeNote.addEventListener("click", () => syncToolMode("note"));
btnModeRedact.addEventListener("click", () => syncToolMode("redact"));

const btnApplyEdits = el("button", { type: "button", class: "btn-primary" }, [
  "Apply & Save PDF",
]);
btnApplyEdits.addEventListener("click", async () => {
  if (currentBytes.byteLength === 0) return;
  let working = currentBytes;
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
        id: `vn-${Date.now()}-${i}`,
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
  } else {
    const opt = await optimizePdf(working, { preset: "web" });
    working = opt.pdfBytes;
  }
  await loadPdf(working, "saved.pdf", false);
});

const btnToHtml = el("button", { type: "button" }, ["PDF → HTML"]);
btnToHtml.addEventListener("click", async () => {
  if (currentBytes.byteLength === 0) return;
  const res = await convertPdfToHtml(currentBytes);
  lastExportKind = "html";
  lastExportText = res.html;
  exportPreview.textContent = res.html;
  statusBanner.textContent = `Exported HTML (${res.html.length} chars)`;
});

const btnToMd = el("button", { type: "button" }, ["PDF → Markdown"]);
btnToMd.addEventListener("click", async () => {
  if (currentBytes.byteLength === 0) return;
  const res = await convertPdfToMarkdown(currentBytes);
  lastExportKind = "md";
  lastExportText = res.markdown;
  exportPreview.textContent = res.markdown;
  statusBanner.textContent = `Exported Markdown (${res.markdown.length} chars)`;
});

const btnToLatex = el("button", { type: "button" }, ["PDF → LaTeX"]);
btnToLatex.addEventListener("click", async () => {
  if (currentBytes.byteLength === 0) return;
  const res = await convertPdfToLatex(currentBytes, {
    includePreamble: true,
    tableStyle: "booktabs",
  });
  lastExportKind = "tex";
  lastExportText = res.latex;
  exportPreview.textContent = res.latex;
  statusBanner.textContent = `Exported LaTeX (${res.latex.length} chars, best-effort reflow)`;
});

const btnLatexToPdf = el("button", { type: "button" }, ["LaTeX → PDF"]);
btnLatexToPdf.addEventListener("click", async () => {
  const res = await convertLatexToPdfWithReport(DEFAULT_LATEX_SAMPLE);
  await loadPdf(res.pdfBytes, "latex-compiled.pdf");
  statusBanner.textContent = `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics)`;
});

const btnDlExport = el("button", { type: "button" }, ["Download Export"]);
btnDlExport.addEventListener("click", () => {
  if (!lastExportText) return;
  const bytes = new TextEncoder().encode(lastExportText);
  downloadFileBytes(
    bytes,
    lastExportKind === "html"
      ? "export.html"
      : lastExportKind === "tex"
        ? "export.tex"
        : "export.md",
    lastExportKind === "html"
      ? "text/html"
      : lastExportKind === "tex"
        ? "application/x-latex"
        : "text/markdown",
  );
});

const btnDl = el("button", { type: "button" }, ["Download PDF"]);
btnDl.addEventListener("click", () =>
  downloadFileBytes(currentBytes, "vanilla-output.pdf", "application/pdf"),
);

searchInput.addEventListener("input", async () => {
  if (currentBytes.byteLength === 0) return;
  const q = searchInput.value.trim();
  const res = q ? await searchText(currentBytes, { query: q }) : [];
  matchPill.textContent = `${res.length} match(es)`;
});

const shell = el("main", { class: "workbench" }, [
  el("header", { class: "masthead" }, [
    el("div", {}, [
      el("p", { class: "eyebrow" }, ["@zealakit/pdf · Vanilla TS Controller"]),
      el("h1", {}, ["PDF Enterprise Workbench"]),
      el("p", { class: "lede" }, [
        "Fit-Width viewer, interactive sticky notes & redactions, HTML/Markdown conversion, and optimization preloaded with _sample/sample (1).pdf.",
      ]),
    ]),
  ]),
  el("div", { class: "panel", style: "margin-bottom: 16px;" }, [
    el("div", { class: "toolbar-row" }, [
      el("label", { class: "file-btn" }, ["Upload PDF", fileInput]),
      btnSample,
      btnGen,
      btnHtml,
      btnPrev,
      pagePill,
      btnNext,
      btnFit,
      btnZoomOut,
      zoomPill,
      btnZoomIn,
      btnModeNote,
      btnModeRedact,
      btnApplyEdits,
      btnDl,
      searchInput,
      matchPill,
    ]),
    statusBanner,
  ]),
  el("section", { class: "split-layout" }, [
    el("div", { class: "panel" }, [viewport]),
    el("aside", { class: "panel" }, [
      el("h3", {}, ["Extracted Text"]),
      textPreview,
      el("h3", { style: "margin-top: 14px;" }, [
        "PDF ↔ HTML / Markdown / LaTeX",
      ]),
      el("div", { class: "toolbar-row", style: "margin-bottom: 8px;" }, [
        btnToHtml,
        btnToMd,
        btnToLatex,
        btnLatexToPdf,
        btnDlExport,
      ]),
      exportPreview,
    ]),
  ]),
]);

app.append(shell);
void fetch("/__samples/sample.pdf")
  .then((r) => r.arrayBuffer())
  .then((ab) => loadPdf(new Uint8Array(ab), "sample (1).pdf"));
