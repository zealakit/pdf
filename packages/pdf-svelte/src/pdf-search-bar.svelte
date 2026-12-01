<script lang="ts">
  import type { Snippet } from "svelte";
  import { getPdfContext } from "./context.js";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, children }: Props = $props();
  const { controller } = getPdfContext();
  let snap = $state(controller.store.getSnapshot());

  $effect(() => {
    return controller.store.subscribe(() => {
      snap = controller.store.getSnapshot();
    });
  });

  let mergedProps = $derived({
    "data-slot": "pdf-search-bar",
    "data-hit-count": snap.searchHits.length,
    "data-active-hit": snap.activeHitIndex,
    role: "search",
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {@render children?.()}
  </div>
{/if}
