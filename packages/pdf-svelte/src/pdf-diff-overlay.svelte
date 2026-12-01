<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PdfDiffChange } from "@zealakit/pdf/diff";
  import { pdfRectPtToCssRect } from "@zealakit/pdf-ui-core";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly changes: readonly PdfDiffChange[];
    readonly pageIndex: number;
    readonly scale?: number | undefined;
    readonly pageHeightPt?: number | undefined;
    readonly pageWidthPt?: number | undefined;
    readonly rotation?: 0 | 90 | 180 | 270 | undefined;
  };

  let {
    asChild = false,
    child,
    changes,
    pageIndex,
    scale = 1,
    pageHeightPt = 792,
    pageWidthPt = 612,
    rotation = 0,
  }: Props = $props();

  let pageChanges = $derived(
    changes.filter(
      (c) => c.pageIndexBase === pageIndex || c.pageIndexRevised === pageIndex,
    ),
  );

  let mergedProps = $derived({
    "data-slot": "pdf-diff-overlay",
    "data-page-index": pageIndex,
    "data-change-count": pageChanges.length,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {#each pageChanges as change, idx (idx)}
      {#each change.pageIndexRevised === pageIndex ? change.revisedRectsPt : change.baseRectsPt as rect, rIdx (rIdx)}
        {@const css = pdfRectPtToCssRect(
          rect,
          pageHeightPt,
          scale,
          rotation,
          pageWidthPt,
        )}
        <div
          data-slot="pdf-diff-rect"
          data-diff-kind={change.kind}
          style:position="absolute"
          style:left={`${css.left}px`}
          style:top={`${css.top}px`}
          style:width={`${css.width}px`}
          style:height={`${css.height}px`}
          style:pointer-events="none"
        ></div>
      {/each}
    {/each}
  </div>
{/if}
