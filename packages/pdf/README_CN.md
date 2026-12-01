# @zealakit/pdf

Zero-dependency Rust/Wasm PDF parser, extractor, manipulator, form filler, generator, rasterizer, and AI /tools.

- 版本: `1.0.0-beta.1`
- 许可证: MIT (nqhed - Huy Ed. Nguyen)

阅读 [English](./README.md) | [Tiếng Việt](./README_VI.md).

## 子路径与功能

- `@zealakit/pdf`：`openPdf`、`inspectPdf`、`generatePdf`、`applyEditsAndExport`、`getAnnotations`、`getPageImages`、`exportDocumentToPdf`、`exportTableToPdf`、表单填充、拆分/合并与文本/光栅提取。
- `@zealakit/pdf/html`：`convertHtmlToPdf`、`convertHtmlToPdfWithReport` 与 `convertPdfToHtml`，支持双向保真 HTML <-> PDF 转换与 XSS 防护。
- `@zealakit/pdf/markdown`：`convertPdfToMarkdown`，为 RAG/LLM 重构清洁 GitHub-Flavored Markdown，支持去重页眉页脚与精确表格。
- `@zealakit/pdf/tools`：20 个 AI 工具模式（含 `pdf_to_markdown`、`pdf_to_html` 等）与处理器。
