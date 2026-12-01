<script lang="ts">
  import type { Snippet } from "svelte";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, children }: Props = $props();
  const slotProps = { "data-slot": "pdf-toolbar", role: "toolbar" };
</script>

{#if asChild && child}
  {@render child({ props: slotProps })}
{:else}
  <div {...slotProps}>
    {@render children?.()}
  </div>
{/if}
