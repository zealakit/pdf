# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Un conjunto de herramientas PDF rápido y sin dependencias externas en Rust/WebAssembly para **navegadores, Node.js (`>=20`), Bun, entornos Edge y agentes de IA** — con adaptadores de interfaz headless opcionales para **React, Vue 3, Svelte 5 y Vanilla DOM**.

Estado: **`1.0.0-beta.3` — versión beta preliminar; las API pueden cambiar hasta `1.0.0`.** Licencia: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` es un motor PDF de doble módulo Wasm (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) sin dependencias de ejecución. Los cuatro adaptadores de interfaz (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) ofrecen primitivas headless de solo lectura (`asChild`, sin CSS predeterminado); los controles de edición interactiva pertenecen a tu aplicación usando `@zealakit/pdf`.

---

## Why `@zealakit/pdf`?

- **Sin dependencias en tiempo de ejecución:** el paquete principal `@zealakit/pdf` mantiene `"dependencies": {}` y no toca variables globales del DOM, por lo que se ejecuta igual en Node.js, Bun, Cloudflare Workers y navegadores.
- **Tree-shaking con doble Wasm:** el análisis, extracción, generación y firma residen en `pdf_core_wasm.wasm` (`~576 KiB` en gzip). La rasterización de píxeles vive aparte en `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), evitando descargas innecesarias en aplicaciones de texto o IA.
- **Adaptadores de UI headless de solo lectura:** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` y `@zealakit/pdf-vanilla` comparten 9 subrutas componibles (`asChild`, sin CSS por defecto) dejando los controles de edición en tu aplicación.

---

## 1. Installation

```bash
# Core PDF engine (required)
pnpm add @zealakit/pdf

# Optional: pick a view-only UI adapter for your framework
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

---

## 2. 5-Minute Quickstart

### Read & Extract Text / Tables

```ts
import { openPdf, extractText, extractTables } from "@zealakit/pdf";
import { readFile } from "node:fs/promises";

const bytes = await readFile("invoice.pdf");
const doc = await openPdf(bytes);

try {
  console.log("Pages:", doc.pageCount);

  const text = await extractText(doc, { startPage: 0, endPage: 1 });
  console.log(text.fullText);

  const tables = await extractTables(doc);
  console.log("Detected tables:", tables.tables.length);
} finally {
  // Always dispose handles to free Wasm memory
  await doc.dispose();
}
```

### Generate a Vector PDF

```ts
import { generatePdf } from "@zealakit/pdf";
import { writeFile } from "node:fs/promises";

const pdfBytes = await generatePdf({
  title: "Monthly Report",
  pageSize: "A4",
  headerText: "Confidential — {{page}} / {{totalPages}}",
  blocks: [
    { kind: "heading", level: 1, text: "Q4 Summary" },
    { kind: "paragraph", text: "Generated locally in Rust/Wasm with zero external tools." },
    {
      kind: "table",
      headers: ["Item", "Amount"],
      rows: [
        ["Licenses", "$1,200"],
        ["Support", "$400"],
      ],
    },
  ],
});

await writeFile("report.pdf", pdfBytes);
```

### Render a Page to PNG

```ts
import { renderPage } from "@zealakit/pdf/render";

const img = await renderPage(pdfBytes, 0, { format: "png", scale: 1.5 });
if (img.format === "png") {
  console.log(`Rendered ${img.widthPx}x${img.heightPx} (${img.data.byteLength} bytes)`);
}
```

---

## 3. Package & Subpath Architecture

### Core Subpaths (`@zealakit/pdf/*`)

