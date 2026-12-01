import type { PdfLayerInfo } from "@zealakit/pdf";

export type PdfVanillaLayersOptions = {
  readonly layers: readonly PdfLayerInfo[];
  readonly hiddenLayerIds?: readonly string[] | undefined;
  readonly onToggleLayer?:
    | ((layerId: string, nextVisible: boolean) => void)
    | undefined;
};

export function attachPdfLayers(
  container: HTMLElement,
  options: PdfVanillaLayersOptions,
): () => void {
  const hiddenSet = new Set(options.hiddenLayerIds ?? []);
  container.setAttribute("data-slot", "pdf-layer-list");
  container.setAttribute("data-layer-count", String(options.layers.length));

  const created: HTMLElement[] = [];
  for (const layer of options.layers) {
    const visible = hiddenSet.has(layer.id) ? false : layer.visible;
    const item = container.ownerDocument.createElement("button");
    item.type = "button";
    item.setAttribute("data-slot", "pdf-layer-item");
    item.setAttribute("data-layer-id", layer.id);
    item.setAttribute("data-layer-visible", String(visible));
    item.setAttribute("aria-pressed", String(visible));
    item.disabled = layer.locked;
    item.textContent = layer.name;
    const onClick = () => {
      options.onToggleLayer?.(layer.id, !visible);
    };
    item.addEventListener("click", onClick);
    container.appendChild(item);
    created.push(item);
  }

  return () => {
    for (const el of created) {
      el.remove();
    }
  };
}
