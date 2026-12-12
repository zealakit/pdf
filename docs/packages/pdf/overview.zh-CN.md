# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

零外部运行时依赖的 Rust/Wasm PDF 核心库，支持解析、文本/表格提取、往返编辑、表单填充、智能分页生成、PAdES 签名、PDF/A-2b 转换、页面渲染及 22 个 AI `/tools`，适用于浏览器、Node.js（`>=20`）、Bun 与 Edge。

状态：**`1.0.0-beta.3` — beta 预发布版本；API 在 `1.0.0` 之前可能会变更。** 许可证：MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf` 保持 `"dependencies": {}` 且不依赖任何浏览器 DOM 全局变量，同时将 `tiny-skia` 光栅化器隔离在 `@zealakit/pdf/render` 中，使纯文本和 AI 应用无需下载 `pdf_render_wasm.wasm`。

## Installation

```bash
pnpm add @zealakit/pdf
```

## Subpaths

| 子路径 | 功能 | 主要导出 |
| --- | --- | --- |
| `@zealakit/pdf` | 打开、解密、提取、合并/拆分、表单、生成、OCR、OCG、PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | 纯 Rust `tiny-skia` 光栅化渲染器（`png`, `jpeg`, `webp`, `raw-rgba`） | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | 双向 HTML/CSS/DOM <-> PDF | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | 双向 GFM Markdown <-> PDF | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | 安全子集 LaTeX <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | 文本、表格与元数据比对 | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA 签验 | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | 撤销/重做状态会话 | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** 个 AI 工具 Schema 与执行器 | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | 浏览器 / Node Worker 调度器 | `dispatchWorkerOp` |

## Beginner Example

```ts
import { openPdf, extractText, generatePdf } from "@zealakit/pdf";
import { renderPage } from "@zealakit/pdf/render";

const pdfBytes = await generatePdf({
  title: "Hello PDF",
  blocks: [{ kind: "heading", level: 1, text: "Welcome to @zealakit/pdf" }],
});

const doc = await openPdf(pdfBytes);
try {
  const { fullText } = await extractText(doc);
  console.log(fullText);
  const png = await renderPage(doc, 0, { format: "png", scale: 1.5 });
  console.log("Rendered PNG:", png.widthPx, "x", png.heightPx);
} finally {
  await doc.dispose();
}
```
