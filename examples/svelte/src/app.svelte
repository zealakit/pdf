<script lang="ts">
  import { onMount } from "svelte";
  import {
    extractText,
    generatePdf,
    inspectPdf,
    openPdf,
    searchText,
    type PdfRectPt,
  } from "@zealakit/pdf";
  import { convertHtmlToPdfWithReport, convertPdfToHtml } from "@zealakit/pdf/html";
  import { convertLatexToPdfWithReport, convertPdfToLatex } from "@zealakit/pdf/latex";
  import { convertPdfToMarkdown } from "@zealakit/pdf/markdown";
  import { renderPage } from "@zealakit/pdf/render";
  import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-svelte";
  import { DEFAULT_LATEX_SAMPLE } from "../../shared/latex-presets.js";
  import { formatBytes, generateMultiPageShowcasePdf } from "../../shared/workbench-helpers.js";

  let pdfBytes = $state<Uint8Array | null>(null);
  let pageCount = $state(1);
  let pageIndex = $state(0);
  let pageWidthPt = $state(595);
  let pageHeightPt = $state(842);
  let zoom = $state(1);
  let toolMode = $state<"pan" | "note" | "redact">("pan");
  let pendingNotes = $state<Array<{ pageIndex: number; pointPt: { x: number; y: number }; text: string }>>([]);
  let pendingRedacts = $state<Array<{ pageIndex: number; rectPt: PdfRectPt }>>([]);
  let redactStart = $state<{ x: number; y: number } | null>(null);
  let extracted = $state("");
  let exportText = $state("Click PDF -> HTML, Markdown, or LaTeX to convert.");
  let exportKind = $state<"html" | "md" | "tex">("html");
  let matchCount = $state(0);
  let status = $state("Loading _sample/sample (1).pdf…");
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let viewportWrapEl = $state<HTMLElement | null>(null);

  function downloadFileBytes(bytes: Uint8Array, filename: string, mime: string) {
    const url = URL.createObjectURL(new Blob([bytes.slice().buffer], { type: mime }));
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  async function renderCurrent() {
    if (!pdfBytes) return;
    const rendered = await renderPage(pdfBytes, pageIndex, { format: "raw-rgba", scale: zoom });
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

  async function loadPdf(bytes: Uint8Array, label: string, fit = true) {
    pdfBytes = bytes;
    pageIndex = 0;
    pendingNotes = [];
    pendingRedacts = [];
    const [info, texts, matches] = await Promise.all([
      inspectPdf(bytes),
      extractText(bytes),
      searchText(bytes, { query: "Lorem" }),
    ]);
    pageCount = info.pageCount;
    pageWidthPt = info.pages[0]?.widthPt ?? 595;
    pageHeightPt = info.pages[0]?.heightPt ?? 842;
    if (fit) {
      const avail = Math.max(320, (viewportWrapEl?.clientWidth ?? 700) - 44);
      zoom = Math.min(2, Math.max(0.5, avail / pageWidthPt));
    }
    extracted = texts[0]?.text ?? "";
    matchCount = matches.length;
    status = `${label}: ${info.pageCount} page(s) · ${formatBytes(bytes.byteLength)}`;
    await renderCurrent();
  }

  onMount(async () => {
    const r = await fetch("/__samples/sample.pdf");
    await loadPdf(new Uint8Array(await r.arrayBuffer()), "sample (1).pdf");
  });

  function onStagePointerDown(e: PointerEvent) {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));
    const ptX = nx * pageWidthPt;
    const ptY = (1 - ny) * pageHeightPt;
    if (toolMode === "note") {
      pendingNotes = [...pendingNotes, { pageIndex, pointPt: { x: ptX, y: ptY }, text: `Svelte note #${pendingNotes.length + 1}` }];
      status = `Placed sticky note at (${Math.round(ptX)}, ${Math.round(ptY)}). Click Apply & Save.`;
    } else if (toolMode === "redact") {
      redactStart = { x: ptX, y: ptY };
    }
  }

  function onStagePointerUp(e: PointerEvent) {
    if (toolMode !== "redact" || !redactStart || !canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));
    const ptX = nx * pageWidthPt;
    const ptY = (1 - ny) * pageHeightPt;
    const x = Math.min(redactStart.x, ptX);
    const y = Math.min(redactStart.y, ptY);
    const width = Math.max(24, Math.abs(ptX - redactStart.x));
    const height = Math.max(16, Math.abs(ptY - redactStart.y));
    pendingRedacts = [...pendingRedacts, { pageIndex, rectPt: { x, y, width, height } }];
    redactStart = null;
    status = `Added redaction box (${Math.round(width)}x${Math.round(height)}pt). Click Apply & Save.`;
  }

  async function applyEdits() {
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
          id: `sv-${Date.now()}-${i}`,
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
</script>

<main class="workbench">
  <header class="masthead">
    <div>
      <p class="eyebrow">@zealakit/pdf · Svelte 5 Runes</p>
      <h1>PDF Enterprise Workbench</h1>
      <p class="lede">Fit-Width viewer, interactive sticky notes & redactions, HTML/Markdown conversion preloaded with _sample/sample (1).pdf.</p>
    </div>
  </header>

  <div class="panel" style="margin-bottom: 16px;">
    <div class="toolbar-row">
      <button type="button" data-active={toolMode === "note"} onclick={() => (toolMode = toolMode === "note" ? "pan" : "note")}>Place Note</button>
      <button type="button" data-active={toolMode === "redact"} onclick={() => (toolMode = toolMode === "redact" ? "pan" : "redact")}>Draw Redact</button>
      <button type="button" class="btn-primary" onclick={() => void applyEdits()}>Apply & Save PDF</button>
      <button type="button" onclick={() => { if (pdfBytes) downloadFileBytes(pdfBytes, "svelte-output.pdf", "application/pdf"); }}>Download PDF</button>
      <button type="button" onclick={() => void generateMultiPageShowcasePdf(generatePdf).then((b) => loadPdf(b, "blueprint.pdf"))}>Multi-Page Blueprint</button>
      <button type="button" onclick={() => void convertHtmlToPdfWithReport("<h1>Báo cáo Svelte</h1><p>Vector HTML-to-PDF</p>").then((r) => loadPdf(r.pdfBytes, "html.pdf"))}>HTML-to-PDF</button>
      <span class="pill">Lorem matches: {matchCount}</span>
    </div>
    <div class="status-banner">{status}</div>
  </div>

  <PdfRoot pageCount={pageCount}>
    <section class="split-layout">
      <div class="panel" bind:this={viewportWrapEl}>
        <div class="toolbar-row" style="margin-bottom: 10px;">
          <PdfToolbar>
            <button type="button" disabled={pageIndex <= 0} onclick={() => { pageIndex -= 1; void renderCurrent(); }}>Prev</button>
            <span class="pill">Page {pageIndex + 1} / {pageCount}</span>
            <button type="button" disabled={pageIndex + 1 >= pageCount} onclick={() => { pageIndex += 1; void renderCurrent(); }}>Next</button>
            <button type="button" onclick={() => { const avail = Math.max(320, (viewportWrapEl?.clientWidth ?? 700) - 44); zoom = Math.min(2, Math.max(0.5, avail / pageWidthPt)); void renderCurrent(); }}>Fit Width</button>
            <button type="button" onclick={() => { zoom = Math.max(0.4, zoom - 0.15); void renderCurrent(); }}>−</button>
            <span class="pill">{Math.round(zoom * 100)}%</span>
            <button type="button" onclick={() => { zoom = Math.min(2.5, zoom + 0.15); void renderCurrent(); }}>+</button>
          </PdfToolbar>
        </div>
        <PdfViewport>
          <div class="page-stage" data-tool={toolMode} onpointerdown={onStagePointerDown} onpointerup={onStagePointerUp}>
            <PdfPage pageIndex={pageIndex}>
              <canvas bind:this={canvasEl}></canvas>
              {#each pendingNotes.filter((n) => n.pageIndex === pageIndex) as note}
                <div class="note-pin-badge" style={`left:${(note.pointPt.x / pageWidthPt) * (canvasEl?.width || 1)}px;top:${((pageHeightPt - note.pointPt.y) / pageHeightPt) * (canvasEl?.height || 1)}px;`} title={note.text}>N</div>
              {/each}
              {#each pendingRedacts.filter((r) => r.pageIndex === pageIndex) as r}
                <div class="pending-redact-box" style={`left:${(r.rectPt.x / pageWidthPt) * (canvasEl?.width || 1)}px;top:${((pageHeightPt - (r.rectPt.y + r.rectPt.height)) / pageHeightPt) * (canvasEl?.height || 1)}px;width:${(r.rectPt.width / pageWidthPt) * (canvasEl?.width || 1)}px;height:${(r.rectPt.height / pageHeightPt) * (canvasEl?.height || 1)}px;`}>REDACT</div>
              {/each}
            </PdfPage>
          </div>
        </PdfViewport>
      </div>
      <aside class="panel">
        <h3>Extracted Text</h3>
        <div class="text-preview">{extracted}</div>
        <h3 style="margin-top: 14px;">PDF ↔ HTML / Markdown / LaTeX</h3>
        <div class="toolbar-row" style="margin-bottom: 8px;">
          <button type="button" onclick={async () => { if (!pdfBytes) return; const r = await convertPdfToHtml(pdfBytes); exportKind = "html"; exportText = r.html; }}>PDF → HTML</button>
          <button type="button" onclick={async () => { if (!pdfBytes) return; const r = await convertPdfToMarkdown(pdfBytes); exportKind = "md"; exportText = r.markdown; }}>PDF → Markdown</button>
          <button type="button" onclick={async () => { if (!pdfBytes) return; const r = await convertPdfToLatex(pdfBytes, { includePreamble: true, tableStyle: "booktabs" }); exportKind = "tex"; exportText = r.latex; }}>PDF → LaTeX</button>
          <button type="button" onclick={async () => { const res = await convertLatexToPdfWithReport(DEFAULT_LATEX_SAMPLE); await loadPdf(res.pdfBytes, "latex-compiled.pdf"); status = `Compiled LaTeX -> PDF (${res.pageCount} pages, ${res.diagnostics.length} diagnostics)`; }}>LaTeX → PDF</button>
          <button type="button" onclick={() => downloadFileBytes(new TextEncoder().encode(exportText), exportKind === "html" ? "svelte-export.html" : exportKind === "tex" ? "svelte-export.tex" : "svelte-export.md", exportKind === "html" ? "text/html" : exportKind === "tex" ? "application/x-latex" : "text/markdown")}>Download</button>
        </div>
        <div class="text-preview">{exportText}</div>
      </aside>
    </section>
  </PdfRoot>
</main>
