# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Analyseur, extracteur, éditeur, remplisseur de formulaires, générateur, signataire PAdES, convertisseur PDF/A-2b, rastériseur et `/tools` IA en Rust/Wasm sans dépendance pour navigateurs, Node.js (`>=20`), Bun et runtimes Edge.

Statut : **`1.0.0-beta.2` — pré-version bêta ; les API peuvent changer jusqu'à `1.0.0`.** Licence : MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` conserve `"dependencies": {}` sans aucune globale DOM du navigateur et isole le rastériseur `tiny-skia` dans `@zealakit/pdf/render` afin que les charges texte et IA ne téléchargent jamais `pdf_render_wasm.wasm`.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Sous-chemin | Description | Exports principaux |
| --- | --- | --- |
| `@zealakit/pdf` | Analyser, déchiffrer, extraire, fusionner/découper, formulaires, générer, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Rastériseur pur Rust `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | HTML/CSS/DOM <-> PDF bidirectionnel | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | GFM Markdown <-> PDF bidirectionnel | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Sous-ensemble sûr LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Comparaison de mots, tableaux et métadonnées | `diffPdfs` |
| `@zealakit/pdf/sign` | Signature et vérification PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Session d'instantanés Undo/Redo avec état | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** schémas et exécuteur d'outils IA | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Répartiteur de worker dédié navigateur / Node | `dispatchWorkerOp` |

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
