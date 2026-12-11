# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

面向 `@zealakit/pdf` 的无样式只读 React 原语组件库（**9 个可 Tree-Shaking 子路径**，支持 `asChild`）。

状态：**`1.0.0-beta.2` — beta 预发布版本；API 在 `1.0.0` 之前可能会变更。** 许可证：MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf-react` 是只读无头 UI 适配器。交互式编辑控件（涂黑按钮、批注绘制工具栏、表单编辑器）应基于 `@zealakit/pdf`（`openPdf` + `applyEditsAndExport`）在应用层实现。

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| 子路径 | 组件 | 说明 |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | 核心阅读器容器与键盘导航 |
| `@zealakit/pdf-react/outline` | `PdfOutline` | 文档大纲书签 |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | 页面缩略图列表 |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | 搜索结果状态栏 |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | 只读表单覆盖层 |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | 只读批注覆盖层 |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | 只读签名状态覆盖层 |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | 基于仿射坐标的差异高亮 |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | `/OCG` 图层开关列表 |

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
