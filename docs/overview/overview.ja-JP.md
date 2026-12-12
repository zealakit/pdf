# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

**ブラウザ、Node.js (`>=20`)、Bun、Edge ランタイム、AI Agents** 向けの高速・依存関係ゼロの Rust/WebAssembly PDF ツールキット。**React、Vue 3、Svelte 5、Vanilla DOM** 向けのヘッドレス UI アダプターも提供します。

ステータス: **`1.0.0-beta.3` — ベータ版プレリリース；`1.0.0` までは API が変更される可能性があります。** ライセンス: MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf` はランタイム依存関係ゼロのデュアル Wasm PDF エンジン（`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`）です。4 つの UI アダプター（`@zealakit/pdf-react`、`@zealakit/pdf-vue`、`@zealakit/pdf-svelte`、`@zealakit/pdf-vanilla`）は閲覧専用のヘッドレスプリミティブ（`asChild`、デフォルト CSS なし）を提供し、対話的な編集コントロールは `@zealakit/pdf` を用いてアプリ側で実装します。

---

## Why `@zealakit/pdf`?

- **ランタイム依存関係ゼロ:** コアパッケージ `@zealakit/pdf` は `"dependencies": {}` を維持し、ブラウザの DOM グローバルにアクセスしないため、Node.js、Bun、Cloudflare Workers、ブラウザで同一に動作します。
- **デュアル Wasm による Tree-shaking:** 解析・抽出・生成・署名は `pdf_core_wasm.wasm`（gzip 約 `576 KiB`）に配置され、ピクセル描画は `@zealakit/pdf/render`（`pdf_render_wasm.wasm`）に分離されているため、テキスト処理や AI アプリはラスタライザーを読み込みません。
- **閲覧専用ヘッドレス UI アダプター:** `@zealakit/pdf-react`、`@zealakit/pdf-vue`、`@zealakit/pdf-svelte`、`@zealakit/pdf-vanilla` は共通の 9 つのサブパス（`asChild`、デフォルト CSS なし）を提供し、カスタム編集 UI はアプリ側に委ねます。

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

| インポートパス | 機能 | 主なエクスポート |
| --- | --- | --- |
| `@zealakit/pdf` | 読み込み、検査、抽出、分割/結合、フォーム、編集、生成、最適化、OCR、OCG レイヤー、PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | 純 Rust 製 `tiny-skia` ページラスタライザー（`png`, `jpeg`, `webp`, `raw-rgba`）；カスタムアダプター未登録時は呼び出しスレッドで実行 | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | XSS サニタイズ付き双方向 HTML/CSS/DOM <-> PDF 変換 | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | RAG 対応双方向 GFM Markdown <-> PDF 変換 | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | 安全なサブセットの双方向 LaTeX <-> PDF 変換 | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | PDF リビジョン間の単語・表・メタデータ差分比較 | `diffPdfs` |
| `@zealakit/pdf/sign` | PAdES-B-B / B-T / B-LT / B-LTA 電子署名と検証 | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | 対話的編集向けの Undo/Redo 履歴付きセッション | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** 個の AI ツールスキーマとエグゼキューター（OpenAI, Anthropic, Gemini, MCP） | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | ブラウザ Web Worker / Node `worker_threads` ディスパッチャー（`worker: "auto"` は `Worker` 利用時に起動し `initPdfWasm` ソースを伝播） | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

すべての UI パッケージ（[`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md)、[`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ja-JP.md)、[`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ja-JP.md)、[`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ja-JP.md)）は、`PdfViewport` のスクロール仮想化、動的 `pageCount` 更新、`PdfPage` の `data-active`、`asChild` 領域バインディングを備えた同じ 9 つの閲覧専用サブパスを提供します。

- `.`（ルートビューアー：`PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`）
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

すべてのコアおよびサブパスのエラーは、構造化された `code`、`domain`、`recoverable`、`details` を持つ `PdfError` インスタンスです。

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

- **リソース制限:** 信頼できないファイルを制限するには、`openPdf` / `renderPage` に `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` を渡します。
- **SSRF 保護:** HTML/LaTeX のリモートアセット URL、TSA エンドポイント、AIA 参照は、ループバック、RFC 1918 プライベートアドレス、リンクローカルアドレスを自動的に拒否します。
- **キャンセル:** 任意の非同期 API に `signal: abortController.signal` を渡すと、キュー待ちまたは実行中の処理をキャンセルできます（`PDF1005_ABORTED`）。

---

## 6. Contributing & Local Verification

`pdf/` リポジトリ内で実行します：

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
