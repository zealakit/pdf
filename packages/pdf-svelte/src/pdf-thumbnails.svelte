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
    "data-slot": "pdf-thumbnails",
    "aria-label": "Page thumbnails",
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <aside {...mergedProps}>
    {#if children}
      {@render children()}
    {:else}
      {#each Array.from({ length: snap.pageCount }, (_, i) => i) as idx (idx)}
        <button
          type="button"
          data-slot="pdf-thumbnail"
          data-page-index={idx}
          aria-current={snap.currentPage === idx ? "page" : undefined}
          onclick={() => controller.goToPage(idx)}
        >
          {idx + 1}
        </button>
      {/each}
    {/if}
  </aside>
{/if}
