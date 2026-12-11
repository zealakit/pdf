# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Zusammensetzbare, schreibgeschützte Headless-React-Primitive (**9 Tree-shaking-fähige Subpfade**, `asChild`, kein Standard-CSS) für `@zealakit/pdf`.

Status: **`1.0.0-beta.2` — Beta-Vorabversion; APIs können sich bis `1.0.0` ändern.** Lizenz: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` ist ein schreibgeschützter Headless-UI-Adapter. Interaktive Bearbeitungssteuerelemente (Schwärzungs-Buttons, Anmerkungs-Symbolleisten, Formulareditoren) gehören in Ihre Anwendung auf Basis von `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Subpfad | Komponente | Zweck |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | Kern-Viewer-Shell & Tastaturnavigation |
| `@zealakit/pdf-react/outline` | `PdfOutline` | Dokument-Lesezeichenbaum |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | Seiten-Miniaturansichten |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | Suchtreffer-Status & Navigation |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | Schreibgeschütztes Formularfeld-Overlay |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | Schreibgeschütztes Anmerkungs-Overlay |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | Schreibgeschütztes Signaturstatus-Overlay |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | Affine PDF-zu-CSS-Diff-Hervorhebungen |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | `/OCG` CAD-Ebenen-Schalter |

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
