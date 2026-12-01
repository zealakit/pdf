<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PdfLayerInfo } from "@zealakit/pdf";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly layers: readonly PdfLayerInfo[];
    readonly hiddenLayerIds?: readonly string[] | undefined;
    readonly onToggleLayer?:
      | ((layerId: string, nextVisible: boolean) => void)
      | undefined;
  };

  let {
    asChild = false,
    child,
    layers,
    hiddenLayerIds = [],
    onToggleLayer,
  }: Props = $props();

  let hiddenSet = $derived(new Set(hiddenLayerIds));
  let mergedProps = $derived({
    "data-slot": "pdf-layer-list",
    "data-layer-count": layers.length,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {#each layers as layer (layer.id)}
      {@const visible = hiddenSet.has(layer.id) ? false : layer.visible}
      <button
        type="button"
        data-slot="pdf-layer-item"
        data-layer-id={layer.id}
        data-layer-visible={String(visible)}
        aria-pressed={visible}
        disabled={layer.locked}
        onclick={() => onToggleLayer?.(layer.id, !visible)}
      >
        {layer.name}
      </button>
    {/each}
  </div>
{/if}
