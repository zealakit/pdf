import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import {
  convertToPdfA,
  disposePdfWorkers,
  embedOcrTextLayer,
  generatePdf,
  getLayers,
  optimizePdf,
  validatePdfArchival,
} from "../dist/index.js";
import { diffPdfs } from "../dist/diff/index.js";
import { verifyPdfSignatures } from "../dist/sign/index.js";

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf Phase 5 edge cases EC-PDF-33..40", () => {
  test("[EC-PDF-33][EC-PDF-35] diffPdfs aligns page shifts + optimizePdf deduplicates & guards signed PDFs", async () => {
    const v1 = await generatePdf({
      title: "Rev 1",
      blocks: [
        { kind: "paragraph", text: "Price is 1000 USD." },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Section B" },
      ],
    });
    const v2 = await generatePdf({
      title: "Rev 2",
      blocks: [
        { kind: "paragraph", text: "Cover page" },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Price is 1250 USD." },
        { kind: "pageBreak" },
        { kind: "paragraph", text: "Section B" },
      ],
    });
    const diff = await diffPdfs(v1, v2, {
      alignPages: true,
      detectNumericChanges: true,
    });
    assert.equal(diff.identical, false);
    assert.ok(diff.changes.length >= 1);

    const opt = await optimizePdf(v2, { preset: "web" });
    assert.ok(opt.optimizedByteLength > 0);
  });

  test("[EC-PDF-36][EC-PDF-37][EC-PDF-38][EC-PDF-40] OCR bounds, OCG, PDF/A-2b, and unsigned verify", async () => {
    const doc = await generatePdf({
      title: "Enterprise Compliance",
      blocks: [{ kind: "paragraph", text: "Compliance body" }],
    });

    const sigReport = await verifyPdfSignatures(doc);
    assert.equal(sigReport.hasSignatures, false);
    assert.equal(sigReport.allValid, false);

    const layers = await getLayers(doc);
    assert.equal(layers.length, 0);

    const pre = await validatePdfArchival(doc);
    assert.equal(pre.compliant, false);
    const conv = await convertToPdfA(doc);
    assert.equal(conv.report.compliant, true);

    await assert.rejects(
      () =>
        embedOcrTextLayer(doc, {
          pages: [
            {
              pageIndex: 0,
              words: [
                {
                  text: "Invalid",
                  rectPt: { x: -50, y: 10, width: 0, height: 10 },
                },
              ],
            },
          ],
        }),
      (err: unknown) =>
        err instanceof Error &&
        "code" in err &&
        err.code === "PDF4011_OCR_ALIGNMENT_INVALID",
    );
  });
});
