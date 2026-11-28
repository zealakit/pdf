---
name: zealakit-pdf
description: Parse, extract text/tables, edit/redact/incrementally save, convert HTML to vector PDF, stream tables, fill forms, generate, render, and view PDFs locally via @zealakit/pdf and headless UI adapters.
---

# `@zealakit/pdf` Usage Guide

- **Universal Core (Zero dependencies, Server + Browser):**
  - `@zealakit/pdf` (parse, decrypt RC4/AES-128/AES-256, `extractText`, `extractTables`, `extractOutline`, `searchText`, `splitPdf`, `mergePdfs`, `getFormFields`, `fillForm`, `getAnnotations`, `getPageImages`, round-trip `applyEditsAndExport` with redactions & signature-safe incremental save, Smart-Paginated `generatePdf`, and standalone `exportDocumentToPdf` / `exportTableToPdf`)
  - `@zealakit/pdf/html` (isolated vector HTML-to-PDF conversion via `convertHtmlToPdf` / `convertHtmlToPdfWithReport` with Document-CSS subset, Smart Pagination, and `fonts`/`fontLoader` parity across Browser, Node, Bun, and Edge)
  - `@zealakit/pdf/render` (pure-Rust `tiny-skia` rasterizer)
  - `@zealakit/pdf/tools` (13 AI tool definitions + executor including `pdf_apply_edits` and `pdf_convert_html`)
- **Headless UI Adapters (`asChild` polymorphic API, zero default styles):**
  - `@zealakit/pdf-vanilla`, `@zealakit/pdf-react` (7 subpaths), `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` (including `PdfRedactionTool` and existing-annotation hydration)
