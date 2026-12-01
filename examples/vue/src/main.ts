import "./styles.css";
import { createApp, defineComponent, h, onMounted, ref } from "vue";
import {
  extractText,
  generatePdf,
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
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-vue";
import { PdfOutline } from "@zealakit/pdf-vue/outline";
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

const App = defineComponent({
  setup() {
    const pdfBytes = ref<Uint8Array | null>(null);
    const pageCount = ref(1);
    const pageIndex = ref(0);
    const pageWidthPt = ref(595);
    const pageHeightPt = ref(842);
    const zoom = ref(1);
    const toolMode = ref<"pan" | "note" | "redact">("pan");
    const pendingNotes = ref<
      Array<{
        pageIndex: number;
        pointPt: { x: number; y: number };
        text: string;
      }>
    >([]);
    const pendingRedacts = ref<Array<{ pageIndex: number; rectPt: PdfRectPt }>>(
      [],
    );
    const redactStart = ref<{ x: number; y: number } | null>(null);
    const extracted = ref("");
    const exportText = ref(
      "Click PDF -> HTML, Markdown, or LaTeX to convert the active document.",
    );
    const exportKind = ref<"html" | "md" | "tex">("html");
    const status = ref("Loading _sample/sample (1).pdf…");
    const matchCount = ref(0);
    const canvasRef = ref<HTMLCanvasElement | null>(null);
    const viewportWrapRef = ref<HTMLElement | null>(null);

    async function renderCurrent() {
      if (!pdfBytes.value) return;
      const rendered = await renderPage(pdfBytes.value, pageIndex.value, {
        format: "raw-rgba",
        scale: zoom.value,
      });
      const c = canvasRef.value;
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
    }

    async function loadPdf(bytes: Uint8Array, label: string, fit = true) {
      pdfBytes.value = bytes;
      pageIndex.value = 0;
      pendingNotes.value = [];
      pendingRedacts.value = [];
      const [info, texts, matches] = await Promise.all([
        inspectPdf(bytes),
        extractText(bytes),
        searchText(bytes, { query: "Lorem" }),
      ]);
      pageCount.value = info.pageCount;
      pageWidthPt.value = info.pages[0]?.widthPt ?? 595;
      pageHeightPt.value = info.pages[0]?.heightPt ?? 842;
      if (fit) {
        const avail = Math.max(
          320,
          (viewportWrapRef.value?.clientWidth ?? 700) - 44,
        );
        zoom.value = Math.min(2, Math.max(0.5, avail / pageWidthPt.value));
      }
      extracted.value = texts[0]?.text ?? "";
      matchCount.value = matches.length;
      status.value = `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`;
      await renderCurrent();
    }

    onMounted(async () => {
      const r = await fetch("/__samples/sample.pdf");
      await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
    });

    function onStagePointerDown(e: PointerEvent) {
      const c = canvasRef.value;
      if (!c) return;
      const rect = c.getBoundingClientRect();
      const nx = Math.max(
        0,
        Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)),
      );
      const ny = Math.max(
        0,
        Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)),
      );
      const ptX = nx * pageWidthPt.value;
      const ptY = (1 - ny) * pageHeightPt.value;
      if (toolMode.value === "note") {
        pendingNotes.value = [
          ...pendingNotes.value,
          {
            pageIndex: pageIndex.value,
            pointPt: { x: ptX, y: ptY },
            text: `Vue note #${pendingNotes.value.length + 1}`,
          },
        ];
        status.value = `Placed sticky note at (${Math.round(ptX)}, ${Math.round(ptY)}). Click Apply & Save.`;
      } else if (toolMode.value === "redact") {
        redactStart.value = { x: ptX, y: ptY };
      }
    }

    function onStagePointerUp(e: PointerEvent) {
      if (toolMode.value !== "redact" || !redactStart.value) return;
      const c = canvasRef.value;
      if (!c) return;
      const rect = c.getBoundingClientRect();
      const nx = Math.max(
        0,
        Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)),
      );
      const ny = Math.max(
        0,
        Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)),
      );
      const ptX = nx * pageWidthPt.value;
      const ptY = (1 - ny) * pageHeightPt.value;
      const x = Math.min(redactStart.value.x, ptX);
      const y = Math.min(redactStart.value.y, ptY);
      const width = Math.max(24, Math.abs(ptX - redactStart.value.x));
      const height = Math.max(16, Math.abs(ptY - redactStart.value.y));
      pendingRedacts.value = [
        ...pendingRedacts.value,
        { pageIndex: pageIndex.value, rectPt: { x, y, width, height } },
      ];
      redactStart.value = null;
      status.value = `Added redaction box (${Math.round(width)}x${Math.round(height)}pt). Click Apply & Save.`;
    }

    async function applyEdits() {
      if (!pdfBytes.value) return;
      let working = pdfBytes.value;
      if (pendingNotes.value.length > 0 || pendingRedacts.value.length > 0) {
        const doc = await openPdf(working);
        const byPage = new Map<number, PdfRectPt[]>();
        for (const r of pendingRedacts.value) {
          const list = byPage.get(r.pageIndex) ?? [];
          list.push(r.rectPt);
          byPage.set(r.pageIndex, list);
        }
        working = await doc.applyEditsAndExport({
          saveMode: pendingRedacts.value.length > 0 ? "rewrite" : undefined,
          annotations: pendingNotes.value.map((n, i) => ({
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
      }
      await loadPdf(working, "saved.pdf", false);
    }

    async function runToHtml() {
      if (!pdfBytes.value) return;
      const res = await convertPdfToHtml(pdfBytes.value);
      exportKind.value = "html";
      exportText.value = res.html;
      status.value = `Exported HTML (${res.html.length} chars)`;
    }

    async function runToMarkdown() {
      if (!pdfBytes.value) return;
      const res = await convertPdfToMarkdown(pdfBytes.value);
      exportKind.value = "md";
      exportText.value = res.markdown;
      status.value = `Exported Markdown (${res.markdown.length} chars)`;
    }

    async function runToLatex() {
      if (!pdfBytes.value) return;
      const res = await convertPdfToLatex(pdfBytes.value, {
        includePreamble: true,
        tableStyle: "booktabs",
      });
      exportKind.value = "tex";
      exportText.value = res.latex;
      status.value = `Exported LaTeX (${res.latex.length} chars)`;
    }

    async function runLatexToPdf() {
      const res = await convertLatexToPdfWithReport(DEFAULT_LATEX_SAMPLE);
      await loadPdf(res.pdfBytes, "latex-compiled.pdf");
      status.value = `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics)`;
    }

    return () =>
      h("main", { class: "workbench" }, [
        h("header", { class: "masthead" }, [
          h("div", {}, [
            h("p", { class: "eyebrow" }, [
              "@zealakit/pdf · Vue 3 Pure Render Functions",
            ]),
            h("h1", {}, ["PDF Enterprise Workbench"]),
            h("p", { class: "lede" }, [
              "Pure .ts defineComponent + h() adapters preloaded with _sample/sample (1).pdf.",
            ]),
          ]),
        ]),
        h("div", { class: "panel", style: { marginBottom: "16px" } }, [
          h("div", { class: "toolbar-row" }, [
            h(
              "button",
              {
                type: "button",
                "data-active": String(toolMode.value === "note"),
                onClick: () => {
                  toolMode.value = toolMode.value === "note" ? "pan" : "note";
                },
              },
              "Place Note",
            ),
            h(
              "button",
              {
                type: "button",
                "data-active": String(toolMode.value === "redact"),
                onClick: () => {
                  toolMode.value =
                    toolMode.value === "redact" ? "pan" : "redact";
                },
              },
              "Draw Redact",
            ),
            h(
              "button",
              {
                type: "button",
                class: "btn-primary",
                onClick: () => void applyEdits(),
              },
              "Apply & Save PDF",
            ),
            h(
              "button",
              {
                type: "button",
                onClick: () => {
                  if (pdfBytes.value)
                    downloadFileBytes(
                      pdfBytes.value,
                      "vue-output.pdf",
                      "application/pdf",
                    );
                },
              },
              "Download PDF",
            ),
            h(
              "button",
              {
                type: "button",
                onClick: () =>
                  void generateMultiPageShowcasePdf(generatePdf).then((b) =>
                    loadPdf(b, "blueprint.pdf"),
                  ),
              },
              "Multi-Page Blueprint",
            ),
            h(
              "button",
              {
                type: "button",
                onClick: () =>
                  void convertHtmlToPdfWithReport(
                    "<h1>Báo cáo Vue</h1><p>Vector HTML-to-PDF</p>",
                  ).then((r) => loadPdf(r.pdfBytes, "html.pdf")),
              },
              "HTML-to-PDF",
            ),
            h("span", { class: "pill" }, `Lorem matches: ${matchCount.value}`),
          ]),
          h("div", { class: "status-banner" }, status.value),
        ]),
        h(
          PdfRoot,
          { pageCount: pageCount.value },
          {
            default: () =>
              h("section", { class: "split-layout" }, [
                h("div", { class: "panel", ref: viewportWrapRef }, [
                  h(
                    PdfToolbar,
                    { class: "toolbar-row", style: { marginBottom: "10px" } },
                    {
                      default: () => [
                        h(
                          "button",
                          {
                            type: "button",
                            disabled: pageIndex.value <= 0,
                            onClick: () => {
                              pageIndex.value -= 1;
                              void renderCurrent();
                            },
                          },
                          "Prev",
                        ),
                        h(
                          "span",
                          { class: "pill" },
                          `Page ${pageIndex.value + 1} / ${pageCount.value}`,
                        ),
                        h(
                          "button",
                          {
                            type: "button",
                            disabled: pageIndex.value + 1 >= pageCount.value,
                            onClick: () => {
                              pageIndex.value += 1;
                              void renderCurrent();
                            },
                          },
                          "Next",
                        ),
                        h(
                          "button",
                          {
                            type: "button",
                            onClick: () => {
                              const avail = Math.max(
                                320,
                                (viewportWrapRef.value?.clientWidth ?? 700) -
                                  44,
                              );
                              zoom.value = Math.min(
                                2,
                                Math.max(0.5, avail / pageWidthPt.value),
                              );
                              void renderCurrent();
                            },
                          },
                          "Fit Width",
                        ),
                        h(
                          "button",
                          {
                            type: "button",
                            onClick: () => {
                              zoom.value = Math.max(0.4, zoom.value - 0.15);
                              void renderCurrent();
                            },
                          },
                          "−",
                        ),
                        h(
                          "span",
                          { class: "pill" },
                          `${Math.round(zoom.value * 100)}%`,
                        ),
                        h(
                          "button",
                          {
                            type: "button",
                            onClick: () => {
                              zoom.value = Math.min(2.5, zoom.value + 0.15);
                              void renderCurrent();
                            },
                          },
                          "+",
                        ),
                        h(PdfOutline),
                      ],
                    },
                  ),
                  h(PdfViewport, null, {
                    default: () =>
                      h(
                        PdfPage,
                        {
                          pageIndex: pageIndex.value,
                          class: "page-stage",
                          "data-tool": toolMode.value,
                          onPointerdown: onStagePointerDown,
                          onPointerup: onStagePointerUp,
                        },
                        {
                          default: () => [
                            h("canvas", { ref: canvasRef }),
                            ...pendingNotes.value
                              .filter((n) => n.pageIndex === pageIndex.value)
                              .map((n) => {
                                const cw = canvasRef.value?.width || 1;
                                const ch = canvasRef.value?.height || 1;
                                return h(
                                  "div",
                                  {
                                    class: "note-pin-badge",
                                    style: {
                                      left: `${(n.pointPt.x / pageWidthPt.value) * cw}px`,
                                      top: `${((pageHeightPt.value - n.pointPt.y) / pageHeightPt.value) * ch}px`,
                                    },
                                    title: n.text,
                                  },
                                  "N",
                                );
                              }),
                            ...pendingRedacts.value
                              .filter((r) => r.pageIndex === pageIndex.value)
                              .map((r) => {
                                const cw = canvasRef.value?.width || 1;
                                const ch = canvasRef.value?.height || 1;
                                return h(
                                  "div",
                                  {
                                    class: "pending-redact-box",
                                    style: {
                                      left: `${(r.rectPt.x / pageWidthPt.value) * cw}px`,
                                      top: `${((pageHeightPt.value - (r.rectPt.y + r.rectPt.height)) / pageHeightPt.value) * ch}px`,
                                      width: `${(r.rectPt.width / pageWidthPt.value) * cw}px`,
                                      height: `${(r.rectPt.height / pageHeightPt.value) * ch}px`,
                                    },
                                  },
                                  "REDACT",
                                );
                              }),
                          ],
                        },
                      ),
                  }),
                ]),
                h("aside", { class: "panel" }, [
                  h("h3", {}, "Extracted Text"),
                  h("div", { class: "text-preview" }, extracted.value),
                  h(
                    "h3",
                    { style: { marginTop: "14px" } },
                    "PDF ↔ HTML / Markdown / LaTeX",
                  ),
                  h(
                    "div",
                    { class: "toolbar-row", style: { marginBottom: "8px" } },
                    [
                      h(
                        "button",
                        { type: "button", onClick: () => void runToHtml() },
                        "PDF → HTML",
                      ),
                      h(
                        "button",
                        {
                          type: "button",
                          onClick: () => void runToMarkdown(),
                        },
                        "PDF → Markdown",
                      ),
                      h(
                        "button",
                        {
                          type: "button",
                          onClick: () => void runToLatex(),
                        },
                        "PDF → LaTeX",
                      ),
                      h(
                        "button",
                        {
                          type: "button",
                          onClick: () => void runLatexToPdf(),
                        },
                        "LaTeX → PDF",
                      ),
                      h(
                        "button",
                        {
                          type: "button",
                          onClick: () =>
                            downloadFileBytes(
                              new TextEncoder().encode(exportText.value),
                              exportKind.value === "html"
                                ? "vue-export.html"
                                : exportKind.value === "tex"
                                  ? "vue-export.tex"
                                  : "vue-export.md",
                              exportKind.value === "html"
                                ? "text/html"
                                : exportKind.value === "tex"
                                  ? "application/x-latex"
                                  : "text/markdown",
                            ),
                        },
                        "Download",
                      ),
                    ],
                  ),
                  h("div", { class: "text-preview" }, exportText.value),
                ]),
              ]),
          },
        ),
      ]);
  },
});

createApp(App).mount("#app");
