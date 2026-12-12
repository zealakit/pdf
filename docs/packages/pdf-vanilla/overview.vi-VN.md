# @zealakit/pdf-vanilla

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Bộ Vanilla DOM adapter chỉ-xem không kèm CSS (**9 subpath tối ưu tree-shaking**) cho `@zealakit/pdf`.

Trạng thái: **`1.0.0-beta.3` — bản thử nghiệm beta; API có thể thay đổi cho đến `1.0.0`.** Giấy phép: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-vanilla` là UI adapter headless chỉ-xem. Các công cụ chỉnh sửa tương tác (nút bôi đen, thanh vẽ chú thích, trình sửa biểu mẫu) thuộc về ứng dụng của bạn sử dụng `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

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
