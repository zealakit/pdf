# @zealakit/pdf-vue

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

面向 `@zealakit/pdf` 的无样式只读 Vue 3 原语组件库（**9 个可 Tree-Shaking 子路径**，纯 `.ts` `h()` + `asChild`）。

状态：**`1.0.0-beta.3` — beta 预发布版本；API 在 `1.0.0` 之前可能会变更。** 许可证：MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf-vue` 是只读无头 UI 适配器。交互式编辑控件（涂黑按钮、批注绘制工具栏、表单编辑器）应基于 `@zealakit/pdf`（`openPdf` + `applyEditsAndExport`）在应用层实现。

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-vue @zealakit/ui-engine vue
```

## 9 View-Only Subpaths

- `@zealakit/pdf-vue`: `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfVueCtx`
- `@zealakit/pdf-vue/outline`: `PdfOutline`
- `@zealakit/pdf-vue/thumbnails`: `PdfThumbnails`
- `@zealakit/pdf-vue/search`: `PdfSearchBar`
- `@zealakit/pdf-vue/forms`: `PdfFormLayer`
- `@zealakit/pdf-vue/annotate`: `PdfAnnotationLayer`
- `@zealakit/pdf-vue/sign`: `PdfSignatureLayer`
- `@zealakit/pdf-vue/diff`: `PdfDiffOverlay`
- `@zealakit/pdf-vue/layers`: `PdfLayerList`

## Quickstart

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
