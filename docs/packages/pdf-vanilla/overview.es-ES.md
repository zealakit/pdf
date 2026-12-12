# @zealakit/pdf-vanilla

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Adaptador programático Vanilla DOM sin estilos y de solo lectura (**9 subrutas con tree-shaking**) para `@zealakit/pdf`.

Estado: **`1.0.0-beta.3` — versión beta preliminar; las API pueden cambiar hasta `1.0.0`.** Licencia: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-vanilla` es un adaptador de UI headless de solo lectura. Los controles de edición interactiva (botones de redacción, barras de dibujo de anotaciones, editores de formularios) pertenecen a tu aplicación usando `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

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
