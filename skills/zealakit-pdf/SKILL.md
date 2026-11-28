---
name: zealakit-pdf
description: Parse, extract text/tables, fill forms, generate, render, and view PDFs locally via @zealakit/pdf and headless UI adapters.
---

# `@zealakit/pdf` Usage Guide

- **Universal Core (Zero dependencies, Server + Browser):**
  - `@zealakit/pdf` (parse, decrypt RC4/AES-128/AES-256, extractText, extractTables, extractOutline, searchText, splitPdf, mergePdfs, getFormFields, fillForm, generatePdf)
  - `@zealakit/pdf/render` (pure-Rust `tiny-skia` rasterizer)
  - `@zealakit/pdf/tools` (11 AI tool definitions + executor)
- **Headless UI Adapters (`asChild` polymorphic API, zero default styles):**
  - `@zealakit/pdf-vanilla`, `@zealakit/pdf-react` (7 subpaths), `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`
