# @zealakit/pdf-react

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)
Bộ component React headless chỉ-xem (**9 subpath tối ưu tree-shaking**, hỗ trợ `asChild`, không kèm CSS mặc định) cho `@zealakit/pdf`.

- **Phiên bản:** `1.0.0-beta.2`
- **Giấy phép:** MIT (`nqhed - Huy Ed. Nguyen`)
- **Ngôn ngữ:** [English](./README.md) | Tiếng Việt | [中文](./README_CN.md)

## Cài đặt

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 Subpath chỉ-xem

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

## Ví dụ nhanh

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
