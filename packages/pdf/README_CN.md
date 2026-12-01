# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
零外部运行时依赖的 Rust/Wasm PDF 核心库，支持解析、文本/表格提取、往返编辑、表单填充、智能分页生成、PAdES 签名、PDF/A-2b 转换、页面渲染及 22 个 AI `/tools`，适用于浏览器、Node.js（`>=20`）、Bun 与 Edge。

- **版本：** `1.0.0-beta.1`
- **许可证：** MIT (`nqhed - Huy Ed. Nguyen`)
- **语言：** [English](./README.md) | [Tiếng Việt](./README_VI.md) | 中文

## 安装

```bash
pnpm add @zealakit/pdf
```

## 子路径说明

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

## 新手示例

```ts
import { openPdf, extractText, generatePdf } from "@zealakit/pdf";
import { renderPage } from "@zealakit/pdf/render";

const pdfBytes = await generatePdf({
  title: "Hello PDF",
  blocks: [{ kind: "heading", level: 1, text: "欢迎使用 @zealakit/pdf" }],
});

const doc = await openPdf(pdfBytes);
try {
  const { fullText } = await extractText(doc);
  console.log(fullText);
  const png = await renderPage(doc, 0, { format: "png", scale: 1.5 });
  console.log("PNG 尺寸:", png.widthPx, "x", png.heightPx);
} finally {
  await doc.dispose();
}
```
