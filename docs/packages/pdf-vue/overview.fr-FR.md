# @zealakit/pdf-vue

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitives Vue 3 headless composables en lecture seule (**9 sous-chemins compatibles tree-shaking**, `.ts` pur `h()` + `asChild`, sans CSS par défaut) pour `@zealakit/pdf`.

Statut : **`1.0.0-beta.3` — pré-version bêta ; les API peuvent changer jusqu'à `1.0.0`.** Licence : MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-vue` est un adaptateur UI headless en lecture seule. Les contrôles d'édition interactifs (boutons de biffure, barres d'outils d'annotation, éditeurs de formulaires) appartiennent à votre application via `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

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
