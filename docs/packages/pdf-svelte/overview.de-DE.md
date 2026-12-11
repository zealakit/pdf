# @zealakit/pdf-svelte

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Zusammensetzbare, schreibgeschützte Headless-Svelte-5-Primitive (**9 Tree-shaking-fähige Subpfade**, `$props()` + `asChild` + `child`-Snippet, kein Standard-CSS) für `@zealakit/pdf`.

Status: **`1.0.0-beta.2` — Beta-Vorabversion; APIs können sich bis `1.0.0` ändern.** Lizenz: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-svelte` ist ein schreibgeschützter Headless-UI-Adapter. Interaktive Bearbeitungssteuerelemente (Schwärzungs-Buttons, Anmerkungs-Symbolleisten, Formulareditoren) gehören in Ihre Anwendung auf Basis von `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-svelte @zealakit/ui-engine svelte
```

## 9 View-Only Subpaths

- `@zealakit/pdf-svelte`: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `getPdfContext`, `setPdfContext`
- `@zealakit/pdf-svelte/outline`: `PdfOutline`
- `@zealakit/pdf-svelte/thumbnails`: `PdfThumbnails`
- `@zealakit/pdf-svelte/search`: `PdfSearchBar`
- `@zealakit/pdf-svelte/forms`: `PdfFormLayer`
- `@zealakit/pdf-svelte/annotate`: `PdfAnnotationLayer`
- `@zealakit/pdf-svelte/sign`: `PdfSignatureLayer`
- `@zealakit/pdf-svelte/diff`: `PdfDiffOverlay`
- `@zealakit/pdf-svelte/layers`: `PdfLayerList`

## Quickstart

```svelte
<script lang="ts">
  import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-svelte";
  import { PdfOutline } from "@zealakit/pdf-svelte/outline";
</script>

<PdfRoot pageCount={3}>
  <PdfToolbar />
  <PdfOutline />
  <PdfViewport>
    <PdfPage pageIndex={0} />
  </PdfViewport>
</PdfRoot>
```
