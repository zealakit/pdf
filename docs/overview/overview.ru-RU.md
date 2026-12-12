# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Быстрый инструментарий PDF на Rust/WebAssembly без внешних зависимостей для **браузеров, Node.js (`>=20`), Bun, Edge-сред и AI-агентов** — с опциональными headless UI-адаптерами для **React, Vue 3, Svelte 5 и Vanilla DOM**.

Статус: **`1.0.0-beta.3` — бета-версия; API может меняться до `1.0.0`.** Лицензия: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` — это двойной Wasm PDF-движок (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) без runtime-зависимостей. Четыре UI-адаптера (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) предоставляют headless-примитивы только для просмотра (`asChild`, без CSS по умолчанию); интерактивные элементы редактирования создаются в приложении с использованием `@zealakit/pdf`.

---

## Why `@zealakit/pdf`?

- **Без runtime-зависимостей:** базовый пакет `@zealakit/pdf` имеет `"dependencies": {}` и не обращается к глобальным объектам DOM браузера, поэтому работает одинаково в Node.js, Bun, Cloudflare Workers и браузерах.
- **Разделение на два Wasm-модуля:** парсинг, извлечение, генерация и подпись находятся в `pdf_core_wasm.wasm` (`~576 KiB` в gzip). Растеризация страниц вынесена в `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), поэтому текстовые и AI-приложения не загружают рендерер.
- **Headless UI-адаптеры только для просмотра:** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` и `@zealakit/pdf-vanilla` используют 9 общих подпутей (`asChild`, без CSS по умолчанию), оставляя элементы редактирования на стороне вашего приложения.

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

| Путь импорта | Назначение | Основные экспорты |
| --- | --- | --- |
| `@zealakit/pdf` | Открытие, инспекция, извлечение, разделение/слияние, формы, редактирование, генерация, оптимизация, OCR, слои OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Растеризатор страниц на чистом Rust `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`); выполняется в потоке вызова, если не зарегистрирован свой адаптер | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Двусторонняя конвертация HTML/CSS/DOM <-> PDF с очисткой XSS | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Двусторонняя конвертация GFM Markdown <-> PDF для RAG | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Двусторонняя конвертация безопасного подмножества LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Сравнение слов, таблиц и метаданных между ревизиями PDF | `diffPdfs` |
| `@zealakit/pdf/sign` | Цифровые подписи и проверка PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Сессия с историей Undo/Redo для интерактивного редактирования | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** схемы AI-инструментов и исполнитель (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Диспетчеры Web Worker (браузер) и Node `worker_threads` (`worker: "auto"` запускает Worker при наличии `Worker` и передает источники `initPdfWasm`) | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

Каждый UI-пакет ([`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md), [`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ru-RU.md), [`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ru-RU.md), [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ru-RU.md)) предоставляет одинаковые 9 подпутей только для просмотра с полной поддержкой виртуализации прокрутки (`PdfViewport`), динамического обновления `pageCount`, `data-active` на `PdfPage` и привязки областей `asChild`:

- `.` (Корневой просмотрщик: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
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

Все ошибки ядра и подпутей являются экземплярами `PdfError` со структурированными полями `code`, `domain`, `recoverable` и `details`:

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

- **Ограничения ресурсов:** передайте `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` в `openPdf` / `renderPage` для защиты от недоверенных файлов.
- **Защита от SSRF:** удаленные URL ресурсов в HTML/LaTeX, конечные точки TSA и запросы AIA автоматически отклоняют loopback, частные адреса RFC 1918 и link-local адреса.
- **Отмена операций:** передайте `signal: abortController.signal` в любой асинхронный API для отмены задачи в очереди или в процессе выполнения (`PDF1005_ABORTED`).

---

## 6. Contributing & Local Verification

Запускайте внутри репозитория `pdf/`:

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
