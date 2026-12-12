# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Composable, view-only headless React primitives (**9 tree-shakeable subpaths**, `asChild`, zero default CSS) for `@zealakit/pdf`.

Status: **`1.0.0-beta.3` — beta pre-release; APIs may change until `1.0.0`.** License: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` is a view-only headless UI adapter. Interactive editing controls (redaction buttons, annotation drawing toolbars, form editors) belong in your application using `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Subpath | Component | Purpose |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | Core viewer shell & keyboard navigation |
| `@zealakit/pdf-react/outline` | `PdfOutline` | Document bookmark tree |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | Page thumbnail strip |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | Search hit state & navigation |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | Read-only form field overlay |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | Read-only annotation overlay |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | Read-only signature status overlay |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | Affine PDF-to-CSS diff highlights |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | `/OCG` CAD layer toggles |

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
