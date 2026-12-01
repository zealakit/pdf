<script lang="ts">
  import type { Snippet } from "svelte";

  type Props = {
    readonly pageIndex: number;
    readonly asChild?: boolean | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let { pageIndex, asChild = false, child, children }: Props = $props();
  const slotProps = $derived({
    "data-slot": "pdf-page",
    "data-page-index": String(pageIndex),
  });
</script>

{#if asChild && child}
  {@render child({ props: slotProps })}
{:else}
  <div {...slotProps}>
    {@render children?.()}
  </div>
{/if}
