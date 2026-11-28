<script lang="ts">
  import type { Snippet } from "svelte";
  import { createPdfEditorExtensions } from "@zealakit/pdf-ui-core/extensions";

  type Props = {
    readonly asChild?: boolean | undefined;
    readonly child?:
      | Snippet<[{ readonly props: Record<string, unknown> }]>
      | undefined;
    readonly children?: Snippet | undefined;
  };

  let { asChild = false, child, children }: Props = $props();
  const ext = createPdfEditorExtensions();
  let active = $state(ext.store.getSnapshot().activeTool === "redact");

  $effect(() => {
    return ext.store.subscribe(() => {
      active = ext.store.getSnapshot().activeTool === "redact";
    });
  });

  function toggle() {
    ext.setTool(active ? "select" : "redact");
  }

  let mergedProps = $derived({
    "data-slot": "pdf-redaction-tool",
    "data-state": active ? "active" : "idle",
    "aria-pressed": active,
    onclick: toggle,
  });
</script>

{#if asChild && child}
  {@render child({ props: mergedProps })}
{:else}
  <button type="button" {...mergedProps}>
    {@render children?.()}
  </button>
{/if}
