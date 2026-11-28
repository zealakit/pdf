<script lang="ts">
  import { onDestroy, onMount, type Snippet } from "svelte";
  import { createPdfViewerController } from "@zealakit/pdf-ui-core/view";

  import { setPdfContext } from "./context.js";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly pageCount?: number | undefined;
    readonly initialPage?: number | undefined;
    readonly initialZoom?: number | undefined;
    readonly dir?: "ltr" | "rtl" | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let {
    asChild = false,
    pageCount = 0,
    initialPage = 0,
    initialZoom = 1,
    dir,
    child,
    children,
  }: Props = $props();
  let rootEl = $state<HTMLElement | null>(null);
  const controller = createPdfViewerController({ pageCount, initialPage, initialZoom });
  let snap = $state(controller.store.getSnapshot());
  let unbind: (() => void) | null = null;
  const unsub = controller.store.subscribe(() => {
    snap = controller.store.getSnapshot();
  });

  setPdfContext({ controller });

  onMount(() => {
    if (rootEl !== null) unbind = controller.bindRegion(rootEl);
  });
  onDestroy(() => {
    unsub();
    unbind?.();
    controller.destroy();
  });

  const slotProps = $derived({
    "data-slot": "pdf-root",
    "data-state": snap.status,
    "data-current-page": String(snap.currentPage),
    "data-page-count": String(snap.pageCount),
    tabindex: 0,
    role: "region",
    dir,
  });
</script>

{#if asChild && child}
  {@render child({ props: slotProps })}
{:else}
  <div bind:this={rootEl} {...slotProps}>
    {@render children?.()}
  </div>
{/if}
