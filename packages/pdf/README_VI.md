# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Thư viện Rust/Wasm xử lý PDF không phụ thuộc runtime ngoài: đọc/tách chữ & bảng, chỉnh sửa khứ hồi, điền form, tạo PDF phân trang thông minh, ký số PAdES, chuẩn hoá PDF/A-2b, render ảnh và 22 AI `/tools` cho Browser, Node.js (`>=20`), Bun và Edge.

- **Phiên bản:** `1.0.0-beta.2`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

## Cài đặt

```bash
pnpm add @zealakit/pdf
```

## Danh sách Subpath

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
| `@zealakit/pdf/worker` | Worker cho Browser / Node `worker_threads` | `dispatchWorkerOp` |

## Ví dụ cho người mới

```ts
import { openPdf, extractText, generatePdf } from "@zealakit/pdf";
import { renderPage } from "@zealakit/pdf/render";

const pdfBytes = await generatePdf({
  title: "Xin chào PDF",
  blocks: [{ kind: "heading", level: 1, text: "Bắt đầu với @zealakit/pdf" }],
});

const doc = await openPdf(pdfBytes);
try {
  const { fullText } = await extractText(doc);
  console.log(fullText);
  const png = await renderPage(doc, 0, { format: "png", scale: 1.5 });
  console.log("Ảnh PNG:", png.widthPx, "x", png.heightPx);
} finally {
  await doc.dispose();
}
```
