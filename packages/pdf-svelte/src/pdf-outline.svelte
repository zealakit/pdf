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
  let outline = $state(controller.store.getSnapshot().outline);

  $effect(() => {
    return controller.store.subscribe(() => {
      outline = controller.store.getSnapshot().outline;
    });
  });

  let mergedProps = $derived({
    "data-slot": "pdf-outline",
    "aria-label": "Document outline",
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <nav {...mergedProps}>
    {#if children}
      {@render children()}
    {:else}
      {#each outline as node, idx (idx)}
        <button
          type="button"
          onclick={() => controller.goToPage(node.pageIndex ?? 0)}
        >
          {node.title}
        </button>
      {/each}
    {/if}
  </nav>
{/if}
