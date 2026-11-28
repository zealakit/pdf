import assert from "node:assert/strict";
import test from "node:test";
import {
  exportDocumentToPdf,
  exportTableToPdf,
  extractText,
  inspectPdf,
  PdfError,
} from "../dist/index.js";

test("[PDF-PLUG-01] [PDF-MAN-10] exportDocumentToPdf maps standalone rich blocks with Vietnamese runs", async () => {
  const source = {
    heading: "Báo cáo Tài chính",
    items: ["Doanh thu tăng 20%", "Chi phí giảm 5%"],
  };

  const pdfBytes = await exportDocumentToPdf(source, {
    toGenerateSpec: (doc) => ({
      title: doc.heading,
      headerText: "Standalone Report — Page {{page}}/{{totalPages}}",
      blocks: [
        { kind: "heading", level: 1, text: doc.heading, keepWithNext: true },
        {
          kind: "paragraph",
          text: "",
          runs: [
            { text: "Summary: ", bold: true },
            {
              text: "Tiếng Việt chuẩn xác",
              italic: true,
              underline: true,
              linkUrl: "https://example.com",
            },
          ],
        },
        {
          kind: "blockquote",
          text: "Approved by independent audit.",
        },
        {
          kind: "list",
          ordered: true,
          items: doc.items.map((t) => ({ text: t })),
        },
      ],
    }),
  });

  const insp = await inspectPdf(pdfBytes);
  assert.equal(insp.pageCount, 1);
  const pages = await extractText(pdfBytes);
  assert.ok(pages[0]?.text.includes("Tiếng Việt chuẩn xác"));
});

test("[PDF-PLUG-01] exportDocumentToPdf rejects unsafe linkUrl (NS9)", async () => {
  await assert.rejects(
    () =>
      exportDocumentToPdf(
        {},
        {
          toGenerateSpec: () => ({
            blocks: [
              {
                kind: "paragraph",
                text: "",
                runs: [{ text: "bad", linkUrl: `${"java"}script:alert(1)` }],
              },
            ],
          }),
        },
      ),
    (err: unknown) =>
      err instanceof PdfError && err.code === "PDF4004_GENERATE_SPEC_INVALID",
  );
});

test("[PDF-PLUG-02] [PDF-MAN-11] exportTableToPdf streams rows in bounded chunks with wideTableStrategy split-columns", async () => {
  const cols = Array.from({ length: 10 }, (_, i) => ({
    key: `c${i}`,
    header: `Col ${i}`,
    widthPt: 110,
    pinned: i === 0,
  }));

  async function* generateRows() {
    for (let r = 0; r < 1200; r++) {
      const rec: Record<string, string> = {};
      for (let c = 0; c < 10; c++) {
        rec[`c${c}`] = `R${r}-C${c}`;
      }
      yield rec;
    }
  }

  const bytes = await exportTableToPdf(
    { name: "Streamed Dataset" },
    {
      getTitle: (s) => s.name,
      getColumns: () => cols,
      getRows: () => generateRows(),
    },
    {
      chunkSize: 300,
      wideTableStrategy: "split-columns",
      pinnedColumnCount: 1,
      repeatHeader: true,
    },
  );

  const insp = await inspectPdf(bytes);
  assert.ok(
    insp.pageCount >= 20,
    `Expected multi-page split output, got ${insp.pageCount}`,
  );
});
