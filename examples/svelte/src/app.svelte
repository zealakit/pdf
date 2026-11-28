<script lang="ts">
  import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-svelte";
</script>

<main>
  <h1>@zealakit/pdf — Svelte 5 Headless Viewer</h1>
  <PdfRoot pageCount={3}>
    <PdfToolbar>Toolbar</PdfToolbar>
    <PdfViewport>
      <PdfPage pageIndex={0}>Page 1</PdfPage>
      <PdfPage pageIndex={1}>Page 2</PdfPage>
    </PdfViewport>
  </PdfRoot>
</main>
