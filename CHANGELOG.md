# Changelog

## Unreleased

- Initial `@zealakit/pdf` Rust/Wasm core (`@zealakit/pdf`, `/render`, `/tools`), headless UI adapters (`vanilla`, `react` 7 subpaths, `vue`, `svelte`), conformance suite, and Playwright e2e verification.
- Added round-trip existing PDF editing (`getAnnotations`, `getPageImages`, upsert-by-ID, `deleteAnnotationIds`, `imageReplacements`, `metadata`, `contentPatches`, content-stream `redactions`, and signature-safe incremental save `PDF4005`/`PDF4006`), Smart Pagination + standalone `exportDocumentToPdf`/`exportTableToPdf`, isolated `@zealakit/pdf/html` vector HTML-to-PDF subpath, and 13 AI `/tools`.
- Added Enterprise Document Intelligence & Compliance: `@zealakit/pdf/diff` (`diffPdfs`), `optimizePdf`, `@zealakit/pdf/sign` (`signPdfCryptographic`, `verifyPdfSignatures` PAdES-B-B/B-T via WebCrypto), `embedOcrTextLayer`, `getLayers` (`/OCG`), `validatePdfArchival`/`convertToPdfA` (`PDF/A-2b`), `./diff` & `./layers` UI adapters, and 18 AI `/tools`.
