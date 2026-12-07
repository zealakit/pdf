# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Bộ công cụ PDF viết bằng Rust/WebAssembly hiệu năng cao, không phụ thuộc runtime ngoài — chạy đồng nhất trên **Trình duyệt, Node.js (`>=20`), Bun, Edge** và **AI Agents**, đi kèm 4 bộ UI adapter không kèm style cho **React, Vue 3, Svelte 5 và Vanilla DOM**.

- **Phiên bản:** `1.0.0-beta.2`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

---

## Tại sao chọn `@zealakit/pdf`?

- **Không phụ thuộc thư viện ngoài:** Package lõi `@zealakit/pdf` có `"dependencies": {}` và không dùng DOM global (`window`/`document`), chạy giống hệt nhau trên Node.js, Bun, Edge Workers và Browser.
- **Tách đôi file Wasm (Tree-shaking chuẩn):** Phân tích, trích xuất, tạo PDF và ký số nằm trong `pdf_core_wasm.wasm` (`~576 KiB` gzip). Bộ render ảnh nằm riêng ở `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), giúp app xử lý text/AI không phải tải phần render ảnh.
- **UI Adapter chỉ-xem (View-Only):** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` và `@zealakit/pdf-vanilla` dùng chung 9 subpath (`asChild`, không CSS mặc định); các nút/công cụ chỉnh sửa do ứng dụng tự xây bằng `@zealakit/pdf`.

---

## 1. Cài đặt

```bash
# Thư viện lõi (bắt buộc)
pnpm add @zealakit/pdf

# Tuỳ chọn: chọn UI adapter chỉ-xem theo framework của bạn
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

---

## 2. Hướng dẫn nhanh trong 5 phút

### Đọc file & Trích xuất văn bản / bảng

```ts
import { openPdf, extractText, extractTables } from "@zealakit/pdf";
import { readFile } from "node:fs/promises";

const bytes = await readFile("invoice.pdf");
const doc = await openPdf(bytes);

try {
  console.log("Số trang:", doc.pageCount);

  const text = await extractText(doc, { startPage: 0, endPage: 1 });
  console.log(text.fullText);

  const tables = await extractTables(doc);
  console.log("Số bảng tìm được:", tables.tables.length);
} finally {
  // Luôn gọi dispose() để giải phóng bộ nhớ Wasm
  await doc.dispose();
}
```

### Tạo PDF vector mới

```ts
import { generatePdf } from "@zealakit/pdf";
import { writeFile } from "node:fs/promises";

const pdfBytes = await generatePdf({
  title: "Báo cáo tháng",
  pageSize: "A4",
  headerText: "Nội bộ — Trang {{page}} / {{totalPages}}",
  blocks: [
    { kind: "heading", level: 1, text: "Tổng kết Quý 4" },
    { kind: "paragraph", text: "Tạo trực tiếp bằng Rust/Wasm, hỗ trợ Unicode & Tiếng Việt." },
    {
      kind: "table",
      headers: ["Hạng mục", "Chi phí"],
      rows: [
        ["Bản quyền", "$1,200"],
        ["Hỗ trợ", "$400"],
      ],
    },
  ],
});

await writeFile("report.pdf", pdfBytes);
```

### Render trang PDF ra ảnh PNG

```ts
import { renderPage } from "@zealakit/pdf/render";

