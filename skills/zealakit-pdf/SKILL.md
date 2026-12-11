---
name: zealakit-pdf
description: Parse, extract text/tables, edit/redact/incrementally save, convert HTML/Markdown/LaTeX to vector PDF, diff, sign/verify PAdES, validate PDF/A-2b, render, and build view-only PDF UIs locally via @zealakit/pdf and headless adapters.
---

# `@zealakit/pdf` Usage Guide

`@zealakit/pdf` is a zero-dependency, dual-Wasm (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) PDF engine for Browsers, Node.js (`>=20`), Bun, Edge runtimes, and AI agents.

## Package & Subpath Map

### Core Library (`@zealakit/pdf` — `"dependencies": {}`)

| Subpath | Purpose | Key Exports |
| --- | --- | --- |
| `@zealakit/pdf` | Core parse, extract, manipulate, generate, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `extractOutline`, `searchText`, `splitPdf`, `mergePdfs`, `getFormFields`, `fillForm`, `getAnnotations`, `getPageImages`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `embedOcrTextLayer`, `getLayers`, `validatePdfArchival`, `convertToPdfA`, `initPdfWasm`, `configurePdfRuntime`, `disposePdfWorkers`, `PdfError` |
| `@zealakit/pdf/render` | Pure-Rust `tiny-skia` rasterizer (isolated from root bundle) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Bidirectional HTML/CSS <-> PDF conversion | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` (`"semantic"` \| `"layout"`) |
| `@zealakit/pdf/markdown` | Bidirectional GFM Markdown <-> PDF conversion | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Safe-subset LaTeX <-> PDF conversion | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Structural word/table/metadata PDF diff | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA signing & verification | `signPdfCryptographic`, `verifyPdfSignatures`, `addSignatureValidationData`, `addDocumentTimestamp`, `finalizePadesArchival`, `createWebCryptoSigner`, `createPkcs12Signer`, `resolveAiaCertificateChain`, `unwrapRfc3161TimeStampToken` |
| `@zealakit/pdf/session` | Stateful undo/redo byte snapshot session | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** AI tool schemas & executor + host adapters | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Dedicated browser / Node worker entrypoints | `dispatchWorkerOp` |

### View-Only Headless UI Adapters (`asChild`, zero default styles)

All 4 UI packages (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) expose the same **9 view-only subpaths**:

- `.` — Root viewer primitives (`PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar` / `createPdfViewer`)
- `./outline` — `PdfOutline` / `attachPdfOutline`
- `./thumbnails` — `PdfThumbnails` / `attachPdfThumbnails`
- `./search` — `PdfSearchBar` (`data-slot="pdf-search-bar"`) / `attachPdfSearchBar`
- `./forms` — Read-only `PdfFormLayer` (`data-slot="pdf-form-layer"`) / `attachPdfFormLayer`
- `./annotate` — Read-only `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) / `attachPdfAnnotationLayer`
- `./sign` — Read-only `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) / `attachPdfSignatureLayer`
- `./diff` — `PdfDiffOverlay` / `attachPdfDiff` (uses `[PDF-UI-01]` affine transforms `pdfRectPtToCssRect`)
- `./layers` — `PdfLayerList` (`data-visible="true" | "false"`) / `attachPdfLayers`

> Interactive editing controls (redaction buttons, annotation drawing toolbars, form editors) belong in **userland** using `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`) rather than the view-only UI packages.

## Quick Patterns

### 1. Open, Extract, Edit, and Always Dispose

```ts
import { openPdf, extractText } from "@zealakit/pdf";

const doc = await openPdf(pdfBytes, { password: "optional" });
try {
  const text = await extractText(doc, { startPage: 0, endPage: 2 });
  const updated = await doc.applyEditsAndExport({
    saveMode: "auto", // "auto" | "incremental" | "rewrite"
    metadata: { title: "Updated Title" },
  });
} finally {
  await doc.dispose();
}
```

### 2. Custom Wasm Initialization (`core` + `render`)

```ts
import { initPdfWasm } from "@zealakit/pdf";
import { renderPage } from "@zealakit/pdf/render";

await initPdfWasm({
  core: "/assets/pdf_core_wasm.wasm",
  render: "/assets/pdf_render_wasm.wasm",
});
const png = await renderPage(pdfBytes, 0, { format: "png", scale: 1.5 });
```

### 3. AI Agent `/tools` (22 Tools)

```ts
import { createPdfToolExecutor, toOpenAiTools } from "@zealakit/pdf/tools";

const tools = toOpenAiTools();
const exec = createPdfToolExecutor(host, {
  maxPagesPerExtract: 20,
  maxTextChars: 100_000,
});
const result = await exec("pdf_extract_text", { documentId: "doc-1" });
```

## Critical Invariants

- **Resource cleanup:** Always call `await doc.dispose()` (or `await session.dispose()`) in `finally` to release Wasm handle memory.
- **Workers & Wasm Initialization:** With `worker: "auto"` (default), core PDF operations spawn a Web Worker when `Worker` is available and automatically propagate `initPdfWasm` sources to workers. `renderPage` executes on the caller thread unless a custom rasterizer adapter is registered via `registerPdfRasterizerAdapter`.
- **4-Adapter Viewer Parity:** `pdf-react`, `pdf-vue`, `pdf-svelte`, and `pdf-vanilla` all support `PdfViewport` scroll virtualization, dynamic `pageCount` updates (`0 -> N`) without resetting zoom/scroll, `data-active` on `PdfPage`, and `asChild` region binding.
- **Signed PDFs & Redactions:** Incremental saves (`saveMode: "incremental"`) reject redactions (`PDF4005`) and repaired xref tables (`PDF4006`). Use `saveMode: "rewrite"` when redacting.
- **SSRF & URL Hygiene:** Remote asset/TSA/AIA fetches block private/loopback/link-local/CGNAT (`100.64.0.0/10`) hosts (`isBlockedPrivateHost`), validate `redirect: "manual"` hops, enforce a 4 MiB streaming byte cap, and exported HTML/Markdown neutralize `javascript:` / `data:text/html` links.
- **Runtime Validation:** AI tool calls validate arguments against `PDF_TOOL_DEFINITIONS` and fail fast with `PDF1006_INVALID_TOOL_ARGS` (`40`–`50` item limits, `maxInputBytes`, `linkUrl` scheme checks).

## Documentation

- Entrypoint: `README.md` (symlinked from root `README.md`)
- Full 9-locale overviews: `docs/overview/overview.<locale>.md` and `docs/packages/{pdf,pdf-react,pdf-vue,pdf-svelte,pdf-vanilla}/overview.<locale>.md`
