# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

高性能、零外部运行时依赖的 Rust/WebAssembly PDF 工具集，原生支持 **浏览器、Node.js (`>=20`)、Bun、Edge** 与 **AI Agents**，并提供面向 **React、Vue 3、Svelte 5 和 Vanilla DOM** 的无样式只读 UI 适配器。

状态：**`1.0.0-beta.2` — beta 预发布版本；API 在 `1.0.0` 之前可能会变更。** 许可证：MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf` 是一个零运行时依赖的双 Wasm PDF 引擎（`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`）。四个 UI 适配器（`@zealakit/pdf-react`、`@zealakit/pdf-vue`、`@zealakit/pdf-svelte`、`@zealakit/pdf-vanilla`）提供只读无头原语（`asChild`，零默认 CSS）；交互式编辑控件应基于 `@zealakit/pdf` 在应用层实现。

---

## Why `@zealakit/pdf`?

- **零外部运行时依赖：** 核心包 `@zealakit/pdf` 保持 `"dependencies": {}`，且不依赖任何 DOM 全局变量，可在 Node.js、Bun、Edge Workers 和浏览器中一致运行。
- **双 Wasm 极致 Tree-Shaking：** 解析、提取、生成和签名位于 `pdf_core_wasm.wasm`（gzip 后约 `576 KiB`），像素栅格化独立于 `@zealakit/pdf/render`（`pdf_render_wasm.wasm`），纯文本和 AI 应用无需加载渲染器。
- **只读无头 UI 适配器：** `@zealakit/pdf-react`、`@zealakit/pdf-vue`、`@zealakit/pdf-svelte` 和 `@zealakit/pdf-vanilla` 统一提供 9 个只读子路径（`asChild`，零默认样式），交互编辑控件由业务层基于 `@zealakit/pdf` 自主构建。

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

| 导入路径 | 功能说明 | 主要导出 |
| --- | --- | --- |
| `@zealakit/pdf` | 打开、检查、提取、拆分/合并、表单、编辑、生成、压缩、OCR、OCG 图层、PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | 纯 Rust `tiny-skia` 光栅化渲染器（`png`, `jpeg`, `webp`, `raw-rgba`）；默认在调用线程执行，除非注册自定义适配器 | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | 双向 HTML/CSS/DOM <-> PDF 转换（内置 XSS 过滤） | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | 面向 AI/RAG 的 GFM Markdown <-> PDF 双向转换 | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | 安全子集 LaTeX <-> PDF 双向转换 | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | 跨版本 PDF 文本、表格与元数据比对 | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA 数字签名与验签 | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | 支持撤销/重做（Undo/Redo）的会话历史管理 | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** 个 AI 工具 Schema 与执行器（OpenAI, Anthropic, Gemini, MCP） | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | 浏览器 Web Worker 与 Node `worker_threads` 调度入口（`worker: "auto"` 在 `Worker` 可用时启动 Worker 并同步 `initPdfWasm` 来源） | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

[`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md)、[`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.zh-CN.md)、[`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.zh-CN.md) 与 [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.zh-CN.md) 统一提供以下 9 个只读子路径，并完整支持虚拟滚动（`PdfViewport`）、动态 `pageCount` 更新、`PdfPage` 的 `data-active` 属性与 `asChild` 区域绑定：

- `.`（主阅读器：`PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`）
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

所有核心及子路径异常均为 `PdfError`，包含 `code`、`domain`、`recoverable` 与 `details`：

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

- **资源限制：** 向 `openPdf` / `renderPage` 传入 `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` 即可防护畸形/炸弹 PDF。
- **SSRF 防护：** HTML/LaTeX 远端资源、TSA 时间戳与 AIA 证书链抓取均会自动拦截回环地址、RFC 1918 内网与链路本地地址。
- **请求取消：** 任意异步接口均支持 `signal: abortController.signal`（中止时抛出 `PDF1005_ABORTED`）。

---

## 6. Contributing & Local Verification

在 `pdf/` 目录下运行：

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
