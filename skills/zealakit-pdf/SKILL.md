---
name: zealakit-pdf
description: Parse, extract text/tables, edit/redact/incrementally save, convert HTML to vector PDF, stream tables, fill forms, generate, render, and view PDFs locally via @zealakit/pdf and headless UI adapters.
---

# `@zealakit/pdf` Usage Guide

- **Universal Core (Zero dependencies, Server + Browser):**
  - `@zealakit/pdf` (parse, decrypt RC4/AES-128/AES-256, `extractText`, `extractTables`, `extractOutline`, `searchText`, `splitPdf`, `mergePdfs`, `getFormFields`, `fillForm`, `getAnnotations`, `getPageImages`, round-trip `applyEditsAndExport` with redactions & signature-safe incremental save, Smart-Paginated `generatePdf`, and standalone `exportDocumentToPdf` / `exportTableToPdf`)
  - `@zealakit/pdf/html` (bidirectional HTML <-> PDF: `convertHtmlToPdf` / `convertHtmlToPdfWithReport` plus XSS-safe `convertPdfToHtml` in `"semantic"` and `"layout"` modes across Browser, Node, Bun, and Edge)
  - `@zealakit/pdf/markdown` (`convertPdfToMarkdown` for RAG-ready GFM reconstruction with boilerplate stripping, exact-once pipe tables, YAML frontmatter, and bounded image assets)
  - `@zealakit/pdf/render` (pure-Rust `tiny-skia` rasterizer)
  - `@zealakit/pdf/tools` (20 AI tool definitions + executor including `pdf_to_markdown`, `pdf_to_html`, `pdf_apply_edits`, and `pdf_convert_html`)
- **Headless UI Adapters (`asChild` polymorphic API, zero default styles):**
  - `@zealakit/pdf-vanilla`, `@zealakit/pdf-react` (7 subpaths), `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` (including `PdfRedactionTool` and existing-annotation hydration)
