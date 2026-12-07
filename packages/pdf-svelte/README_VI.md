# @zealakit/pdf-svelte

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Bộ component Svelte 5 headless chỉ-xem (**9 subpath tối ưu tree-shaking**, `$props()` + `asChild` + `child` snippet, không kèm CSS mặc định) cho `@zealakit/pdf`.

- **Phiên bản:** `1.0.0-beta.2`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

## Cài đặt

```bash
pnpm add @zealakit/pdf @zealakit/pdf-svelte @zealakit/ui-engine svelte
```

## 9 Subpath chỉ-xem

- `@zealakit/pdf-svelte`: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `getPdfContext`, `setPdfContext`
- `@zealakit/pdf-svelte/outline`: `PdfOutline`
- `@zealakit/pdf-svelte/thumbnails`: `PdfThumbnails`
- `@zealakit/pdf-svelte/search`: `PdfSearchBar`
- `@zealakit/pdf-svelte/forms`: `PdfFormLayer`
- `@zealakit/pdf-svelte/annotate`: `PdfAnnotationLayer`
- `@zealakit/pdf-svelte/sign`: `PdfSignatureLayer`
- `@zealakit/pdf-svelte/diff`: `PdfDiffOverlay`
- `@zealakit/pdf-svelte/layers`: `PdfLayerList`

## Ví dụ nhanh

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
