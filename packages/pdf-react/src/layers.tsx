"use client";

import type { HTMLAttributes, ReactNode } from "react";
import type { PdfLayerInfo } from "@zealakit/pdf";

import { Slot } from "./as-child.js";

export type PdfLayerListProps = HTMLAttributes<HTMLDivElement> & {
  readonly asChild?: boolean | undefined;
  readonly layers: readonly PdfLayerInfo[];
  readonly hiddenLayerIds?: readonly string[] | undefined;
  readonly onToggleLayer?:
    | ((layerId: string, nextVisible: boolean) => void)
    | undefined;
  readonly children?: ReactNode | undefined;
};

export function PdfLayerList({
  asChild,
  layers,
  hiddenLayerIds,
  onToggleLayer,
  children,
  ...rest
}: PdfLayerListProps) {
  const hiddenSet = new Set(hiddenLayerIds ?? []);

  return (
    <Slot
      {...rest}
      asChild={asChild}
      defaultTag="div"
      data-slot="pdf-layer-list"
      data-layer-count={layers.length}
    >
      {children ??
        layers.map((layer) => {
          const visible = hiddenSet.has(layer.id) ? false : layer.visible;
          return (
            <button
              key={layer.id}
              type="button"
              data-slot="pdf-layer-item"
              data-layer-id={layer.id}
              data-layer-visible={String(visible)}
              aria-pressed={visible}
              disabled={layer.locked}
              onClick={() => onToggleLayer?.(layer.id, !visible)}
            >
              {layer.name}
            </button>
          );
        })}
    </Slot>
  );
}
