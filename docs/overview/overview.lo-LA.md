# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

ຊຸດເຄື່ອງມື PDF Rust/WebAssembly ຄວາມໄວສູງທີ່ບໍ່ມີການເພິ່ງພາອາໄສພາຍນອກ ສຳລັບ **Browsers, Node.js (`>=20`), Bun, Edge runtimes ແລະ AI Agents** — ພ້ອມອະແດັບເຕີ UI headless ທາງເລືອກສຳລັບ **React, Vue 3, Svelte 5 ແລະ Vanilla DOM**.

ສະຖານະ: **`1.0.0-beta.3` — ລຸ້ນທົດສອບ beta; API ອາດຈະປ່ຽນແປງຈົນກວ່າຈະເຖິງ `1.0.0`.** ໃບອະນຸຍາດ: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` ແມ່ນເຄື່ອງຈັກ PDF ແບບ dual-Wasm (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) ທີ່ບໍ່ມີ dependencies ໃນ runtime. ອະແດັບເຕີ UI ທັງ 4 (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) ໃຫ້ primitives headless ສຳລັບເບິ່ງຢ່າງດຽວ (`asChild`, ບໍ່ມີ CSS ເລີ່ມຕົ້ນ); ປຸ່ມ ແລະ ເຄື່ອງມືແກ້ໄຂແມ່ນສ້າງໃນແອັບຂອງທ່ານໂດຍໃຊ້ `@zealakit/pdf`.

---

## Why `@zealakit/pdf`?

- **ບໍ່ມີ dependencies ໃນ runtime:** ແພັກເກັດຫຼັກ `@zealakit/pdf` ມີ `"dependencies": {}` ແລະ ບໍ່ແຕະຕ້ອງ DOM globals ຂອງບຣາວເຊີ, ດັ່ງນັ້ນຈຶ່ງເຮັດວຽກຄືກັນໃນ Node.js, Bun, Cloudflare Workers ແລະ Browsers.
- **Dual-Wasm tree-shaking:** ການວິເຄາະ, ດຶງຂໍ້ມູນ, ສ້າງ ແລະ ເຊັນຢູ່ໃນ `pdf_core_wasm.wasm` (`~576 KiB` gzipped). ການ render ພາບແຍກຢູ່ໃນ `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), ດັ່ງນັ້ນແອັບຂໍ້ຄວາມ/AI ຈຶ່ງບໍ່ຕ້ອງດາວໂຫຼດ rasterizer.
- **ອະແດັບເຕີ UI headless ສຳລັບເບິ່ງຢ່າງດຽວ:** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` ແລະ `@zealakit/pdf-vanilla` ໃຊ້ 9 subpaths ຮ່ວມກັນ (`asChild`, ບໍ່ມີ CSS ເລີ່ມຕົ້ນ) ໂດຍປ່ອຍໃຫ້ການຄວບຄຸມການແກ້ໄຂຢູ່ໃນແອັບຂອງທ່ານ.

---

## 1. Installation

```bash
# Core PDF engine (required)
pnpm add @zealakit/pdf

# Optional: pick a view-only UI adapter for your framework
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

---

## 2. 5-Minute Quickstart

### Read & Extract Text / Tables

```ts
import { openPdf, extractText, extractTables } from "@zealakit/pdf";
import { readFile } from "node:fs/promises";

const bytes = await readFile("invoice.pdf");
const doc = await openPdf(bytes);

try {
  console.log("Pages:", doc.pageCount);

  const text = await extractText(doc, { startPage: 0, endPage: 1 });
  console.log(text.fullText);

  const tables = await extractTables(doc);
  console.log("Detected tables:", tables.tables.length);
} finally {
  // Always dispose handles to free Wasm memory
  await doc.dispose();
}
```

### Generate a Vector PDF

```ts
import { generatePdf } from "@zealakit/pdf";
import { writeFile } from "node:fs/promises";

const pdfBytes = await generatePdf({
  title: "Monthly Report",
  pageSize: "A4",
  headerText: "Confidential — {{page}} / {{totalPages}}",
  blocks: [
    { kind: "heading", level: 1, text: "Q4 Summary" },
    { kind: "paragraph", text: "Generated locally in Rust/Wasm with zero external tools." },
    {
      kind: "table",
      headers: ["Item", "Amount"],
      rows: [
        ["Licenses", "$1,200"],
        ["Support", "$400"],
      ],
    },
  ],
});

await writeFile("report.pdf", pdfBytes);
```

### Render a Page to PNG

