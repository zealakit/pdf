<script lang="ts">
  import type { Snippet } from "svelte";
  import type { AcroFormField } from "@zealakit/pdf";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly fields?: readonly AcroFormField[] | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, fields = [], children }: Props = $props();

  let mergedProps = $derived({
    "data-slot": "pdf-form-layer",
    "data-field-count": fields.length,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <div {...mergedProps}>
    {@render children?.()}
  </div>
{/if}
