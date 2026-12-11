# @zealakit/pdf-svelte

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitives Svelte 5 headless ທີ່ປະກອບໄດ້ສຳລັບເບິ່ງຢ່າງດຽວ (**9 subpaths ທີ່ຮອງຮັບ tree-shaking**, `$props()` + `asChild` + `child` snippet, ບໍ່ມີ CSS ເລີ່ມຕົ້ນ) ສຳລັບ `@zealakit/pdf`.

ສະຖານະ: **`1.0.0-beta.2` — ລຸ້ນທົດສອບ beta; API ອາດຈະປ່ຽນແປງຈົນກວ່າຈະເຖິງ `1.0.0`.** ໃບອະນຸຍາດ: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-svelte` ແມ່ນອະແດັບເຕີ UI headless ສຳລັບເບິ່ງຢ່າງດຽວ. ການຄວບຄຸມການແກ້ໄຂແບບໂຕ້ຕອບ (ປຸ່ມລຶບຂໍ້ຄວາມ, ແຖບແຕ້ມຄຳອະທິບາຍ, ຕົວແກ້ໄຂຟອມ) ຢູ່ໃນແອັບຂອງທ່ານໂດຍໃຊ້ `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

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
