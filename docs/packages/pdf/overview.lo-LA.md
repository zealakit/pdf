# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

ຕົວວິເຄາະ, ຕົວດຶງຂໍ້ມູນ, ຕົວແກ້ໄຂ, ຕົວຕື່ມຟອມ, ຕົວສ້າງ, ຕົວເຊັນ PAdES, ຕົວແປງ PDF/A-2b, rasterizer ແລະ AI `/tools` ໃນ Rust/Wasm ທີ່ບໍ່ມີການເພິ່ງພາອາໄສພາຍນອກ ສຳລັບ Browsers, Node.js (`>=20`), Bun ແລະ Edge runtimes.

ສະຖານະ: **`1.0.0-beta.2` — ລຸ້ນທົດສອບ beta; API ອາດຈະປ່ຽນແປງຈົນກວ່າຈະເຖິງ `1.0.0`.** ໃບອະນຸຍາດ: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` ຮັກສາ `"dependencies": {}` ໂດຍບໍ່ມີ DOM globals ຂອງບຣາວເຊີ ແລະ ແຍກ `tiny-skia` rasterizer ໄວ້ໃນ `@zealakit/pdf/render` ເພື່ອໃຫ້ວຽກຂໍ້ຄວາມ ແລະ AI ບໍ່ຕ້ອງດາວໂຫຼດ `pdf_render_wasm.wasm`.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Subpath | ຄຳອະທິບາຍ | ການສົ່ງອອກຫຼັກ |
| --- | --- | --- |
| `@zealakit/pdf` | ວິເຄາະ, ຖອດລະຫັດ, ດຶງຂໍ້ມູນ, ລວມ/ແຍກ, ຟອມ, ສ້າງ, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Pure-Rust `tiny-skia` rasterizer (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | ແປງ HTML/CSS/DOM <-> PDF ສອງທິດທາງ | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | ແປງ GFM Markdown <-> PDF ສອງທິດທາງ | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | ແປງຊຸດຍ່ອຍທີ່ປອດໄພ LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | ປຽບທຽບຄຳສັບ, ຕາຕະລາງ ແລະ metadata | `diffPdfs` |
| `@zealakit/pdf/sign` | ເຊັນ ແລະ ຢັ້ງຢືນ PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | ຊ່ວງເວລາພາບຖ່າຍ Undo/Redo ແບບມີສະຖານະ | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** AI tool schemas & executor | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | ຕົວຈັດການ worker ສະເພາະບຣາວເຊີ / Node | `dispatchWorkerOp` |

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
