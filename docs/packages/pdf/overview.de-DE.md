# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Abhängigkeitsfreier Rust/Wasm-PDF-Parser, -Extraktor, -Editor, -Formularfüller, -Generator, PAdES-Signierer, PDF/A-2b-Konverter, Rasterizer und KI-`/tools` für Browser, Node.js (`>=20`), Bun und Edge-Runtimes.

Status: **`1.0.0-beta.2` — Beta-Vorabversion; APIs können sich bis `1.0.0` ändern.** Lizenz: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` behält `"dependencies": {}` ohne Browser-DOM-Globals bei und isoliert den `tiny-skia`-Rasterizer in `@zealakit/pdf/render`, sodass Text- und KI-Workloads `pdf_render_wasm.wasm` nie herunterladen.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Subpfad | Beschreibung | Wichtige Exporte |
| --- | --- | --- |
| `@zealakit/pdf` | Parsen, Entschlüsseln, Extrahieren, Zusammenführen/Teilen, Formulare, Generieren, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Reiner Rust-`tiny-skia`-Rasterizer (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Bidirektionales HTML/CSS/DOM <-> PDF | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Bidirektionales GFM Markdown <-> PDF | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Sichere Teilmenge LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Wort-, Tabellen- und Metadaten-Diff | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA Signierung & Verifizierung | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Zustandsbehaftete Undo/Redo-Snapshot-Sitzung | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** KI-Tool-Schemas & Executor | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Dedizierter Browser- / Node-Worker-Dispatcher | `dispatchWorkerOp` |

## Beginner Example

```ts
import { openPdf, extractText, generatePdf } from "@zealakit/pdf";
import { renderPage } from "@zealakit/pdf/render";

const pdfBytes = await generatePdf({
  title: "Hello PDF",
  blocks: [{ kind: "heading", level: 1, text: "Welcome to @zealakit/pdf" }],
});

const doc = await openPdf(pdfBytes);
try {
  const { fullText } = await extractText(doc);
  console.log(fullText);
  const png = await renderPage(doc, 0, { format: "png", scale: 1.5 });
  console.log("Rendered PNG:", png.widthPx, "x", png.heightPx);
} finally {
  await doc.dispose();
}
```
