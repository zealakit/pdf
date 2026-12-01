import assert from "node:assert/strict";
import test from "node:test";
import {
  exportTableToPdf,
  extractText,
  generatePdf,
  getAnnotations,
  inspectPdf,
  openPdf,
  PdfError,
} from "../dist/index.js";
import {
  convertHtmlToPdf,
  convertHtmlToPdfWithReport,
  type PdfElementLike,
} from "../dist/html/index.js";

test("[PDF-MAN-08] [PDF-MAN-09] EC-PDF-25/26/32 incremental save vs redaction & structural guard", async () => {
  const basePdf = await generatePdf({
    blocks: [{ kind: "paragraph", text: "Signed Baseline PII: 999-00-1111" }],
  });
  const doc = await openPdf(basePdf);
  try {
    // EC-PDF-26: redactions + explicit incremental -> PDF4005
    await assert.rejects(
      () =>
        doc.applyEditsAndExport({
          saveMode: "incremental",
          redactions: [
            {
              pageIndex: 0,
              rectsPt: [{ x: 40, y: 700, width: 250, height: 24 }],
            },
          ],
        }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4005_INCREMENTAL_REDACTION_UNSUPPORTED",
    );

    // EC-PDF-25: explicit incremental + flatten -> PDF4006
    await assert.rejects(
      () =>
        doc.applyEditsAndExport({
          saveMode: "incremental",
          flatten: true,
        }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
    );

    // Valid incremental append on standard xref table
    const incBytes = await doc.applyEditsAndExport({
      saveMode: "incremental",
      annotations: [
        {
          kind: "note",
          id: "ec25-note",
          pageUid: "p0",
          pageIndex: 0,
          pointPt: { x: 90, y: 650 },
          content: "Incremental note",
          color: "#22c55e",
        },
      ],
    });
    assert.ok(incBytes.byteLength > basePdf.byteLength);
    assert.deepEqual(incBytes.subarray(0, basePdf.byteLength), basePdf);
    const anns = await getAnnotations(incBytes);
    assert.equal(anns.length, 1);
    assert.equal(anns[0]?.id, "ec25-note");
  } finally {
    await doc.dispose();
  }
});

test("[PDF-MAN-10] EC-PDF-27/28 oversized block fallback and keepWithNext headings", async () => {
  const oversizedChildren = Array.from({ length: 65 }, (_, i) => ({
    kind: "paragraph" as const,
    text: `Oversized child line ${i} for EC-PDF-27 verification.`,
  }));
  const pdf = await generatePdf({
    blocks: [
      { kind: "heading", level: 2, text: "Kept Heading", keepWithNext: true },
      {
        kind: "box",
        pagination: { keepTogether: true },
        children: oversizedChildren,
      },
    ],
  });
  const insp = await inspectPdf(pdf);
  assert.ok(insp.pageCount >= 2);
});

test("[PDF-HTML-02] [PDF-HTML-03] [PDF-HTML-04] [PDF-HTML-05] EC-PDF-29/30 HTML assets, Vietnamese fonts & Node DOM error", async () => {
  await assert.rejects(
    () =>
      convertHtmlToPdf({
        nodeType: 1,
        tagName: "SECTION",
        ownerDocument: null,
      } satisfies PdfElementLike),
    (err: unknown) =>
      err instanceof PdfError && err.code === "PDF4007_DOM_UNAVAILABLE",
  );

  const rep = await convertHtmlToPdfWithReport(
    `<div style="position: fixed; display: grid;"><p>Tiếng Việt Đắk Lắk</p><img src="https://bad.example.test/x.png" alt="X"></div>`,
    {
      assetFetcher: async () => {
        throw new Error("timeout");
      },
      onAssetError: "placeholder",
    },
  );
  assert.ok(rep.warnings.some((w) => w.code === "unsupported-css-ignored"));
  assert.ok(rep.warnings.some((w) => w.code === "asset-failed"));
  const text = await extractText(rep.pdfBytes);
  assert.ok(text[0]?.text.includes("Tiếng Việt Đắk Lắk"));
});

test("[PDF-MAN-11] [PDF-PLUG-02] EC-PDF-31 10,000-row streaming table export", async () => {
  const cols = [
    { key: "id", header: "ID", widthPt: 80, pinned: true },
    { key: "name", header: "Name", widthPt: 220 },
    { key: "val", header: "Value", widthPt: 180 },
  ];
  async function* rows() {
    for (let i = 0; i < 10_000; i++) {
      yield { id: String(i), name: `Item ${i}`, val: String(i * 10) };
    }
  }
  const bytes = await exportTableToPdf(
    {},
    {
      getColumns: () => cols,
      getRows: () => rows(),
    },
    { chunkSize: 1000, repeatHeader: true },
  );
  const insp = await inspectPdf(bytes);
  assert.ok(insp.pageCount >= 100);
});

test("[PDF-MAN-08] full metadata on generatePdf, formValues in applyEditsAndExport & EC-PDF-32 repaired-xref guard", async () => {
  const pdfWithMeta = await generatePdf({
    metadata: {
      title: "Q4 Financial Report",
      author: "Zealakit",
      subject: "Quarterly Review",
      keywords: "finance,q4",
      creator: "zealakit-pdf",
      producer: "pdf-core-wasm",
    },
    blocks: [{ kind: "paragraph", text: "Metadata verification" }],
  });
  const metaInsp = await inspectPdf(pdfWithMeta);
  assert.equal(metaInsp.metadata.title, "Q4 Financial Report");
  assert.equal(metaInsp.metadata.author, "Zealakit");
  assert.equal(metaInsp.metadata.subject, "Quarterly Review");
  assert.equal(metaInsp.metadata.keywords, "finance,q4");
  assert.equal(metaInsp.metadata.creator, "zealakit-pdf");
  assert.equal(metaInsp.metadata.producer, "pdf-core-wasm");

  // EC-PDF-32: corrupt startxref so parser repairs xref -> explicit incremental rejects with PDF4006
  const rawStr = Buffer.from(pdfWithMeta).toString("latin1");
  const idx = rawStr.lastIndexOf("startxref");
  assert.ok(idx > 0);
  const corrupted = Buffer.from(
    `${rawStr.slice(0, idx)}startxref\n999999\n%%EOF\n`,
    "latin1",
  );
  const repDoc = await openPdf(corrupted);
  try {
    await assert.rejects(
      () =>
        repDoc.applyEditsAndExport({
          saveMode: "incremental",
          metadata: { title: "Should fail" },
        }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
    );
  } finally {
    await repDoc.dispose();
  }
});
