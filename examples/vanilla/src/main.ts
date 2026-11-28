import "./styles.css";
import {
  extractText,
  generatePdf,
  inspectPdf,
  openPdf,
  optimizePdf,
  searchText,
} from "@zealakit/pdf";
import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
import { renderPage } from "@zealakit/pdf/render";
import { createPdfViewer } from "@zealakit/pdf-vanilla";
import {
  formatBytes,
  generateMultiPageShowcasePdf,
} from "../../shared/workbench-helpers.js";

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
const searchInput = el("input", {
  type: "text",
  value: "Lorem",
  placeholder: "Search PDF text…",
});
const matchPill = el("span", { class: "pill" }, ["0 matches"]);

let currentBytes: Uint8Array = new Uint8Array(0);
let currentPage = 0;

async function renderCurrent() {
  if (currentBytes.byteLength === 0) return;
  const rendered = await renderPage(currentBytes, currentPage, {
    format: "raw-rgba",
    scale: 1.05,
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
}

async function loadPdf(bytes: Uint8Array, label: string) {
  currentBytes = bytes;
  currentPage = 0;
  const [info, texts, matches] = await Promise.all([
    inspectPdf(bytes),
    extractText(bytes),
    searchText(bytes, { query: searchInput.value.trim() || "Lorem" }),
  ]);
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

const btnNote = el("button", { type: "button", class: "btn-primary" }, [
  "Add Note + Optimize",
]);
btnNote.addEventListener("click", async () => {
  const doc = await openPdf(currentBytes);
  const edited = await doc.applyEditsAndExport({
    annotations: [
      {
        kind: "note",
        id: `n-${Date.now()}`,
        pageUid: "p0",
        pageIndex: 0,
        pointPt: { x: 72, y: 700 },
        content: "Vanilla note",
        color: "#facc15",
      },
    ],
  });
  await doc.dispose();
  const opt = await optimizePdf(edited, { preset: "web" });
  await loadPdf(opt.pdfBytes, "annotated-optimized.pdf");
});

const btnDl = el("button", { type: "button" }, ["Download"]);
btnDl.addEventListener("click", () =>
  downloadPdfBytes(currentBytes, "vanilla-output.pdf"),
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
        "Local Rust/Wasm rendering, search, HTML-to-PDF, and optimization preloaded with _sample/sample (1).pdf.",
      ]),
    ]),
  ]),
  el("div", { class: "panel", style: "margin-bottom: 16px;" }, [
    el("div", { class: "toolbar-row" }, [
      el("label", { class: "file-btn" }, ["Upload PDF", fileInput]),
      btnSample,
      btnGen,
      btnHtml,
      btnNote,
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
    ]),
  ]),
]);

app.append(shell);
void fetch("/__samples/sample.pdf")
  .then((r) => r.arrayBuffer())
  .then((ab) => loadPdf(new Uint8Array(ab), "sample (1).pdf"));
