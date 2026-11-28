import assert from "node:assert/strict";
import { after, describe, test } from "node:test";
import { build } from "esbuild";

import {
  PdfError,
  disposePdfWorkers,
  generatePdf,
  openPdf,
} from "../dist/index.js";
import {
  registerPdfRasterizerAdapter,
  renderPage,
  renderPages,
} from "../dist/render/index.js";
import { createPdfToolExecutor } from "../dist/tools/index.js";

after(async () => {
  registerPdfRasterizerAdapter(null);
  await disposePdfWorkers();
});

describe("@zealakit/pdf/render & bundle isolation", () => {
  test("[PDF-TOP-02] root @zealakit/pdf bundle excludes render & pdf_render_wasm completely", async () => {
    const out = await build({
      stdin: {
        contents: `import { inspectPdf, extractText } from "@zealakit/pdf"; console.log(inspectPdf, extractText);`,
        resolveDir: process.cwd(),
        loader: "ts",
      },
      bundle: true,
      write: false,
      format: "esm",
      platform: "browser",
    });
    const code = out.outputFiles[0]?.text ?? "";
    assert.equal(code.includes("pdf_render_wasm"), false);
    assert.equal(code.includes("registerPdfRasterizerAdapter"), false);
  });

  test("[PDF-REN-02] EC-PDF-08 rejects 400% zoom A0 with PDF5002 unless tiled with clipRectPt", async () => {
    const a0Pdf = await generatePdf({
      pageSize: { widthPt: 4210, heightPt: 5950 },
      blocks: [{ kind: "paragraph", text: "Large A0 sheet" }],
    });

    await assert.rejects(
      async () => renderPage(a0Pdf, 0, { scale: 4.0 }),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF5002_CANVAS_AREA_EXCEEDED",
    );

    const tile = await renderPage(a0Pdf, 0, {
      scale: 1.0,
      format: "png",
      clipRectPt: { x: 0, y: 0, width: 400, height: 400 },
    });
    assert.equal(tile.format, "png");
    assert.equal(tile.widthPx, 400);
    assert.equal(tile.heightPx, 400);
  });

  test("renderPages AsyncIterable, PdfRasterizerAdapter, and pdf_render_pages AI tool", async () => {
    const pdf = await generatePdf({
      blocks: [
        { kind: "paragraph", text: "Page 1" },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Page 2" },
      ],
    });

    await using doc = await openPdf(pdf);
    const streamed: number[] = [];
    for await (const page of renderPages(doc, [0, 1], {
      format: "webp",
      maxDimension: 512,
    })) {
      streamed.push(page.pageIndex);
      assert.equal(page.format, "webp");
    }
    assert.deepEqual(streamed, [0, 1]);

    const store = new Map<string, Uint8Array>([["doc", pdf]]);
    const exec = createPdfToolExecutor({
      getBytes: async (ref) => {
        const b = store.get(ref);
        if (!b) throw new Error("missing");
        return b;
      },
      putBytes: async (b) => {
        const k = `img-${store.size}`;
        store.set(k, b);
        return k;
      },
    });
    const res = await exec("pdf_render_pages", {
      fileRef: "doc",
      pages: [0],
      format: "webp",
      includeBase64: true,
    });
    assert.equal(res.ok, true);

    registerPdfRasterizerAdapter({
      async renderPage(_bytes, pageIndex) {
        return {
          format: "png",
          pageIndex,
          widthPx: 10,
          heightPx: 10,
          data: new Uint8Array([137, 80, 78, 71]),
          mimeType: "image/png",
        };
      },
    });
    const custom = await renderPage(pdf, 0, { format: "png" });
    assert.equal(custom.widthPx, 10);
    registerPdfRasterizerAdapter(null);
  });
});
