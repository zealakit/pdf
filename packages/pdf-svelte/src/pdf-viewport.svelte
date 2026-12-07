<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";

  import { getPdfContext } from "./context.js";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, children }: Props = $props();
  const { controller } = getPdfContext();
  let zoom = $state(controller.store.getSnapshot().zoom);
  const unsub = controller.store.subscribe(() => {
    zoom = controller.store.getSnapshot().zoom;
  });
  onDestroy(unsub);

  const slotProps = $derived({
    "data-slot": "pdf-viewport",
    "data-zoom": String(zoom),
    onscroll: (e: Event) => {
      const el = e.currentTarget as HTMLElement | null;
      if (el !== null) {
        controller.setScrollViewport(el.scrollTop, el.clientHeight);
      }
    },
  });
</script>

{#if asChild && child}
  {@render child({ props: slotProps })}
{:else}
  <div {...slotProps}>
    {@render children?.()}
  </div>
{/if}
