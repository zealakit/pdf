# @zealakit/pdf-vue

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
面向 `@zealakit/pdf` 的无样式只读 Vue 3 原语组件库（**9 个可 Tree-Shaking 子路径**，纯 `.ts` `h()` + `asChild`）。

- **版本：** `1.0.0-beta.1`
- **许可证：** MIT (`nqhed - Huy Ed. Nguyen`)
- **语言：** [English](./README.md) | [Tiếng Việt](./README_VI.md) | 中文

## 安装

```bash
pnpm add @zealakit/pdf @zealakit/pdf-vue @zealakit/ui-engine vue
```

## 9 个只读子路径

- `@zealakit/pdf-vue`: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfVueCtx`
- `@zealakit/pdf-vue/outline`: `PdfOutline`
- `@zealakit/pdf-vue/thumbnails`: `PdfThumbnails`
- `@zealakit/pdf-vue/search`: `PdfSearchBar`
- `@zealakit/pdf-vue/forms`: `PdfFormLayer`
- `@zealakit/pdf-vue/annotate`: `PdfAnnotationLayer`
- `@zealakit/pdf-vue/sign`: `PdfSignatureLayer`
- `@zealakit/pdf-vue/diff`: `PdfDiffOverlay`
- `@zealakit/pdf-vue/layers`: `PdfLayerList`

## 快速示例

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
