<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";

  import { getPdfContext } from "./context.js";

  type Props = {
    readonly pageIndex: number;
    readonly asChild?: boolean | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let { pageIndex, asChild = false, child, children }: Props = $props();
  const { controller } = getPdfContext();
  let currentPage = $state(controller.store.getSnapshot().currentPage);
  const unsub = controller.store.subscribe(() => {
    const nextPage = controller.store.getSnapshot().currentPage;
    if (currentPage !== nextPage) {
      currentPage = nextPage;
    }
  });
  onDestroy(unsub);

  const slotProps = $derived({
    "data-slot": "pdf-page",
    "data-page-index": String(pageIndex),
    "data-active": currentPage === pageIndex ? "true" : "false",
  });
</script>

{#if asChild && child}
  {@render child({ props: slotProps })}
{:else}
  <div {...slotProps}>
    {@render children?.()}
  </div>
{/if}
