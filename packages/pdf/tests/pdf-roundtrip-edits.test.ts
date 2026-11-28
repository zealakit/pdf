import assert from "node:assert/strict";
import test from "node:test";
import {
  generatePdf,
  getAnnotations,
  getPageImages,
  inspectPdf,
  openPdf,
  PdfError,
} from "../dist/index.js";
import { createPdfToolExecutor } from "../dist/tools/index.js";

test("[PDF-MAN-07] round-trip getAnnotations, upsert by id, metadata, and delete", async () => {
  const basePdf = await generatePdf({
    title: "RoundTrip Base",
    blocks: [{ kind: "paragraph", text: "Confidential clause." }],
  });

  const doc1 = await openPdf(basePdf);
  let edited1: Uint8Array;
  try {
    edited1 = await doc1.applyEditsAndExport({
      annotations: [
        {
          kind: "note",
          id: "rt-note-1",
          pageUid: "p0",
          pageIndex: 0,
          pointPt: { x: 80, y: 700 },
          content: "First pass",
          color: "#facc15",
        },
      ],
      metadata: { title: "Updated Title" },
    });
  } finally {
    await doc1.dispose();
  }

  const insp = await inspectPdf(edited1);
  assert.equal(insp.existingAnnotationCount, 1);
  assert.equal(insp.metadata.title, "Updated Title");

  const anns = await getAnnotations(edited1);
  assert.equal(anns.length, 1);
  assert.equal(anns[0]?.id, "rt-note-1");

  const imgs = await getPageImages(edited1);
  assert.equal(imgs.length, 0);

  const doc2 = await openPdf(edited1);
  let edited2: Uint8Array;
  try {
    edited2 = await doc2.applyEditsAndExport({
      deleteAnnotationIds: ["rt-note-1"],
    });
  } finally {
    await doc2.dispose();
  }

  const annsAfter = await getAnnotations(edited2);
  assert.equal(annsAfter.length, 0);
});

test("[PDF-MAN-08] [PDF-MAN-09] explicit incremental rejects redactions (PDF4005) and rotations (PDF4006)", async () => {
  const basePdf = await generatePdf({
    blocks: [{ kind: "paragraph", text: "Secret 123-45-6789" }],
  });

  const doc = await openPdf(basePdf);
  try {
    await assert.rejects(
      () =>
        doc.applyEditsAndExport({
          saveMode: "incremental",
          redactions: [
            {
              pageIndex: 0,
              rectsPt: [{ x: 40, y: 700, width: 200, height: 24 }],
            },
          ],
        }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4005_INCREMENTAL_REDACTION_UNSUPPORTED",
    );

    await assert.rejects(
      () =>
        doc.applyEditsAndExport({
          saveMode: "incremental",
          pageRotations: { 0: 90 },
        }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
    );
  } finally {
    await doc.dispose();
  }
});

test("[PDF-TOOL-01] pdf_apply_edits tool executes cleanly and returns saveModeUsed", async () => {
  const basePdf = await generatePdf({
    blocks: [{ kind: "paragraph", text: "Tool edit target" }],
  });
  const store = new Map<string, Uint8Array>([["doc_1", basePdf]]);
  let seq = 1;
  const exec = createPdfToolExecutor({
    getBytes: async (ref) => {
      const b = store.get(ref);
      if (!b) throw new Error("Missing ref");
      return b;
    },
    putBytes: async (bytes) => {
      const ref = `out_${seq++}`;
      store.set(ref, bytes);
      return ref;
    },
  });

  const res = await exec("pdf_apply_edits", {
    fileRef: "doc_1",
    metadata: { title: "Tool Edited" },
    saveMode: "rewrite",
  });
  assert.equal(res.ok, true);
  if (res.ok) {
    const data = res.data as {
      readonly saveModeUsed: string;
      readonly outputRef: string;
    };
    assert.equal(data.saveModeUsed, "rewrite");
    assert.ok(store.has(data.outputRef));
  }
});
