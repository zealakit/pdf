"use client";

import { useEffect, useRef, type HTMLAttributes, type ReactNode } from "react";
import type { PdfLayerInfo } from "@zealakit/pdf";
import { announce } from "@zealakit/ui-engine";
import { createRovingFocus } from "@zealakit/ui-engine/keyboard";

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
  const listRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const container = listRef.current;
    if (container === null) return;
    const roving = createRovingFocus({
      container,
      orientation: "vertical",
      items: () =>
        Array.from(
          container.querySelectorAll<HTMLElement>(
            '[data-slot="pdf-layer-item"]',
          ),
        ),
    });
    return () => roving.destroy();
  }, [layers.length]);

  return (
    <Slot
      {...rest}
      asChild={asChild}
      onNode={(node) => {
        listRef.current = node instanceof HTMLElement ? node : null;
      }}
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
              data-visible={String(visible)}
              aria-pressed={visible}
              disabled={layer.locked}
              onClick={() => {
                const next = !visible;
                announce(`${layer.name} ${next ? "shown" : "hidden"}`, {
                  politeness: "polite",
                });
                onToggleLayer?.(layer.id, next);
              }}
            >
              {layer.name}
            </button>
          );
        })}
    </Slot>
  );
}
