# @zealakit/pdf

High-performance Rust/Wasm PDF core, pure-Rust rasterizer, AI /tools, and headless UI adapters.

- 版本: `1.0.0-beta.1`
- 许可证: MIT (nqhed - Huy Ed. Nguyen)

阅读 [English](./README.md) | [Tiếng Việt](./README_VI.md).

## 核心能力

- **往返编辑与增量保存：** 通过 `openPdf` 打开现有 PDF，读取/更新/删除批注、替换或插入图像、修补元数据、涂黑敏感区域（`saveMode: "rewrite"`）或执行保留数字签名的增量保存（`saveMode: "auto" | "incremental"`）。
- **智能分页生成与双向 HTML <-> PDF：** 使用 `generatePdf` 生成矢量 PDF，或通过 `@zealakit/pdf/html`（`convertHtmlToPdf`、`convertHtmlToPdfWithReport`）将 DOM 与 HTML/CSS 转为矢量 PDF，亦可通过 `convertPdfToHtml` 将 PDF 导出为防 XSS 的 `"semantic"` / `"layout"` HTML5。
- **面向 AI/RAG 的 PDF 转 Markdown（`@zealakit/pdf/markdown`）：** 通过 `convertPdfToMarkdown` 重构清洁的 GitHub-Flavored Markdown，支持去重页眉页脚、精确一次的 GFM 表格、连字符合并、YAML Frontmatter 与有界图像提取。
- **扩展导出适配器：** 通过 `exportDocumentToPdf` 与 `exportTableToPdf` 高效导出富文本与大规模流式表格，零外部运行时依赖。
- **企业级文档比对、压缩、PAdES 签名、OCR、图层与 PDF/A-2b：** 通过 `@zealakit/pdf/diff` 比对修订、`optimizePdf` 压缩资源、`@zealakit/pdf/sign` 签验 PAdES-B-B/B-T、`embedOcrTextLayer` 嵌入可检索 OCR 文本层、`getLayers` 控制 CAD `/OCG` 图层，并支持 `PDF/A-2b` 合规校验与转换。
