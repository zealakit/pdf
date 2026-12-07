# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
高性能、零外部运行时依赖的 Rust/WebAssembly PDF 工具集，原生支持 **浏览器、Node.js (`>=20`)、Bun、Edge** 与 **AI Agents**，并提供面向 **React、Vue 3、Svelte 5 和 Vanilla DOM** 的无样式只读 UI 适配器。

- **版本：** `1.0.0-beta.2`
- **许可证：** MIT (`nqhed - Huy Ed. Nguyen`)
- **语言：** [English](./README.md) | [Tiếng Việt](./README_VI.md) | 中文

---

## 为什么选择 `@zealakit/pdf`？

- **零外部运行时依赖：** 核心包 `@zealakit/pdf` 保持 `"dependencies": {}`，且不依赖任何 DOM 全局变量，可在 Node.js、Bun、Edge Workers 和浏览器中一致运行。
- **双 Wasm 极致 Tree-Shaking：** 解析、提取、生成和签名位于 `pdf_core_wasm.wasm`（gzip 后约 `576 KiB`），像素栅格化独立于 `@zealakit/pdf/render`（`pdf_render_wasm.wasm`），纯文本和 AI 应用无需加载渲染器。
- **只读无头 UI 适配器：** `@zealakit/pdf-react`、`@zealakit/pdf-vue`、`@zealakit/pdf-svelte` 和 `@zealakit/pdf-vanilla` 统一提供 9 个只读子路径（`asChild`，零默认样式），交互编辑控件由业务层基于 `@zealakit/pdf` 自主构建。

---

## 1. 安装

```bash
# 核心 PDF 引擎（必需）
pnpm add @zealakit/pdf

# 可选：按框架安装只读 UI 适配器
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

---

## 2. 5 分钟快速上手

### 打开并提取文本 / 表格

```ts
import { openPdf, extractText, extractTables } from "@zealakit/pdf";
import { readFile } from "node:fs/promises";

const bytes = await readFile("invoice.pdf");
const doc = await openPdf(bytes);

try {
  console.log("页数:", doc.pageCount);

  const text = await extractText(doc, { startPage: 0, endPage: 1 });
  console.log(text.fullText);

  const tables = await extractTables(doc);
  console.log("识别表格数:", tables.tables.length);
} finally {
  // 请务必调用 dispose() 释放 Wasm 内存句柄
  await doc.dispose();
}
```

### 生成矢量 PDF

```ts
import { generatePdf } from "@zealakit/pdf";
import { writeFile } from "node:fs/promises";

const pdfBytes = await generatePdf({
  title: "月度报告",
  pageSize: "A4",
  headerText: "内部文档 — 第 {{page}} / {{totalPages}} 页",
  blocks: [
    { kind: "heading", level: 1, text: "Q4 总结" },
    { kind: "paragraph", text: "基于 Rust/Wasm 本地生成，零外部工具依赖。" },
    {
      kind: "table",
      headers: ["项目", "金额"],
      rows: [
        ["软件授权", "$1,200"],
        ["技术支持", "$400"],
      ],
    },
  ],
});

await writeFile("report.pdf", pdfBytes);
```

### 将页面渲染为 PNG 图片

```ts
import { renderPage } from "@zealakit/pdf/render";