| Ruta de importación | Qué hace | Exportaciones principales |
| --- | --- | --- |
| `@zealakit/pdf` | Abrir, inspeccionar, extraer, dividir/combinar, formularios, editar, generar, optimizar, OCR, capas OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Rasterizador de páginas en Rust puro `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`); se ejecuta en el hilo llamante salvo que se registre un adaptador propio | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Conversión bidireccional HTML/CSS/DOM <-> PDF con saneamiento XSS | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Conversión bidireccional GFM Markdown <-> PDF lista para RAG | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Conversión bidireccional de subconjunto seguro LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Comparación de palabras, tablas y metadatos entre revisiones PDF | `diffPdfs` |
| `@zealakit/pdf/sign` | Firmas digitales y verificación PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Sesión con historial Undo/Redo para flujos de edición interactiva | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** esquemas y ejecutor de herramientas IA (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Despachadores para Web Worker y Node `worker_threads` (`worker: "auto"` inicia un Worker si `Worker` está disponible y propaga orígenes de `initPdfWasm`) | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

Cada paquete de UI ([`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md), [`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.es-ES.md), [`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.es-ES.md), [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.es-ES.md)) comparte las mismas 9 subrutas de solo lectura con paridad completa en virtualización de desplazamiento (`PdfViewport`), actualizaciones dinámicas de `pageCount`, `data-active` en `PdfPage` y enlace de regiones `asChild`:

- `.` (Visor raíz: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
- `./outline` (`PdfOutline`)
- `./thumbnails` (`PdfThumbnails`)
- `./search` (`PdfSearchBar`)
- `./forms` (`PdfFormLayer`)
- `./annotate` (`PdfAnnotationLayer`)
- `./sign` (`PdfSignatureLayer`)
- `./diff` (`PdfDiffOverlay`)
- `./layers` (`PdfLayerList`)

---

## 4. Common Recipes

### Round-Trip Editing & Signature-Safe Save

```ts
const doc = await openPdf(existingBytes);
try {
  const edited = await doc.applyEditsAndExport({
    saveMode: "auto", // "auto" | "incremental" | "rewrite"
    metadata: { author: "Alice" },
    annotations: [
      {
        id: "note-1",
        pageIndex: 0,
        kind: "text",
        rectPt: { x: 72, y: 700, width: 24, height: 24 },
        contents: "Please review section 2",
      },
    ],
  });
} finally {
  await doc.dispose();
}
```

### Bidirectional HTML, Markdown & LaTeX

```ts
import { convertHtmlToPdf, convertPdfToHtml } from "@zealakit/pdf/html";
import { convertPdfToMarkdown, convertMarkdownToPdf } from "@zealakit/pdf/markdown";
import { convertLatexToPdf, convertPdfToLatex } from "@zealakit/pdf/latex";

const fromHtml = await convertHtmlToPdf("<h1>Invoice</h1><p>Total: $99</p>");
const backToHtml = await convertPdfToHtml(fromHtml, { mode: "semantic" });

const fromMd = await convertMarkdownToPdf("# Notes\n\n- **Fast** local PDF");
const backToMd = await convertPdfToMarkdown(fromMd, { includeFrontmatter: true });

const fromTex = await convertLatexToPdf(String.raw`\documentclass{article}\begin{document}\section{Hello}World\end{document}`);
const backToTex = await convertPdfToLatex(fromTex);
```

### PAdES Digital Signatures & `PDF/A-2b`

```ts
import { convertToPdfA, validatePdfArchival } from "@zealakit/pdf";
import { createWebCryptoSigner, signPdfCryptographic, verifyPdfSignatures } from "@zealakit/pdf/sign";

// Archive as PDF/A-2b (embeds XMP metadata, sRGB ICC v2.1 profile, trailer /ID)
const { pdfBytes: archivalPdf, report } = await convertToPdfA(pdfBytes, { profile: "PDF/A-2b" });
console.log("PDF/A-2b compliant:", report.compliant);

// Sign & verify with WebCrypto
const signer = createWebCryptoSigner(privateKey, [leafCertDer]);
const signedPdf = await signPdfCryptographic(archivalPdf, {
  signer,
  padesLevel: "B-B",
  reason: "Approved",
});
const verify = await verifyPdfSignatures(signedPdf, { trustedRootsDer: [rootCertDer] });
console.log("All signatures valid:", verify.allValid);
```

### AI Agent Integration (22 Tools)

```ts
import { createPdfToolExecutor, toGeminiTools, toOpenAiTools } from "@zealakit/pdf/tools";

const executor = createPdfToolExecutor(
  {
    getBytes: async (ref) => myStore.get(ref)!,
    putBytes: async (bytes) => myStore.save(bytes),
  },
  { maxPagesPerExtract: 25, maxInputBytes: 20_000_000 },
);

const openaiTools = toOpenAiTools();
const geminiTools = toGeminiTools();
const res = await executor("pdf_inspect", { documentId: "doc-1" });
```

---

## 5. Error Handling & Safety Limits

Todos los errores del núcleo y subrutas son instancias de `PdfError` con campos estructurados `code`, `domain`, `recoverable` y `details`:

```ts
import { isPdfError } from "@zealakit/pdf";

try {
  await openPdf(corruptBytes);
} catch (err) {
  if (isPdfError(err)) {
    console.error(err.code, err.domain, err.message);
  }
}
```

- **Límites de recursos:** pasa `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` a `openPdf` / `renderPage` para acotar archivos no confiables.
- **Protección SSRF:** las URLs de recursos remotos en HTML/LaTeX, endpoints TSA y consultas AIA rechazan automáticamente direcciones loopback, privadas RFC 1918 y link-local.
- **Cancelación:** pasa `signal: abortController.signal` a cualquier API asíncrona para cancelar trabajo en cola o en ejecución (`PDF1005_ABORTED`).

---

## 6. Contributing & Local Verification

Ejecuta dentro del repositorio `pdf/`:

```bash
# Rust tests & clippy
cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path Cargo.toml --workspace

# Full TypeScript + Wasm + UI + security + size + tree-shaking check suite
pnpm check

# Quick performance benchmark & 9-locale README check
pnpm bench
pnpm readme:check

# Release, Cargo crates & npm publish checks
pnpm release:check
pnpm publish:check

# Manual publish (after cargo login & npm login)
pnpm cargo:publish:all   # publishes zealakit-pdf-common -> zealakit-pdf-core -> zealakit-pdf-render -> zealakit-pdf
pnpm npm:publish:all     # publishes @zealakit/pdf and all 4 UI adapter tarballs
```

### Rust Crates (`crates.io`)

```bash
cargo add zealakit-pdf
# Or core only (without the tiny-skia rasterizer):
cargo add zealakit-pdf --no-default-features --features core
```
