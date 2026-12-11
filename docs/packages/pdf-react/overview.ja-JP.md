# @zealakit/pdf-react

[English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) | [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md) | [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md) | [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md) | [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md) | [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md) | [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md) | [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md) | [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

`@zealakit/pdf` 向けの合成可能な閲覧専用ヘッドレス React プリミティブ（**Tree-shaking 対応の 9 サブパス**、`asChild`、デフォルト CSS なし）。

ステータス: **`1.0.0-beta.2` — ベータ版プレリリース；`1.0.0` までは API が変更される可能性があります。** ライセンス: MIT (`nqhed - Huy Ed. Nguyen`)。

> **Note**
> `@zealakit/pdf-react` は閲覧専用のヘッドレス UI アダプターです。対話的な編集コントロール（墨消しボタン、注釈描画ツールバー、フォームエディター）は、`@zealakit/pdf`（`openPdf` + `applyEditsAndExport`）を用いてアプリ側で実装します。

## Installation

```bash
pnpm add @zealakit/pdf @zealakit/pdf-react @zealakit/ui-engine react react-dom
```

## 9 View-Only Subpaths

| サブパス | コンポーネント | 用途 |
| --- | --- | --- |
| `@zealakit/pdf-react` | `PdfRoot`, `PdfViewport`, `PdfPage`, `PdfToolbar`, `usePdfState` | コアビューアーシェルとキーボードナビゲーション |
| `@zealakit/pdf-react/outline` | `PdfOutline` | ドキュメントのしおりツリー |
| `@zealakit/pdf-react/thumbnails` | `PdfThumbnails` | ページサムネイル一覧 |
| `@zealakit/pdf-react/search` | `PdfSearchBar` (`data-slot="pdf-search-bar"`) | 検索ヒット状態とナビゲーション |
| `@zealakit/pdf-react/forms` | `PdfFormLayer` (`data-slot="pdf-form-layer"`) | 読み取り専用フォームフィールドオーバーレイ |
| `@zealakit/pdf-react/annotate` | `PdfAnnotationLayer` (`data-slot="pdf-annotation-layer"`) | 読み取り専用注釈オーバーレイ |
| `@zealakit/pdf-react/sign` | `PdfSignatureLayer` (`data-slot="pdf-signature-layer"`) | 読み取り専用署名ステータスオーバーレイ |
| `@zealakit/pdf-react/diff` | `PdfDiffOverlay` | PDF から CSS へのアフィン差分ハイライト |
| `@zealakit/pdf-react/layers` | `PdfLayerList` (`data-visible="true" \| "false"`) | `/OCG` CAD レイヤーの切り替え |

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
