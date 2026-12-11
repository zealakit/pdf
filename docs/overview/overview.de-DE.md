# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Ein schnelles, abhängigkeitsfreies Rust/WebAssembly-PDF-Toolkit für **Browser, Node.js (`>=20`), Bun, Edge-Runtimes und KI-Agenten** — mit optionalen Headless-UI-Adaptern für **React, Vue 3, Svelte 5 und Vanilla DOM**.

Status: **`1.0.0-beta.2` — Beta-Vorabversion; APIs können sich bis `1.0.0` ändern.** Lizenz: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` ist eine Dual-Wasm-PDF-Engine (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) ohne Laufzeitabhängigkeiten. Die vier UI-Adapter (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) bieten schreibgeschützte Headless-Primitive (`asChild`, kein Standard-CSS); interaktive Bearbeitungssteuerelemente gehören in Ihre Anwendung auf Basis von `@zealakit/pdf`.

---

## Why `@zealakit/pdf`?

- **Keine Laufzeitabhängigkeiten:** Das Kernpaket `@zealakit/pdf` hat `"dependencies": {}` und greift nie auf Browser-DOM-Globals zu, sodass es identisch in Node.js, Bun, Cloudflare Workers und Browsern läuft.
- **Dual-Wasm-Tree-Shaking:** Parsen, Extrahieren, Generieren und Signieren liegen in `pdf_core_wasm.wasm` (`~576 KiB` gzipped). Die Pixel-Rasterung liegt separat in `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), sodass Text- und KI-Apps den Rasterizer nicht herunterladen.
- **Schreibgeschützte Headless-UI-Adapter:** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` und `@zealakit/pdf-vanilla` teilen 9 zusammensetzbare Subpfade (`asChild`, kein Standard-CSS) und belassen benutzerdefinierte Bearbeitungssteuerelemente in Ihrer App.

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

| Import-Pfad | Funktion | Wichtige Exporte |
| --- | --- | --- |
| `@zealakit/pdf` | Öffnen, Prüfen, Extrahieren, Teilen/Zusammenführen, Formulare, Bearbeiten, Generieren, Optimieren, OCR, OCG-Ebenen, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Reiner Rust-Seitenrasterizer `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`); läuft auf dem Aufrufer-Thread, sofern kein eigener Adapter registriert ist | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Bidirektionale HTML/CSS/DOM <-> PDF Konvertierung mit XSS-Bereinigung | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | RAG-fähige bidirektionale GFM Markdown <-> PDF Konvertierung | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Sichere Teilmenge LaTeX <-> PDF Konvertierung | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Wort-, Tabellen- und Metadatenvergleich über PDF-Revisionen | `diffPdfs` |
| `@zealakit/pdf/sign` | Digitale Signaturen & Verifizierung nach PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Zustandsbehafteter Undo/Redo-Verlauf für interaktive Bearbeitungsabläufe | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** KI-Tool-Schemas & Executor (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Browser-Web-Worker & Node `worker_threads` Dispatcher (`worker: "auto"` startet einen Worker bei verfügbarem `Worker` und überträgt `initPdfWasm`-Quellen) | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

Jedes UI-Paket ([`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md), [`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.de-DE.md), [`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.de-DE.md), [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.de-DE.md)) teilt exakt dieselben 9 schreibgeschützten Subpfade mit voller Parität für Scroll-Virtualisierung (`PdfViewport`), dynamische `pageCount`-Aktualisierungen, `data-active` auf `PdfPage` und `asChild`-Regionenbindung:

- `.` (Root-Viewer: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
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

Alle Core- und Subpfad-Fehler sind Instanzen von `PdfError` mit strukturiertem `code`, `domain`, `recoverable` und `details`:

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

- **Ressourcenlimits:** Übergeben Sie `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` an `openPdf` / `renderPage`, um nicht vertrauenswürdige Dateien zu begrenzen.
- **SSRF-Schutz:** Entfernte Asset-URLs in HTML/LaTeX, TSA-Endpunkte und AIA-Abfragen lehnen Loopback-, private RFC 1918- und Link-Local-Adressen automatisch ab.
- **Abbruch:** Übergeben Sie `signal: abortController.signal` an jede asynchrone API, um eingereihte oder laufende Vorgänge abzubrechen (`PDF1005_ABORTED`).

---

## 6. Contributing & Local Verification

Im `pdf/`-Repository ausführen:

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
