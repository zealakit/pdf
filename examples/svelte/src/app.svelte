<script lang="ts">
  import { onMount } from "svelte";
  import { extractText, generatePdf, inspectPdf, openPdf, searchText } from "@zealakit/pdf";
  import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
  import { renderPage } from "@zealakit/pdf/render";
  import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-svelte";
  import { formatBytes, generateMultiPageShowcasePdf } from "../../shared/workbench-helpers.js";

  let pdfBytes = $state<Uint8Array | null>(null);
  let pageCount = $state(1);
  let extracted = $state("");
  let matchCount = $state(0);
  let status = $state("Loading _sample/sample (1).pdf…");
  let canvasEl = $state<HTMLCanvasElement | null>(null);

  async function loadPdf(bytes: Uint8Array, label: string) {
    pdfBytes = bytes;
    const [info, texts, matches] = await Promise.all([
      inspectPdf(bytes),
      extractText(bytes),
      searchText(bytes, { query: "Lorem" }),
    ]);
    pageCount = info.pageCount;
    extracted = texts[0]?.text ?? "";
    matchCount = matches.length;
    status = `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`;

    const rendered = await renderPage(bytes, 0, { format: "raw-rgba", scale: 1 });
    if (canvasEl && rendered.format === "raw-rgba") {
      canvasEl.width = rendered.widthPx;
      canvasEl.height = rendered.heightPx;
      const ctx = canvasEl.getContext("2d");
      if (ctx) {
        ctx.putImageData(
          new ImageData(new Uint8ClampedArray(rendered.rgba), rendered.widthPx, rendered.heightPx),
          0,
          0,
        );
      }
    }
  }

  onMount(async () => {
    const r = await fetch("/__samples/sample.pdf");
    await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
  });

  async function addNote() {
    if (!pdfBytes) return;
    const doc = await openPdf(pdfBytes);
    const edited = await doc.applyEditsAndExport({
      annotations: [
        { kind: "note", id: `sv-${Date.now()}`, pageUid: "p0", pageIndex: 0, pointPt: { x: 72, y: 700 }, content: "Svelte note", color: "#facc15" },
      ],
    });
    await doc.dispose();
    await loadPdf(edited, "annotated.pdf");
  }
</script>

<main class="workbench">
  <header class="masthead">
    <div>
      <p class="eyebrow">@zealakit/pdf · Svelte 5 Runes</p>
      <h1>PDF Enterprise Workbench</h1>
      <p class="lede">Svelte 5 headless primitives preloaded with _sample/sample (1).pdf.</p>
    </div>
  </header>

  <div class="panel" style="margin-bottom: 16px;">
    <div class="toolbar-row">
      <button type="button" class="btn-primary" onclick={() => void addNote()}>Add Sticky Note</button>
      <button type="button" onclick={() => void generateMultiPageShowcasePdf(generatePdf).then((b) => loadPdf(b, "blueprint.pdf"))}>Multi-Page Blueprint</button>
      <button type="button" onclick={() => void convertHtmlToPdfWithReport("<h1>Báo cáo Svelte</h1><p>Vector HTML-to-PDF</p>").then((r) => loadPdf(r.pdfBytes, "html.pdf"))}>HTML-to-PDF</button>
      <span class="pill">Lorem matches: {matchCount}</span>
    </div>
    <div class="status-banner">{status}</div>
  </div>

  <PdfRoot pageCount={pageCount}>
    <section class="split-layout">
      <div class="panel">
        <div class="toolbar-row" style="margin-bottom: 10px;">
          <PdfToolbar>
            <span class="pill">Page 1 / {pageCount}</span>
          </PdfToolbar>
        </div>
        <PdfViewport>
          <div class="page-stage">
            <PdfPage pageIndex={0}>
              <canvas bind:this={canvasEl}></canvas>
            </PdfPage>
          </div>
        </PdfViewport>
      </div>
      <aside class="panel">
        <h3>Extracted Text</h3>
        <div class="text-preview">{extracted}</div>
      </aside>
    </section>
  </PdfRoot>
</main>
