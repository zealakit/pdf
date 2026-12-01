# @zealakit/pdf-vue

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Bộ component Vue 3 headless chỉ-xem (**9 subpath tối ưu tree-shaking**, thuần `.ts` `h()` + `asChild`, không kèm CSS mặc định) cho `@zealakit/pdf`.

- **Phiên bản:** `1.0.0-beta.1`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

## Cài đặt

```bash
pnpm add @zealakit/pdf @zealakit/pdf-vue @zealakit/ui-engine vue
```

## 9 Subpath chỉ-xem

- `@zealakit/pdf-vue`: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfVueCtx`
- `@zealakit/pdf-vue/outline`: `PdfOutline`
- `@zealakit/pdf-vue/thumbnails`: `PdfThumbnails`
- `@zealakit/pdf-vue/search`: `PdfSearchBar`
- `@zealakit/pdf-vue/forms`: `PdfFormLayer`
- `@zealakit/pdf-vue/annotate`: `PdfAnnotationLayer`
- `@zealakit/pdf-vue/sign`: `PdfSignatureLayer`
- `@zealakit/pdf-vue/diff`: `PdfDiffOverlay`
- `@zealakit/pdf-vue/layers`: `PdfLayerList`

## Ví dụ nhanh

```ts
import { defineComponent, h } from "vue";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-vue";
import { PdfOutline } from "@zealakit/pdf-vue/outline";

export default defineComponent({
  render() {
    return h(PdfRoot, { pageCount: 3 }, () => [
      h(PdfToolbar),
      h(PdfOutline),
      h(PdfViewport, () => [h(PdfPage, { pageIndex: 0 })]),
    ]);
  },
});
```
