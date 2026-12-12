# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Analizador, extractor, editor, rellenador de formularios, generador, firmante PAdES, conversor PDF/A-2b, rasterizador y `/tools` de IA en Rust/Wasm sin dependencias externas para navegadores, Node.js (`>=20`), Bun y Edge.

Estado: **`1.0.0-beta.3` — versión beta preliminar; las API pueden cambiar hasta `1.0.0`.** Licencia: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` mantiene `"dependencies": {}` sin globales DOM del navegador y aísla el rasterizador `tiny-skia` en `@zealakit/pdf/render` para que las cargas de texto e IA nunca descarguen `pdf_render_wasm.wasm`.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Subruta | Descripción | Exportaciones principales |
| --- | --- | --- |
| `@zealakit/pdf` | Analizar, descifrar, extraer, unir/dividir, formularios, generar, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Rasterizador en Rust puro `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | HTML/CSS/DOM <-> PDF bidireccional | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | GFM Markdown <-> PDF bidireccional | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Subconjunto seguro LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Comparación de palabras, tablas y metadatos | `diffPdfs` |
| `@zealakit/pdf/sign` | Firma y verificación PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Sesión de instantáneas Undo/Redo con estado | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** esquemas y ejecutor de herramientas IA | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Despachador dedicado de workers para navegador / Node | `dispatchWorkerOp` |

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
