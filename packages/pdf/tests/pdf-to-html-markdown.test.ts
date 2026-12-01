import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import { disposePdfWorkers, generatePdf, openPdf } from "../dist/index.js";
import { convertHtmlToPdf, convertPdfToHtml } from "../dist/html/index.js";
import { convertPdfToMarkdown } from "../dist/markdown/index.js";
import {
  PDF_TOOL_DEFINITIONS,
  createPdfToolExecutor,
  toMcpTools,
} from "../dist/tools/index.js";

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf PDF-to-HTML & PDF-to-Markdown", () => {
  test("[PDF-HTML-07][PDF-HTML-08][EC-PDF-41] convertPdfToHtml supports semantic & layout modes and escapes HTML/XSS", async () => {
    const pdfBytes = await generatePdf({
      title: "Security <Test> & Report",
      blocks: [
        {
          kind: "heading",
          level: 1,
          text: "Overview <script>alert(1)</script>",
        },
        {
          kind: "paragraph",
          text: "Paragraph with <b>tags</b> & Vietnamese Tiếng Việt.",
        },
        {
          kind: "table",
          headers: ["Key", "Value"],
          rows: [["Status", "OK"]],
        },
      ],
    });

    const semantic = await convertPdfToHtml(pdfBytes, {
      mode: "semantic",
      standalone: true,
    });
    assert.equal(semantic.pageCount, 1);
    assert.ok(semantic.html.includes("<!DOCTYPE html>"));
    assert.ok(!semantic.html.includes("<script>alert(1)</script>"));
    assert.ok(semantic.html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert.ok(semantic.html.includes("<table>"));

    const layout = await convertPdfToHtml(pdfBytes, {
      mode: "layout",
      includeStyles: true,
    });
    assert.ok(layout.html.includes('data-pdf-export="layout"'));
    assert.ok(layout.css.includes(".pdf-page"));

    await assert.rejects(
      () => convertPdfToHtml(pdfBytes, { classPrefix: 'bad"onclick=1' }),
      (err: unknown) =>
        err instanceof Error &&
        "code" in err &&
        err.code === "PDF1006_INVALID_TOOL_ARGS",
    );
  });

  test("[PDF-MD-01][PDF-MD-02][PDF-MD-03][EC-PDF-42][EC-PDF-46] convertPdfToMarkdown reconstructs GFM tables once and supports handle reuse", async () => {
    const pdfBytes = await convertHtmlToPdf(
      `
      <h1>Quarterly Metrics</h1>
      <p>Summary of regional sales.</p>
      <table>
        <thead><tr><th>Region</th><th>Amount</th></tr></thead>
        <tbody><tr><td>APAC</td><td>4200</td></tr></tbody>
      </table>
      `,
      { title: "Q4 Metrics" },
    );

    const handle = await openPdf(pdfBytes);
    try {
      const md = await convertPdfToMarkdown(handle, {
        includeFrontmatter: true,
        includePageMarkers: true,
      });
      assert.equal(md.pageCount, 1);
      assert.ok(md.markdown.includes("<!-- page: 1 -->"));
      assert.ok(md.markdown.includes("| Region | Amount |"));
      assert.equal(md.markdown.split("4200").length - 1, 1);
      assert.equal(md.frontmatter?.["pageCount"], 1);
      // Verify caller-owned handle stays open after convertPdfToMarkdown
      const insp = await handle.inspect();
      assert.equal(insp.pageCount, 1);
    } finally {
      await handle.dispose();
    }

    // Node pooled Buffer with non-zero byteOffset (EC-PDF-13)
    const slab = new Uint8Array(pdfBytes.byteLength + 32);
    slab.set(pdfBytes, 16);
    const sliced = Buffer.from(slab.buffer, 16, pdfBytes.byteLength);
    const mdFromBuf = await convertPdfToMarkdown(sliced);
    assert.ok(mdFromBuf.markdown.includes("Quarterly Metrics"));
  });

  test("[PDF-TOOL-01][PDF-TOOL-02][PDF-TOOL-05] 22-tool catalog executes pdf_to_markdown and pdf_to_html with MCP readOnlyHint", async () => {
    assert.equal(PDF_TOOL_DEFINITIONS.length, 22);
    const mcp = toMcpTools(PDF_TOOL_DEFINITIONS);
    const mdTool = mcp.find((t) => t.name === "pdf_to_markdown");
    const htmlTool = mcp.find((t) => t.name === "pdf_to_html");
    assert.equal(mdTool?.annotations.readOnlyHint, true);
    assert.equal(htmlTool?.annotations.readOnlyHint, true);

    const pdfBytes = await generatePdf({
      title: "Agent Brief",
      blocks: [
        { kind: "heading", level: 1, text: "Executive Brief" },
        { kind: "paragraph", text: "Clean Markdown and HTML tool output." },
      ],
    });

    const store = new Map<string, Uint8Array>([["doc_1", pdfBytes]]);
    let seq = 1;
    const executor = createPdfToolExecutor({
      getBytes: async (ref) => {
        const b = store.get(ref);
        if (!b) throw new Error(`Missing ${ref}`);
        return b;
      },
      putBytes: async (bytes) => {
        const ref = `out_${seq++}`;
        store.set(ref, bytes);
        return ref;
      },
    });

    const mdRes = await executor("pdf_to_markdown", {
      fileRef: "doc_1",
      pages: [0],
    });
    assert.equal(mdRes.ok, true);
    if (mdRes.ok) {
      const data = mdRes.data as { readonly markdown: string };
      assert.ok(data.markdown.includes("Executive Brief"));
    }

    const htmlRes = await executor("pdf_to_html", {
      fileRef: "doc_1",
      pages: [0],
      storeAsArtifact: true,
    });
    assert.equal(htmlRes.ok, true);
    if (htmlRes.ok) {
      const data = htmlRes.data as { readonly outputRef?: string };
      assert.ok(typeof data.outputRef === "string");
      const rawBytes = store.get(data.outputRef);
      assert.ok(rawBytes !== undefined);
      const storedHtml = new TextDecoder().decode(rawBytes);
      assert.ok(storedHtml.includes("Executive Brief"));
    }
  });
});
