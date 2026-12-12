# @zealakit/pdf-vanilla

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Программный адаптер Vanilla DOM без стилей и только для просмотра (**9 подпутей с поддержкой tree-shaking**) для `@zealakit/pdf`.

Статус: **`1.0.0-beta.3` — бета-версия; API может меняться до `1.0.0`.** Лицензия: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-vanilla` — это headless UI-адаптер только для просмотра. Интерактивные элементы редактирования (кнопки редактирования, панели рисования аннотаций, редакторы форм) создаются в вашем приложении с использованием `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-vanilla @zealakit/ui-engine
```

## 9 View-Only Subpaths

- `@zealakit/pdf-vanilla`: `createPdfViewer`
- `@zealakit/pdf-vanilla/outline`: `attachPdfOutline`
- `@zealakit/pdf-vanilla/thumbnails`: `attachPdfThumbnails`
- `@zealakit/pdf-vanilla/search`: `attachPdfSearchBar`
- `@zealakit/pdf-vanilla/forms`: `attachPdfFormLayer`
- `@zealakit/pdf-vanilla/annotate`: `attachPdfAnnotationLayer`
- `@zealakit/pdf-vanilla/sign`: `attachPdfSignatureLayer`
- `@zealakit/pdf-vanilla/diff`: `attachPdfDiff`
- `@zealakit/pdf-vanilla/layers`: `attachPdfLayers`

## Quickstart

```ts
import { createPdfViewer } from "@zealakit/pdf-vanilla";
import { attachPdfOutline } from "@zealakit/pdf-vanilla/outline";

const root = document.getElementById("pdf-root")!;
const outlineEl = document.getElementById("pdf-outline")!;

const viewer = createPdfViewer(root, { pageCount: 3 });
const detachOutline = attachPdfOutline(outlineEl, viewer.controller);

// On cleanup:
detachOutline();
viewer.destroy();
```