const img = await renderPage(pdfBytes, 0, { format: "png", scale: 1.5 });
if (img.format === "png") {
  console.log(`渲染完成 ${img.widthPx}x${img.heightPx} (${img.data.byteLength} 字节)`);
}
```

---

## 3. 子路径架构

### 核心子路径 (`@zealakit/pdf/*`)

| 导入路径 | 功能说明 | 主要导出 |
| --- | --- | --- |
| `@zealakit/pdf` | 打开、检查、提取、拆分/合并、表单、编辑、生成、压缩、OCR、OCG 图层、PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | 纯 Rust `tiny-skia` 光栅化渲染器（`png`, `jpeg`, `webp`, `raw-rgba`） | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | 双向 HTML/CSS/DOM <-> PDF 转换（内置 XSS 过滤） | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | 面向 AI/RAG 的 GFM Markdown <-> PDF 双向转换 | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | 安全子集 LaTeX <-> PDF 双向转换 | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | 跨版本 PDF 文本、表格与元数据比对 | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA 数字签名与验签 | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | 支持撤销/重做（Undo/Redo）的会话历史管理 | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** 个 AI 工具 Schema 与执行器（OpenAI, Anthropic, Gemini, MCP） | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | 浏览器 Web Worker 与 Node `worker_threads` 调度入口 | `dispatchWorkerOp` |

### 4 个只读 UI 适配器（每个包含 9 个子路径）

[`pdf-react`](./packages/pdf-react/README_CN.md)、[`pdf-vue`](./packages/pdf-vue/README_CN.md)、[`pdf-svelte`](./packages/pdf-svelte/README_CN.md) 与 [`pdf-vanilla`](./packages/pdf-vanilla/README_CN.md) 统一提供以下 9 个只读子路径：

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

## 4. 常见场景示例

### 往返编辑与签名安全增量保存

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
        contents: "请复核第 2 节",
      },
    ],
  });
} finally {
  await doc.dispose();
}
```

### 双向 HTML、Markdown 与 LaTeX 转换

```ts
import { convertHtmlToPdf, convertPdfToHtml } from "@zealakit/pdf/html";
import { convertPdfToMarkdown, convertMarkdownToPdf } from "@zealakit/pdf/markdown";
import { convertLatexToPdf, convertPdfToLatex } from "@zealakit/pdf/latex";

const fromHtml = await convertHtmlToPdf("<h1>账单</h1><p>总计：$99</p>");
const backToHtml = await convertPdfToHtml(fromHtml, { mode: "semantic" });

const fromMd = await convertMarkdownToPdf("# 笔记\n\n- **快速** 本地转换");
const backToMd = await convertPdfToMarkdown(fromMd, { includeFrontmatter: true });

const fromTex = await convertLatexToPdf(String.raw`\documentclass{article}\begin{document}\section{你好}世界\end{document}`);
const backToTex = await convertPdfToLatex(fromTex);
```

### PAdES 数字签名与 `PDF/A-2b` 合规归档

```ts
import { convertToPdfA } from "@zealakit/pdf";
import { createWebCryptoSigner, signPdfCryptographic, verifyPdfSignatures } from "@zealakit/pdf/sign";

const { pdfBytes: archivalPdf, report } = await convertToPdfA(pdfBytes, { profile: "PDF/A-2b" });
console.log("PDF/A-2b 合规:", report.compliant);

const signer = createWebCryptoSigner(privateKey, [leafCertDer]);
const signedPdf = await signPdfCryptographic(archivalPdf, {
  signer,
  padesLevel: "B-B",
  reason: "已批准",
});
const verify = await verifyPdfSignatures(signedPdf, { trustedRootsDer: [rootCertDer] });
console.log("签名全部有效:", verify.allValid);
```

### AI Agent 工具集成（22 个工具）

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

## 5. 错误处理与安全边界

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

## 6. 本地开发与验证

在 `pdf/` 目录下运行：

```bash
cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path Cargo.toml --workspace
pnpm check
pnpm bench
pnpm readme:check

# 发布前打包校验（npm 与 Cargo crates）
pnpm release:check
pnpm publish:check

# 手动发布到 crates.io 与 npm（需先执行 cargo login 与 npm login）
pnpm cargo:publish:all   # 按依赖顺序发布：zealakit-pdf-common -> zealakit-pdf-core -> zealakit-pdf-render -> zealakit-pdf
pnpm npm:publish:all     # 发布 @zealakit/pdf 及 4 个 UI 适配器包
```

### 在 Rust 中直接使用 (`crates.io`)

```bash
cargo add zealakit-pdf
# 或仅使用核心（不包含 tiny-skia 光栅化渲染器）：
cargo add zealakit-pdf --no-default-features --features core
```