const img = await renderPage(pdfBytes, 0, { format: "png", scale: 1.5 });
if (img.format === "png") {
  console.log(`Đã render ${img.widthPx}x${img.heightPx} (${img.data.byteLength} bytes)`);
}
```

---

## 3. Kiến trúc Subpath

### Các Subpath lõi (`@zealakit/pdf/*`)

| Đường dẫn import | Chức năng | API tiêu biểu |
| --- | --- | --- |
| `@zealakit/pdf` | Mở, kiểm tra, trích xuất, cắt/ghép, điền form, chỉnh sửa, tạo PDF, nén, OCR, OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Bộ render thuần Rust `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Chuyển đổi HTML/CSS/DOM <-> PDF hai chiều (lọc XSS) | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Chuyển đổi GFM Markdown <-> PDF cho AI/RAG | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Chuyển đổi LaTeX an toàn <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | So sánh chữ, bảng và metadata giữa 2 phiên bản PDF | `diffPdfs` |
| `@zealakit/pdf/sign` | Ký số & xác thực PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Phiên làm việc hỗ trợ Undo/Redo (`createPdfSession`) | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** AI tool schema & executor (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Worker cho Browser & Node `worker_threads` | `dispatchWorkerOp` |

### 4 UI Adapter chỉ-xem (Mỗi package gồm 9 Subpath)

Cả 4 package ([`pdf-react`](./packages/pdf-react/README_VI.md), [`pdf-vue`](./packages/pdf-vue/README_VI.md), [`pdf-svelte`](./packages/pdf-svelte/README_VI.md), [`pdf-vanilla`](./packages/pdf-vanilla/README_VI.md)) đều cung cấp 9 subpath giống nhau:

- `.` (Khung xem chính: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
- `./outline` (`PdfOutline`)
- `./thumbnails` (`PdfThumbnails`)
- `./search` (`PdfSearchBar`)
- `./forms` (`PdfFormLayer`)
- `./annotate` (`PdfAnnotationLayer`)
- `./sign` (`PdfSignatureLayer`)
- `./diff` (`PdfDiffOverlay`)
- `./layers` (`PdfLayerList`)

---

## 4. Ví dụ các tác vụ phổ biến

### Chỉnh sửa khứ hồi & Lưu tăng dần an toàn chữ ký

```ts
const doc = await openPdf(existingBytes);
try {
  const edited = await doc.applyEditsAndExport({
    saveMode: "auto", // "auto" | "incremental" | "rewrite"
    metadata: { author: "Minh Anh" },
    annotations: [
      {
        id: "note-1",
        pageIndex: 0,
        kind: "text",
        rectPt: { x: 72, y: 700, width: 24, height: 24 },
        contents: "Kiểm tra lại mục 2",
      },
    ],
  });
} finally {
  await doc.dispose();
}
```

### Chuyển đổi HTML, Markdown & LaTeX hai chiều

```ts
import { convertHtmlToPdf, convertPdfToHtml } from "@zealakit/pdf/html";
import { convertPdfToMarkdown, convertMarkdownToPdf } from "@zealakit/pdf/markdown";
import { convertLatexToPdf, convertPdfToLatex } from "@zealakit/pdf/latex";

const fromHtml = await convertHtmlToPdf("<h1>Hoá đơn</h1><p>Tổng: 99$</p>");
const backToHtml = await convertPdfToHtml(fromHtml, { mode: "semantic" });

const fromMd = await convertMarkdownToPdf("# Ghi chú\n\n- **Nhanh** và bảo mật");
const backToMd = await convertPdfToMarkdown(fromMd, { includeFrontmatter: true });

const fromTex = await convertLatexToPdf(String.raw`\documentclass{article}\begin{document}\section{Xin chào}Thế giới\end{document}`);
const backToTex = await convertPdfToLatex(fromTex);
```

### Ký số PAdES & Chuẩn lưu trữ `PDF/A-2b`

```ts
import { convertToPdfA } from "@zealakit/pdf";
import { createWebCryptoSigner, signPdfCryptographic, verifyPdfSignatures } from "@zealakit/pdf/sign";

const { pdfBytes: archivalPdf, report } = await convertToPdfA(pdfBytes, { profile: "PDF/A-2b" });
console.log("Đạt chuẩn PDF/A-2b:", report.compliant);

const signer = createWebCryptoSigner(privateKey, [leafCertDer]);
const signedPdf = await signPdfCryptographic(archivalPdf, {
  signer,
  padesLevel: "B-B",
  reason: "Đã phê duyệt",
});
const verify = await verifyPdfSignatures(signedPdf, { trustedRootsDer: [rootCertDer] });
console.log("Chữ ký hợp lệ:", verify.allValid);
```

### Tích hợp AI Agent (22 Tools)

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

## 5. Xử lý lỗi & Giới hạn an toàn

Mọi lỗi đều là `PdfError` có `code`, `domain`, `recoverable` và `details`:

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

- **Giới hạn tài nguyên:** Truyền `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` vào `openPdf` / `renderPage` để chặn file độc hại.
- **Chống SSRF:** Các đường dẫn tải ảnh/TSA/AIA tự động chặn localhost, dải IP nội bộ RFC 1918 và link-local.
- **Huỷ tác vụ:** Truyền `signal: abortController.signal` vào bất kỳ hàm async nào để huỷ ngay (`PDF1005_ABORTED`).

---

## 6. Kiểm thử & Phát triển

Chạy bên trong thư mục `pdf/`:

```bash
cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path Cargo.toml --workspace
pnpm check
pnpm bench
pnpm readme:check

# Kiểm tra đóng gói npm & Cargo crate trước khi publish
pnpm release:check
pnpm publish:check

# Publish thủ công lên crates.io & npm (sau khi cargo login & npm login)
pnpm cargo:publish:all   # publish theo thứ tự: zealakit-pdf-common -> zealakit-pdf-core -> zealakit-pdf-render -> zealakit-pdf
pnpm npm:publish:all     # publish @zealakit/pdf và 4 package UI adapter
```

### Dùng trực tiếp trong Rust (`crates.io`)

```bash
cargo add zealakit-pdf
# Hoặc chỉ dùng lõi (không kèm bộ render ảnh tiny-skia):
cargo add zealakit-pdf --no-default-features --features core
```
