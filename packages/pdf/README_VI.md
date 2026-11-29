# @zealakit/pdf

Zero-dependency Rust/Wasm PDF parser, extractor, manipulator, form filler, generator, rasterizer, and AI /tools.

- Phiên bản: `1.0.0-beta.1`
- Giấy phép: MIT (nqhed - Huy Ed. Nguyen)

Đọc bằng [English](./README.md) | [中文](./README_CN.md).

## Subpath & Tính năng

- `@zealakit/pdf`: `openPdf`, `inspectPdf`, `generatePdf`, `applyEditsAndExport`, `getAnnotations`, `getPageImages`, `exportDocumentToPdf`, `exportTableToPdf`, điền biểu mẫu, tách/gộp trang và trích xuất văn bản/ảnh.
- `@zealakit/pdf/html`: `convertHtmlToPdf`, `convertHtmlToPdfWithReport` và `convertPdfToHtml` chuyển đổi HTML <-> PDF hai chiều giữ nguyên kiểu dáng và an toàn XSS.
- `@zealakit/pdf/markdown`: `convertPdfToMarkdown` tái cấu trúc GitHub-Flavored Markdown tối ưu cho RAG/LLM với khử header/footer lặp và bảng GFM chính xác.
- `@zealakit/pdf/tools`: 20 lược đồ công cụ AI (`pdf_to_markdown`, `pdf_to_html`, v.v.) và bộ xử lý.
