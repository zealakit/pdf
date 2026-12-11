# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Thư viện Rust/Wasm xử lý PDF không phụ thuộc runtime ngoài: đọc/tách chữ & bảng, chỉnh sửa khứ hồi, điền form, tạo PDF phân trang thông minh, ký số PAdES, chuẩn hoá PDF/A-2b, render ảnh và 22 AI `/tools` cho Browser, Node.js (`>=20`), Bun và Edge.

Trạng thái: **`1.0.0-beta.2` — bản thử nghiệm beta; API có thể thay đổi cho đến `1.0.0`.** Giấy phép: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` giữ `"dependencies": {}` với không biến toàn cục DOM trình duyệt, đồng thời tách bộ render `tiny-skia` vào `@zealakit/pdf/render` để các tác vụ văn bản và AI không phải tải `pdf_render_wasm.wasm`.

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| Subpath | Chức năng | API chính |
| --- | --- | --- |
| `@zealakit/pdf` | Mở, giải mã, trích xuất, cắt/ghép, form, tạo PDF, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Bộ render ảnh thuần Rust `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Chuyển đổi HTML/CSS/DOM <-> PDF hai chiều | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Chuyển đổi GFM Markdown <-> PDF hai chiều | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Chuyển đổi LaTeX an toàn <-> PDF hai chiều | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | So sánh chữ, bảng và metadata | `diffPdfs` |
| `@zealakit/pdf/sign` | Ký số & xác thực PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Phiên làm việc Undo/Redo | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** AI tool schema & executor | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Worker chuyên dụng cho Browser / Node | `dispatchWorkerOp` |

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
