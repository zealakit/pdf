import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import {
  convertToPdfA,
  disposePdfWorkers,
  embedOcrTextLayer,
  extractText,
  generatePdf,
  getLayers,
  validatePdfArchival,
} from "../dist/index.js";
import { createPdfToolExecutor, toMcpTools } from "../dist/tools/index.js";

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf OCR, OCG layers, PDF/A-2b, and MCP annotations", () => {
  test("[EC-PDF-36] embedOcrTextLayer makes scanned PDF searchable and rejects out-of-bounds", async () => {
    const basePdf = await generatePdf({
      title: "Scan Stub",
      blocks: [{ kind: "paragraph", text: " " }],
    });

    await assert.rejects(
      () =>
        embedOcrTextLayer(basePdf, {
          pages: [
            {
              pageIndex: 0,
              words: [
                {
                  text: "BadBox",
                  rectPt: { x: 9000, y: 9000, width: 40, height: 12 },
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

    const ocrPdf = await embedOcrTextLayer(basePdf, {
      pages: [
        {
          pageIndex: 0,
          words: [
            {
              text: "Biên bản nghiệm thu",
              rectPt: { x: 72, y: 700, width: 160, height: 16 },
              confidence: 0.99,
            },
          ],
        },
      ],
    });

    const pages = await extractText(ocrPdf);
    const allText = pages.map((p) => p.text).join("\n");
    assert.ok(allText.includes("Biên bản nghiệm thu"));
  });

  test("[EC-PDF-37] getLayers, validatePdfArchival, convertToPdfA, and 18 /tools", async () => {
    const basePdf = await generatePdf({
      title: "Archival Doc",
      blocks: [{ kind: "paragraph", text: "Contract body" }],
    });

    const layers = await getLayers(basePdf);
    assert.deepEqual(layers, []);

    const preReport = await validatePdfArchival(basePdf);
    assert.equal(preReport.profile, "PDF/A-2b");
    assert.equal(preReport.compliant, false);

    const converted = await convertToPdfA(basePdf);
    assert.equal(converted.report.compliant, true);
    assert.equal(converted.report.violations.length, 0);

    const mcp = toMcpTools();
    assert.equal(mcp.length, 20);
    assert.equal(
      mcp.find((t) => t.name === "pdf_inspect")?.annotations.readOnlyHint,
      true,
    );

    const store = new Map<string, Uint8Array>([["doc-1", basePdf]]);
    const exec = createPdfToolExecutor(
      {
        getBytes: async (ref) => {
          const b = store.get(ref);
          if (!b) throw new Error(`Missing ${ref}`);
          return b;
        },
        putBytes: async (b) => {
          const id = `out-${store.size + 1}`;
          store.set(id, b);
          return id;
        },
      },
      {},
    );
    const valRes = await exec("pdf_validate_archival", {
      fileRef: "doc-1",
      convert: true,
    });
    assert.equal(valRes.ok, true);
  });
});
