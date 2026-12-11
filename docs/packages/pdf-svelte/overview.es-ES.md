# @zealakit/pdf-svelte

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitivas Svelte 5 headless componibles de solo lectura (**9 subrutas con tree-shaking**, `$props()` + `asChild` + snippet `child`, sin CSS por defecto) para `@zealakit/pdf`.

Estado: **`1.0.0-beta.2` — versión beta preliminar; las API pueden cambiar hasta `1.0.0`.** Licencia: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-svelte` es un adaptador de UI headless de solo lectura. Los controles de edición interactiva (botones de redacción, barras de dibujo de anotaciones, editores de formularios) pertenecen a tu aplicación usando `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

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
