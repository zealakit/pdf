import "./styles.css";
import { createApp, defineComponent, h, onMounted, ref } from "vue";
import {
  extractText,
  generatePdf,
  inspectPdf,
  openPdf,
  searchText,
} from "@zealakit/pdf";
import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
import { renderPage } from "@zealakit/pdf/render";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-vue";
import { PdfOutline } from "@zealakit/pdf-vue/outline";
import {
  formatBytes,
  generateMultiPageShowcasePdf,
} from "../../shared/workbench-helpers.js";

const App = defineComponent({
  setup() {
    const pdfBytes = ref<Uint8Array | null>(null);
    const pageCount = ref(1);
    const extracted = ref("");
    const status = ref("Loading _sample/sample (1).pdf…");
    const matchCount = ref(0);
    const canvasRef = ref<HTMLCanvasElement | null>(null);

    async function loadPdf(bytes: Uint8Array, label: string) {
      pdfBytes.value = bytes;
      const [info, texts, matches] = await Promise.all([
        inspectPdf(bytes),
        extractText(bytes),
        searchText(bytes, { query: "Lorem" }),
      ]);
      pageCount.value = info.pageCount;
      extracted.value = texts[0]?.text ?? "";
      matchCount.value = matches.length;
      status.value = `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`;

      const rendered = await renderPage(bytes, 0, {
        format: "raw-rgba",
        scale: 1,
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

    onMounted(async () => {
      const r = await fetch("/__samples/sample.pdf");
      await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
    });

    async function addNote() {
      if (!pdfBytes.value) return;
      const doc = await openPdf(pdfBytes.value);
      const edited = await doc.applyEditsAndExport({
        annotations: [
          {
            kind: "note",
            id: `vn-${Date.now()}`,
            pageUid: "p0",
            pageIndex: 0,
            pointPt: { x: 72, y: 700 },
            content: "Vue note",
            color: "#facc15",
          },
        ],
      });
      await doc.dispose();
      await loadPdf(edited, "annotated.pdf");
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
                class: "btn-primary",
                onClick: () => void addNote(),
              },
              "Add Sticky Note",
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
                h("div", { class: "panel" }, [
                  h(
                    PdfToolbar,
                    { class: "toolbar-row", style: { marginBottom: "10px" } },
                    {
                      default: () => [h(PdfOutline)],
                    },
                  ),
                  h(PdfViewport, null, {
                    default: () =>
                      h(
                        PdfPage,
                        { pageIndex: 0, class: "page-stage" },
                        {
                          default: () => h("canvas", { ref: canvasRef }),
                        },
                      ),
                  }),
                ]),
                h("aside", { class: "panel" }, [
                  h("h3", {}, "Extracted Text"),
                  h("div", { class: "text-preview" }, extracted.value),
                ]),
              ]),
          },
        ),
      ]);
  },
});

createApp(App).mount("#app");
