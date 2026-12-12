# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitivas React headless componibles de solo lectura (**9 subrutas con tree-shaking**, `asChild`, sin CSS por defecto) para `@zealakit/pdf`.

Estado: **`1.0.0-beta.3` — versión beta preliminar; las API pueden cambiar hasta `1.0.0`.** Licencia: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` es un adaptador de UI headless de solo lectura. Los controles de edición interactiva (botones de redacción, barras de dibujo de anotaciones, editores de formularios) pertenecen a tu aplicación usando `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Subruta | Componente | Propósito |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | Estructura principal del visor y navegación por teclado |
| `@zealakit/pdf-react/outline` | `PdfOutline` | Árbol de marcadores del documento |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | Tira de miniaturas de páginas |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | Estado de coincidencias y navegación de búsqueda |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | Capa de campos de formulario (solo lectura) |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | Capa de anotaciones (solo lectura) |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | Capa de estado de firmas (solo lectura) |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | Resaltados de diferencias afines PDF-a-CSS |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | Interruptores de capas CAD `/OCG` |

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
