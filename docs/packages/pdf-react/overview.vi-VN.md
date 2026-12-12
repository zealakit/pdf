# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Bộ component React headless chỉ-xem (**9 subpath tối ưu tree-shaking**, hỗ trợ `asChild`, không kèm CSS mặc định) cho `@zealakit/pdf`.

Trạng thái: **`1.0.0-beta.3` — bản thử nghiệm beta; API có thể thay đổi cho đến `1.0.0`.** Giấy phép: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` là UI adapter headless chỉ-xem. Các công cụ chỉnh sửa tương tác (nút bôi đen, thanh vẽ chú thích, trình sửa biểu mẫu) thuộc về ứng dụng của bạn sử dụng `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Subpath | Component | Chức năng |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | Khung xem chính & điều hướng bàn phím |
| `@zealakit/pdf-react/outline` | `PdfOutline` | Mục lục tài liệu |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | Dải ảnh thu nhỏ trang |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | Thanh trạng thái tìm kiếm |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | Lớp hiển thị trường form (chỉ xem) |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | Lớp hiển thị chú thích (chỉ xem) |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | Lớp hiển thị chữ ký số (chỉ xem) |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | Hiển thị vùng khác biệt theo toạ độ affine |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | Danh sách bật/tắt layer `/OCG` |

## Quickstart

```tsx
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-react";
import { PdfOutline } from "@zealakit/pdf-react/outline";

export function Viewer() {
  return (
    <PdfRoot pageCount={3} className="pdf-shell">
      <PdfToolbar />
      <PdfOutline />
      <PdfViewport>
        <PdfPage pageIndex={0} />
      </PdfViewport>
    </PdfRoot>
  );
}
```
