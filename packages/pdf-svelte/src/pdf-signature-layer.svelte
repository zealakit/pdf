<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PdfSignatureVerificationItem } from "@zealakit/pdf/sign";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly signatures?: readonly PdfSignatureVerificationItem[] | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, signatures = [], children }: Props = $props();

  let mergedProps = $derived({
    "data-slot": "pdf-signature-layer",
    "data-signature-count": signatures.length,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {@render children?.()}
  </div>
{/if}
