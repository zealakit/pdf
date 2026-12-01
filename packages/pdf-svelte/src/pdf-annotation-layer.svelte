<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PdfAnnotationRecord } from "@zealakit/pdf";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly annotations?: readonly PdfAnnotationRecord[] | undefined;
    readonly children?: Snippet | undefined;
  };

  let {
    asChild = false,
    child,
    annotations = [],
    children,
  }: Props = $props();

  let mergedProps = $derived({
    "data-slot": "pdf-annotation-layer",
    "data-annotation-count": annotations.length,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {@render children?.()}
  </div>
{/if}
