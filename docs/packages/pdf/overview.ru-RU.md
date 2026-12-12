# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Парсер, экстрактор, редактор, заполнитель форм, генератор, подписант PAdES, конвертер PDF/A-2b, растеризатор и AI `/tools` на Rust/Wasm без внешних зависимостей для браузеров, Node.js (`>=20`), Bun и Edge.

Статус: **`1.0.0-beta.3` — бета-версия; API может меняться до `1.0.0`.** Лицензия: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` сохраняет `"dependencies": {}` без глобальных объектов DOM браузера и изолирует растеризатор `tiny-skia` в `@zealakit/pdf/render`, чтобы текстовые и AI-нагрузки не загружали `pdf_render_wasm.wasm`.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Подпуть | Описание | Основные экспорты |
| --- | --- | --- |
| `@zealakit/pdf` | Парсинг, расшифровка, извлечение, слияние/разделение, формы, генерация, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Растеризатор на чистом Rust `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Двусторонняя конвертация HTML/CSS/DOM <-> PDF | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Двусторонняя конвертация GFM Markdown <-> PDF | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Безопасное подмножество LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Сравнение слов, таблиц и метаданных | `diffPdfs` |
| `@zealakit/pdf/sign` | Подпись и проверка PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Сессия снимков с историей Undo/Redo | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** схемы AI-инструментов и исполнитель | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Выделенный диспетчер воркеров браузера / Node | `dispatchWorkerOp` |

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
