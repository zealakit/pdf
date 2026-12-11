# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitives React headless composables en lecture seule (**9 sous-chemins compatibles tree-shaking**, `asChild`, sans CSS par défaut) pour `@zealakit/pdf`.

Statut : **`1.0.0-beta.2` — pré-version bêta ; les API peuvent changer jusqu'à `1.0.0`.** Licence : MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` est un adaptateur UI headless en lecture seule. Les contrôles d'édition interactifs (boutons de biffure, barres d'outils d'annotation, éditeurs de formulaires) appartiennent à votre application via `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Sous-chemin | Composant | Rôle |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | Structure principale de la visionneuse et navigation clavier |
| `@zealakit/pdf-react/outline` | `PdfOutline` | Arborescence des signets du document |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | Bande de vignettes des pages |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | État des résultats et navigation de recherche |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | Couche de champs de formulaire (lecture seule) |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | Couche d'annotations (lecture seule) |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | Couche d'état des signatures (lecture seule) |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | Surlignage affine des différences PDF vers CSS |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | Bascules de calques CAO `/OCG` |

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
