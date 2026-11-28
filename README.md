# @zealakit/pdf

High-performance Rust/Wasm PDF core, pure-Rust rasterizer, AI /tools, and headless UI adapters.

- Version: `1.0.0-beta.1`
- License: MIT (nqhed - Huy Ed. Nguyen)

Read in [Tiếng Việt](./README_VI.md) | [中文](./README_CN.md).

## Key Capabilities

- **Round-Trip Editing & Incremental Save:** Open existing PDFs with `openPdf`, inspect/modify/delete annotations, replace or insert images, patch metadata, redact content regions (`saveMode: "rewrite"`), or append signature-safe updates (`saveMode: "auto" | "incremental"`).
- **Smart-Paginated Generation & HTML-to-PDF:** Build vector PDFs via `generatePdf` or convert DOM elements and HTML/CSS strings via `@zealakit/pdf/html` (`convertHtmlToPdf`, `convertHtmlToPdfWithReport`) with orphan heading prevention, `<thead>` repetition, and running headers/footers.
- **Headless Adapter Exports:** Export structured rich documents (`exportDocumentToPdf`) and streaming high-row-count tables (`exportTableToPdf`) with zero external runtime dependencies.
- **Enterprise Diff, Compaction, PAdES, OCR, Layers & PDF/A-2b:** Compare revisions (`@zealakit/pdf/diff`), compact streams (`optimizePdf`), sign & verify PAdES-B-B/B-T (`@zealakit/pdf/sign`), inject OCR text layers (`embedOcrTextLayer`), filter CAD `/OCG` layers (`getLayers`), and validate/convert `PDF/A-2b`.
