<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PdfDiffChange } from "@zealakit/pdf/diff";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly changes: readonly PdfDiffChange[];
    readonly pageIndex: number;
    readonly scale?: number | undefined;
  };

  let { asChild = false, child, changes, pageIndex, scale = 1 }: Props = $props();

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
        <div
          data-slot="pdf-diff-rect"
          data-diff-kind={change.kind}
          style:position="absolute"
          style:left={`${rect.x * scale}px`}
          style:top={`${rect.y * scale}px`}
          style:width={`${rect.width * scale}px`}
          style:height={`${rect.height * scale}px`}
          style:pointer-events="none"
        ></div>
      {/each}
    {/each}
  </div>
{/if}
