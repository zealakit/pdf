# @zealakit/pdf-vanilla

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Bộ Vanilla DOM adapter chỉ-xem không kèm CSS (**9 subpath tối ưu tree-shaking**) cho `@zealakit/pdf`.

- **Phiên bản:** `1.0.0-beta.2`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

## Cài đặt

```bash
pnpm add @zealakit/pdf @zealakit/pdf-vanilla @zealakit/ui-engine
```

## 9 Subpath chỉ-xem

- `@zealakit/pdf-vanilla`: `createPdfViewer`
- `@zealakit/pdf-vanilla/outline`: `attachPdfOutline`
- `@zealakit/pdf-vanilla/thumbnails`: `attachPdfThumbnails`
- `@zealakit/pdf-vanilla/search`: `attachPdfSearchBar`
- `@zealakit/pdf-vanilla/forms`: `attachPdfFormLayer`
- `@zealakit/pdf-vanilla/annotate`: `attachPdfAnnotationLayer`
- `@zealakit/pdf-vanilla/sign`: `attachPdfSignatureLayer`
- `@zealakit/pdf-vanilla/diff`: `attachPdfDiff`
- `@zealakit/pdf-vanilla/layers`: `attachPdfLayers`

## Ví dụ nhanh

```ts
import { createPdfViewer } from "@zealakit/pdf-vanilla";
import { attachPdfOutline } from "@zealakit/pdf-vanilla/outline";

const root = document.getElementById("pdf-root")!;
const outlineEl = document.getElementById("pdf-outline")!;

const viewer = createPdfViewer(root, { pageCount: 3 });
const detachOutline = attachPdfOutline(outlineEl, viewer.controller);

// Khi huỷ:
detachOutline();
viewer.destroy();
```
