# @zealakit/pdf

Zero-dependency Rust/Wasm PDF parser, extractor, manipulator, form filler, generator, rasterizer, and AI /tools.

- 版本: `1.0.0-beta.1`
- 许可证: MIT (nqhed - Huy Ed. Nguyen)

阅读 [English](./README.md) | [Tiếng Việt](./README_VI.md).

## 子路径与功能

- `@zealakit/pdf`：`openPdf`、`inspectPdf`、`generatePdf`、`applyEditsAndExport`、`getAnnotations`、`getPageImages`、`exportDocumentToPdf`、`exportTableToPdf`、表单填充、拆分/合并与文本/光栅提取。
- `@zealakit/pdf/html`：`convertHtmlToPdf` 与 `convertHtmlToPdfWithReport`，支持保留样式的矢量 HTML/DOM 转 PDF 与智能分页。
- `@zealakit/pdf/tools`：AI 工具模式与处理器。