```ts
import { renderPage } from "@zealakit/pdf/render";

const img = await renderPage(pdfBytes, 0, { format: "png", scale: 1.5 });
if (img.format === "png") {
  console.log(`Rendered ${img.widthPx}x${img.heightPx} (${img.data.byteLength} bytes)`);
}
```

---

## 3. Package & Subpath Architecture

### Core Subpaths (`@zealakit/pdf/*`)

| ເສັ້ນທາງ Import | ໜ້າທີ່ | ການສົ່ງອອກຫຼັກ |
| --- | --- | --- |
| `@zealakit/pdf` | ເປີດ, ກວດສອບ, ດຶງຂໍ້ມູນ, ແຍກ/ລວມ, ຟອມ, ແກ້ໄຂ, ສ້າງ, ປັບປຸງ, OCR, ຊັ້ນ OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | ຕົວ render ໜ້າ Rust ແທ້ `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`); ເຮັດວຽກໃນ thread ຜູ້ເອີ້ນເວັ້ນເສຍແຕ່ຈະລົງທະບຽນ adapter ພິເສດ | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | ການແປງ HTML/CSS/DOM <-> PDF ສອງທິດທາງພ້ອມການກັ່ນຕອງ XSS | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | ການແປງ GFM Markdown <-> PDF ສອງທິດທາງພ້ອມໃຊ້ສຳລັບ RAG | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | ການແປງຊຸດຍ່ອຍທີ່ປອດໄພ LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | ການປຽບທຽບຄຳສັບ, ຕາຕະລາງ ແລະ metadata ລະຫວ່າງເວີຊັນ PDF | `diffPdfs` |
| `@zealakit/pdf/sign` | ລາຍເຊັນດິຈິຕອລ ແລະ ການຢັ້ງຢືນ PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | ປະຫວັດ Undo/Redo ແບບມີສະຖານະສຳລັບຂັ້ນຕອນການແກ້ໄຂແບບໂຕ້ຕອບ | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** AI tool schemas & executor (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | ຕົວຈັດການ Web Worker & Node `worker_threads` (`worker: "auto"` ເປີດ Worker ເມື່ອມີ `Worker` ແລະ ສົ່ງຕໍ່ແຫຼ່ງ `initPdfWasm`) | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

ແພັກເກັດ UI ທຸກຕົວ ([`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md), [`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.lo-LA.md), [`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.lo-LA.md), [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.lo-LA.md)) ແບ່ງປັນ 9 subpaths ສຳລັບເບິ່ງຢ່າງດຽວຄືກັນ ພ້ອມຄວາມສາມາດຄົບຖ້ວນສຳລັບ scroll virtualization (`PdfViewport`), ການອັບເດດ `pageCount` ແບບໄດນາມິກ, `data-active` ໃນ `PdfPage` ແລະ ການຜູກມັດພື້ນທີ່ `asChild`:

- `.` (ຕົວເບິ່ງຫຼັກ: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
- `./outline` (`PdfOutline`)
- `./thumbnails` (`PdfThumbnails`)
- `./search` (`PdfSearchBar`)
- `./forms` (`PdfFormLayer`)
- `./annotate` (`PdfAnnotationLayer`)
- `./sign` (`PdfSignatureLayer`)
- `./diff` (`PdfDiffOverlay`)
- `./layers` (`PdfLayerList`)

---

## 4. Common Recipes

### Round-Trip Editing & Signature-Safe Save

```ts
const doc = await openPdf(existingBytes);
try {
  const edited = await doc.applyEditsAndExport({
    saveMode: "auto", // "auto" | "incremental" | "rewrite"
    metadata: { author: "Alice" },
    annotations: [
      {
        id: "note-1",
        pageIndex: 0,
        kind: "text",
        rectPt: { x: 72, y: 700, width: 24, height: 24 },
        contents: "Please review section 2",
      },
    ],
  });
} finally {
  await doc.dispose();
}
```

### Bidirectional HTML, Markdown & LaTeX

```ts
import { convertHtmlToPdf, convertPdfToHtml } from "@zealakit/pdf/html";
import { convertPdfToMarkdown, convertMarkdownToPdf } from "@zealakit/pdf/markdown";
import { convertLatexToPdf, convertPdfToLatex } from "@zealakit/pdf/latex";

const fromHtml = await convertHtmlToPdf("<h1>Invoice</h1><p>Total: $99</p>");
const backToHtml = await convertPdfToHtml(fromHtml, { mode: "semantic" });

const fromMd = await convertMarkdownToPdf("# Notes\n\n- **Fast** local PDF");
const backToMd = await convertPdfToMarkdown(fromMd, { includeFrontmatter: true });

const fromTex = await convertLatexToPdf(String.raw`\documentclass{article}\begin{document}\section{Hello}World\end{document}`);
const backToTex = await convertPdfToLatex(fromTex);
```

### PAdES Digital Signatures & `PDF/A-2b`

```ts
import { convertToPdfA, validatePdfArchival } from "@zealakit/pdf";
import { createWebCryptoSigner, signPdfCryptographic, verifyPdfSignatures } from "@zealakit/pdf/sign";

// Archive as PDF/A-2b (embeds XMP metadata, sRGB ICC v2.1 profile, trailer /ID)
const { pdfBytes: archivalPdf, report } = await convertToPdfA(pdfBytes, { profile: "PDF/A-2b" });
console.log("PDF/A-2b compliant:", report.compliant);

// Sign & verify with WebCrypto
const signer = createWebCryptoSigner(privateKey, [leafCertDer]);
const signedPdf = await signPdfCryptographic(archivalPdf, {
  signer,
  padesLevel: "B-B",
  reason: "Approved",
});
const verify = await verifyPdfSignatures(signedPdf, { trustedRootsDer: [rootCertDer] });
console.log("All signatures valid:", verify.allValid);
```

### AI Agent Integration (22 Tools)

```ts
import { createPdfToolExecutor, toGeminiTools, toOpenAiTools } from "@zealakit/pdf/tools";

const executor = createPdfToolExecutor(
  {
    getBytes: async (ref) => myStore.get(ref)!,
    putBytes: async (bytes) => myStore.save(bytes),
  },
  { maxPagesPerExtract: 25, maxInputBytes: 20_000_000 },
);

const openaiTools = toOpenAiTools();
const geminiTools = toGeminiTools();
const res = await executor("pdf_inspect", { documentId: "doc-1" });
```

---

## 5. Error Handling & Safety Limits

ຂໍ້ຜິດພາດຫຼັກ ແລະ subpath ທັງໝົດແມ່ນຕົວຢ່າງຂອງ `PdfError` ທີ່ມີ `code`, `domain`, `recoverable` ແລະ `details` ທີ່ມີໂຄງສ້າງ:

```ts
import { isPdfError } from "@zealakit/pdf";

try {
  await openPdf(corruptBytes);
} catch (err) {
  if (isPdfError(err)) {
    console.error(err.code, err.domain, err.message);
  }
}
```

- **ຂີດຈຳກັດຊັບພະຍາກອນ:** ສົ່ງ `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` ໄປຫາ `openPdf` / `renderPage` ເພື່ອຈຳກັດໄຟລ໌ທີ່ບໍ່ໜ້າເຊື່ອຖື.
- **ການປ້ອງກັນ SSRF:** URL ຊັບພະຍາກອນທາງໄກໃນ HTML/LaTeX, ຈຸດສິ້ນສຸດ TSA ແລະ ການຊອກຫາ AIA ຈະປະຕິເສດທີ່ຢູ່ loopback, ເຄືອຂ່າຍສ່ວນຕົວ RFC 1918 ແລະ link-local ໂດຍອັດຕະໂນມັດ.
- **ການຍົກເລີກ:** ສົ່ງ `signal: abortController.signal` ໄປຫາ API ແບບ async ໃດກໍໄດ້ເພື່ອຍົກເລີກວຽກທີ່ລໍຖ້າ ຫຼື ກຳລັງເຮັດວຽກ (`PDF1005_ABORTED`).

---

## 6. Contributing & Local Verification

ດຳເນີນການພາຍໃນ repository `pdf/`:

```bash
# Rust tests & clippy
cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path Cargo.toml --workspace

# Full TypeScript + Wasm + UI + security + size + tree-shaking check suite
pnpm check

# Quick performance benchmark & 9-locale README check
pnpm bench
pnpm readme:check

# Release, Cargo crates & npm publish checks
pnpm release:check
pnpm publish:check

# Manual publish (after cargo login & npm login)
pnpm cargo:publish:all   # publishes zealakit-pdf-common -> zealakit-pdf-core -> zealakit-pdf-render -> zealakit-pdf
pnpm npm:publish:all     # publishes @zealakit/pdf and all 4 UI adapter tarballs
```

### Rust Crates (`crates.io`)

```bash
cargo add zealakit-pdf
# Or core only (without the tiny-skia rasterizer):
cargo add zealakit-pdf --no-default-features --features core
```
