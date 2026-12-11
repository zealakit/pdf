# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

Primitives React headless ທີ່ປະກອບໄດ້ສຳລັບເບິ່ງຢ່າງດຽວ (**9 subpaths ທີ່ຮອງຮັບ tree-shaking**, `asChild`, ບໍ່ມີ CSS ເລີ່ມຕົ້ນ) ສຳລັບ `@zealakit/pdf`.

ສະຖານະ: **`1.0.0-beta.2` — ລຸ້ນທົດສອບ beta; API ອາດຈະປ່ຽນແປງຈົນກວ່າຈະເຖິງ `1.0.0`.** ໃບອະນຸຍາດ: MIT (`nqhed - Huy Ed. Nguyen`).

> **Note**
> `@zealakit/pdf-react` ແມ່ນອະແດັບເຕີ UI headless ສຳລັບເບິ່ງຢ່າງດຽວ. ການຄວບຄຸມການແກ້ໄຂແບບໂຕ້ຕອບ (ປຸ່ມລຶບຂໍ້ຄວາມ, ແຖບແຕ້ມຄຳອະທິບາຍ, ຕົວແກ້ໄຂຟອມ) ຢູ່ໃນແອັບຂອງທ່ານໂດຍໃຊ້ `@zealakit/pdf` (`openPdf` + `applyEditsAndExport`).

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| Subpath | Component | ຈຸດປະສົງ |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | ໂຄງສ້າງຕົວເບິ່ງຫຼັກ ແລະ ການນຳທາງດ້ວຍແປ້ນພິມ |
| `@zealakit/pdf-react/outline` | `PdfOutline` | ໂຄງສ້າງສາລະບານເອກະສານ |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | ແຖບຮູບຫຍໍ້ຂອງໜ້າ |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | ສະຖານະຜົນການຄົ້ນຫາ ແລະ ການນຳທາງ |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | ຊັ້ນສະແດງຊ່ອງຟອມ (ອ່ານຢ່າງດຽວ) |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | ຊັ້ນສະແດງຄຳອະທິບາຍ (ອ່ານຢ່າງດຽວ) |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | ຊັ້ນສະແດງສະຖານະລາຍເຊັນ (ອ່ານຢ່າງດຽວ) |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | ການເນັ້ນຄວາມແຕກຕ່າງແບບ affine ຈາກ PDF ຫາ CSS |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | ຕົວເປີດ/ປິດຊັ້ນ CAD `/OCG` |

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
