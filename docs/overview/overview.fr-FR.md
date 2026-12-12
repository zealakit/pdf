# @zealakit/pdf

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Une boîte à outils PDF rapide et sans dépendance en Rust/WebAssembly pour **navigateurs, Node.js (`>=20`), Bun, runtimes Edge et agents IA** — avec des adaptateurs UI headless optionnels pour **React, Vue 3, Svelte 5 et Vanilla DOM**.

Statut : **`1.0.0-beta.3` — pré-version bêta ; les API peuvent changer jusqu'à `1.0.0`.** Licence : MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf` est un moteur PDF double Wasm (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) sans aucune dépendance d'exécution. Les quatre adaptateurs UI (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) fournissent des primitives headless en lecture seule (`asChild`, sans CSS par défaut) ; les contrôles d'édition interactifs appartiennent à votre application via `@zealakit/pdf`.

---

## Why `@zealakit/pdf`?

- **Zéro dépendance d'exécution :** le paquet principal `@zealakit/pdf` conserve `"dependencies": {}` et n'accède jamais aux globales DOM du navigateur, fonctionnant à l'identique dans Node.js, Bun, Cloudflare Workers et les navigateurs.
- **Tree-shaking double Wasm :** l'analyse, l'extraction, la génération et la signature résident dans `pdf_core_wasm.wasm` (`~576 KiB` gzippé). La rastérisation de pixels est isolée dans `@zealakit/pdf/render` (`pdf_render_wasm.wasm`), évitant aux applications texte/IA de télécharger le moteur de rendu.
- **Adaptateurs UI headless en lecture seule :** `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte` et `@zealakit/pdf-vanilla` partagent 9 sous-chemins composables (`asChild`, sans CSS par défaut) tout en laissant les contrôles d'édition dans votre application.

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

| Chemin d'import | Rôle | Exports principaux |
| --- | --- | --- |
| `@zealakit/pdf` | Ouverture, inspection, extraction, fusion/découpe, formulaires, édition, génération, optimisation, OCR, calques OCG, PDF/A-2b | `openPdf`, `inspectPdf`, `extractText`, `extractTables`, `generatePdf`, `exportDocumentToPdf`, `exportTableToPdf`, `optimizePdf`, `validatePdfArchival`, `convertToPdfA` |
| `@zealakit/pdf/render` | Rastériseur de pages en Rust pur `tiny-skia` (`png`, `jpeg`, `webp`, `raw-rgba`) ; s'exécute sur le thread appelant sauf adaptateur personnalisé | `renderPage`, `renderPages`, `registerPdfRasterizerAdapter` |
| `@zealakit/pdf/html` | Conversion bidirectionnelle HTML/CSS/DOM <-> PDF avec assainissement XSS | `convertHtmlToPdf`, `convertHtmlToPdfWithReport`, `convertPdfToHtml` |
| `@zealakit/pdf/markdown` | Conversion bidirectionnelle GFM Markdown <-> PDF prête pour le RAG | `convertPdfToMarkdown`, `convertMarkdownToPdf`, `convertMarkdownToPdfWithReport` |
| `@zealakit/pdf/latex` | Conversion bidirectionnelle LaTeX (sous-ensemble sûr) <-> PDF | `convertLatexToPdf`, `convertLatexToPdfWithReport`, `convertPdfToLatex` |
| `@zealakit/pdf/diff` | Comparaison de mots, tableaux et métadonnées entre révisions PDF | `diffPdfs` |
| `@zealakit/pdf/sign` | Signatures numériques et vérification PAdES-B-B / B-T / B-LT / B-LTA | `signPdfCryptographic`, `verifyPdfSignatures`, `createWebCryptoSigner`, `createPkcs12Signer`, `finalizePadesArchival` |
| `@zealakit/pdf/session` | Session avec historique Undo/Redo pour l'édition interactive | `createPdfSession`, `createPdfHistory`, `reloadFromBytes` |
| `@zealakit/pdf/tools` | **22** schémas et exécuteur d'outils IA (OpenAI, Anthropic, Gemini, MCP) | `PDF_TOOL_DEFINITIONS`, `createPdfToolExecutor`, `toOpenAiTools`, `toAnthropicTools`, `toGeminiTools`, `toMcpTools` |
| `@zealakit/pdf/worker` | Répartiteurs Web Worker et Node `worker_threads` (`worker: "auto"` lance un Worker si `Worker` est disponible et propage les sources `initPdfWasm`) | `dispatchWorkerOp` |

### View-Only UI Packages (9 Subpaths Each)

Chaque paquet UI ([`pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md), [`pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.fr-FR.md), [`pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.fr-FR.md), [`pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.fr-FR.md)) partage les mêmes 9 sous-chemins en lecture seule avec une parité complète pour la virtualisation du défilement (`PdfViewport`), les mises à jour dynamiques de `pageCount`, `data-active` sur `PdfPage` et la liaison de régions `asChild` :

- `.` (Visionneuse racine : `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`)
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

Toutes les erreurs du cœur et des sous-chemins sont des instances de `PdfError` avec des champs structurés `code`, `domain`, `recoverable` et `details` :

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

- **Limites de ressources :** passez `{ limits: { maxInputBytes, maxPageCount, maxStreamBytes, maxTotalDecompressedBytes } }` à `openPdf` / `renderPage` pour borner les fichiers non fiables.
- **Protection SSRF :** les URL de ressources distantes dans HTML/LaTeX, les points de terminaison TSA et les requêtes AIA rejettent automatiquement les adresses loopback, privées RFC 1918 et link-local.
- **Annulation :** passez `signal: abortController.signal` à toute API asynchrone pour annuler un travail en file ou en cours (`PDF1005_ABORTED`).

---

## 6. Contributing & Local Verification

Exécutez dans le dépôt `pdf/` :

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
