import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import {
  PdfError,
  deletePages,
  disposePdfWorkers,
  extractText,
  generatePdf,
  insertBlankPages,
  inspectPdf,
  mergePdfs,
  openPdf,
  reorderPages,
  rotatePages,
  searchText,
  splitPdf,
} from "../dist/index.js";
import { simulateWorkerTrapForWorker } from "../dist/worker-scheduler.js";

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf core & worker lifecycle", () => {
  test("[PDF-BRG-02] openPdf + await using disposes handle and rejects post-dispose calls", async () => {
    const pdfBytes = await generatePdf({
      title: "Handle Test",
      blocks: [
        { kind: "heading", level: 1, text: "Section One" },
        { kind: "paragraph", text: "Hello Tiếng Việt from Wasm!" },
      ],
    });

    let escapedDoc: Awaited<ReturnType<typeof openPdf>> | undefined;
    {
      await using doc = await openPdf(pdfBytes);
      escapedDoc = doc;
      assert.equal(doc.pageCount, 1);
      const insp = await doc.inspect();
      assert.equal(insp.pageCount, 1);
      assert.equal(insp.hasOutline, true);
    }

    await assert.rejects(
      async () => escapedDoc?.inspect(),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF1008_HANDLE_DISPOSED",
    );
  });

  test("[PDF-BRG-07] worker trap marks pinned handles PDF1004_WASM_TRAP", async () => {
    const pdfBytes = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Trap test" }],
    });
    const doc = await openPdf(pdfBytes);
    simulateWorkerTrapForWorker(0);
    await assert.rejects(
      async () => doc.inspect(),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF1004_WASM_TRAP",
    );
  });

  test("[PDF-BRG-06] AbortSignal rejects with PDF1005_ABORTED", async () => {
    const pdfBytes = await generatePdf({
      blocks: [{ kind: "paragraph", text: "Abort test" }],
    });
    const ac = new AbortController();
    ac.abort();
    await assert.rejects(
      async () => inspectPdf(pdfBytes, { signal: ac.signal }),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF1005_ABORTED",
    );
  });

  test("EC-PDF-13 pooled Node Buffer subarray + page manipulation + Vietnamese search", async () => {
    const raw = await generatePdf({
      blocks: [
        {
          kind: "paragraph",
          text: "Page 1: Cộng hòa Xã hội Chủ nghĩa Việt Nam",
        },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Page 2: Second page content" },
      ],
    });

    // Embed inside larger pooled Buffer
    const pool = Buffer.allocUnsafe(raw.byteLength + 1024);
    pool.set(raw, 256);
    const view = pool.subarray(256, 256 + raw.byteLength);

    const insp = await inspectPdf(view);
    assert.equal(insp.pageCount, 2);

    const matches = await searchText(view, {
      query: "xa hoi chu nghia",
      diacriticInsensitive: true,
    });
    assert.equal(matches.length, 1);
    assert.equal(matches[0]?.pageIndex, 0);

    const split = await splitPdf(view, [1]);
    assert.equal((await inspectPdf(split)).pageCount, 1);

    const merged = await mergePdfs([split, view]);
    assert.equal((await inspectPdf(merged)).pageCount, 3);

    const reordered = await reorderPages(view, [1, 0]);
    const reorderedText = await extractText(reordered);
    assert.ok(reorderedText[0]?.text.includes("Second page"));

    const rotated = await rotatePages(view, { 0: 90 });
    assert.equal((await inspectPdf(rotated)).pages[0]?.rotation, 90);

    const withBlank = await insertBlankPages(view, [0]);
    assert.equal((await inspectPdf(withBlank)).pageCount, 3);

    const deleted = await deletePages(withBlank, [1]);
    assert.equal((await inspectPdf(deleted)).pageCount, 2);
  });

  test("EC-PDF-01/03 rejects empty and non-PDF payloads", async () => {
    await assert.rejects(
      async () => inspectPdf(new Uint8Array([1, 2, 3])),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF1001_EMPTY_OR_TRUNCATED",
    );
    await assert.rejects(
      async () => inspectPdf(new TextEncoder().encode("NOT_A_PDF_HEADER")),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF2005_INVALID_HEADER",
    );
  });
});
