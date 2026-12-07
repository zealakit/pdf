<script lang="ts">
  import { onDestroy, onMount, type Snippet } from "svelte";
  import {
    createPdfViewerController,
    type PdfViewerController,
  } from "@zealakit/pdf-ui-core/view";

  import { setPdfContext } from "./context.js";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly pageCount?: number | undefined;
    readonly initialPage?: number | undefined;
    readonly initialZoom?: number | undefined;
    readonly controller?: PdfViewerController | undefined;
    readonly dir?: "ltr" | "rtl" | undefined;
    readonly child?: Snippet<[{ readonly props: Record<string, unknown> }]> | undefined;
    readonly children?: Snippet | undefined;
  };

  let {
    asChild = false,
    pageCount = undefined,
    initialPage = 0,
    initialZoom = 1,
    controller: externalController,
    dir,
    child,
    children,
  }: Props = $props();
  let rootEl = $state<HTMLElement | null>(null);
  const rootId = `pdf-root-${Math.random().toString(36).slice(2, 10)}`;
  const controller =
    externalController ??
    createPdfViewerController({
      pageCount: pageCount ?? 0,
      initialPage,
      initialZoom,
    });
  let snap = $state(controller.store.getSnapshot());
  let unbind: (() => void) | null = null;
  const unsub = controller.store.subscribe(() => {
    snap = controller.store.getSnapshot();
  });

  setPdfContext({ controller });

  $effect(() => {
    if (pageCount !== undefined) {
      controller.setPageCount(pageCount);
    }
  });

  onMount(() => {
    const target =
      rootEl ??
      (typeof document !== "undefined"
        ? document.querySelector<HTMLElement>(`[data-pdf-root-id="${rootId}"]`)
        : null);
    if (target !== null) unbind = controller.bindRegion(target);
  });
  onDestroy(() => {
    unsub();
    unbind?.();
    if (externalController === undefined) {
      controller.destroy();
    }
  });

  const slotProps = $derived({
    "data-slot": "pdf-root",
    "data-pdf-root-id": rootId,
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
