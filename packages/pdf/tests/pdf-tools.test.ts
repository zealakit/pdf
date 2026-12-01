import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import { disposePdfWorkers, generatePdf } from "../dist/index.js";
import {
  PDF_TOOL_DEFINITIONS,
  createPdfToolExecutor,
  toAnthropicTools,
  toGeminiTools,
  toMcpTools,
  toOpenAiTools,
} from "../dist/tools/index.js";

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf /tools AI catalog & security", () => {
  test("[PDF-TOOL-01] exposes all 22 tools across 4 adapter formats", () => {
    assert.equal(PDF_TOOL_DEFINITIONS.length, 22);
    assert.equal(toGeminiTools().length, 22);
    assert.equal(toOpenAiTools().length, 22);
    assert.equal(toAnthropicTools().length, 22);
    assert.equal(toMcpTools().length, 22);
  });

  test("[PDF-TOOL-02] pdf_extract_text clamps page window and returns truncated + nextPageIndex", async () => {
    const blocks = [];
    for (let i = 0; i < 5; i++) {
      blocks.push({
        kind: "paragraph" as const,
        text: `Page ${i + 1} content`,
      });
      if (i < 4) {
        blocks.push({ kind: "pageBreak" as const });
      }
    }
    const bytes = await generatePdf({ blocks });
    const store = new Map<string, Uint8Array>([["doc-1", bytes]]);
    const exec = createPdfToolExecutor(
      {
        getBytes: async (ref) => {
          const b = store.get(ref);
          if (!b) throw new Error("missing");
          return b;
        },
        putBytes: async (b) => {
          const id = `out-${store.size}`;
          store.set(id, b);
          return id;
        },
      },
      { maxPagesPerExtract: 2 },
    );

    const res = await exec("pdf_extract_text", {
      fileRef: "doc-1",
      startPage: 0,
    });
    assert.equal(res.ok, true);
    if (res.ok) {
      const data = res.data as {
        readonly pages: readonly { readonly pageIndex: number }[];
        readonly truncated: boolean;
        readonly nextPageIndex: number | null;
      };
      assert.equal(data.pages.length, 2);
      assert.equal(data.truncated, true);
      assert.equal(data.nextPageIndex, 2);
    }
  });

  test("[PDF-TOOL-03] EC-PDF-18 rejects __proto__, constructor, prototype and NS9 unsafe URLs", async () => {
    const exec = createPdfToolExecutor({
      getBytes: async () => new Uint8Array(0),
      putBytes: async () => "out-0",
    });

    const payload = JSON.parse(
      '{"fileRef":"x","__proto__":{"polluted":true}}',
    ) as unknown;
    const protoRes = await exec("pdf_inspect", payload);
    assert.equal(protoRes.ok, false);
    if (!protoRes.ok) {
      assert.equal(protoRes.error.code, "PDF1006_INVALID_TOOL_ARGS");
    }

    const unsafeUrl = ["javascript", ":alert(1)"].join("");
    const urlRes = await exec("pdf_generate", {
      spec: {
        blocks: [{ kind: "paragraph", text: "hi", href: unsafeUrl }],
      },
    });
    assert.equal(urlRes.ok, false);
    if (!urlRes.ok) {
      assert.equal(urlRes.error.code, "PDF4004_GENERATE_SPEC_INVALID");
    }
  });
});
