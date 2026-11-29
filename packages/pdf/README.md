# @zealakit/pdf

Zero-dependency Rust/Wasm PDF parser, extractor, manipulator, form filler, generator, rasterizer, and AI /tools.

- Version: `1.0.0-beta.1`
- License: MIT (nqhed - Huy Ed. Nguyen)

Read in [Tiếng Việt](./README_VI.md) | [中文](./README_CN.md).

## Subpaths & Capabilities

- `@zealakit/pdf`: `openPdf`, `inspectPdf`, `generatePdf`, `applyEditsAndExport`, `getAnnotations`, `getPageImages`, `exportDocumentToPdf`, `exportTableToPdf`, form filling, splitting/merging, and text/raster extraction.
- `@zealakit/pdf/html`: `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, and `convertPdfToHtml` for bidirectional style-preserving HTML <-> PDF conversion.
- `@zealakit/pdf/markdown`: `convertPdfToMarkdown` for RAG-ready GitHub-Flavored Markdown reconstruction with boilerplate stripping and exact-once tables.
- `@zealakit/pdf/tools`: 20 AI tool schemas (`pdf_to_markdown`, `pdf_to_html`, etc.) and handlers.
