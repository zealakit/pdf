import assert from "node:assert/strict";
import { after, describe, test } from "node:test";

import { disposePdfWorkers } from "../dist/index.js";
import { loadMdxPipeline, resetLazyPipelines } from "../dist/lazy.js";
import {
  convertMdxToPdfWithReport,
  convertPdfToMdx,
  escapeMdxText,
} from "../dist/mdx/index.js";
import { parseMdxAst } from "../dist/mdx/parser.js";
import { parseMarkdownToBlocks } from "../dist/markdown/index.js";
import { disposeRenderWasm } from "../dist/render/index.js";
import {
  PDF_TOOL_DEFINITIONS,
  createPdfToolExecutor,
  toMcpTools,
} from "../dist/tools/index.js";

after(async () => {
  resetLazyPipelines();
  disposeRenderWasm();
  await disposePdfWorkers();
});

describe("@zealakit/pdf/mdx pipeline & safety guards", () => {
  test("compiles frontmatter + Markdown + JSX components and exports back to valid MDX", async () => {
    const mdx = [
      "---",
      'title: "Quarterly Architecture Review"',
      "author: Zealakit",
      "keywords: [mdx, pdf, security]",
      "---",
      "",
      "# Executive Summary",
      "",
      '<Callout type="info">',
      "Zero arbitrary JS execution.",
      "</Callout>",
      "",
      "<PageBreak />",
      "",
      "Second page content.",
    ].join("\n");

    const compiled = await convertMdxToPdfWithReport(mdx, {
      includeFrontmatterHeader: true,
    });
    assert.ok(compiled.bytes.byteLength > 200);
    assert.equal(compiled.pageCount, 2);
    assert.equal(
      compiled.frontmatter["title"],
      "Quarterly Architecture Review",
    );
    assert.deepEqual(compiled.frontmatter["keywords"], [
      "mdx",
      "pdf",
      "security",
    ]);

    const exported = await convertPdfToMdx(compiled.bytes);
    assert.match(exported.mdx, /Executive Summary/);
    assert.match(exported.mdx, /Second page content/);
  });

  test("never executes JSX expressions or ESM imports and respects expressionPolicy", async () => {
    const hostile = [
      'import fs from "node:fs";',
      "",
      "{process.exit(1)}",
      "",
      "Safe body.",
    ].join("\n");

    const inert = await convertMdxToPdfWithReport(hostile, {
      expressionPolicy: "inert-text",
    });
    assert.ok(inert.warnings.length >= 2);
    assert.ok(inert.bytes.byteLength > 100);

    await assert.rejects(
      () => convertMdxToPdfWithReport(hostile, { expressionPolicy: "reject" }),
      /rejected/i,
    );
  });

  test("enforces maxRecursionDepth and maxMarkupBytes limits", async () => {
    const deep = `${"<Callout>\n".repeat(70)}deep${"\n</Callout>".repeat(70)}`;
    await assert.rejects(
      () =>
        convertMdxToPdfWithReport(deep, {
          limits: { maxRecursionDepth: 64 },
        }),
      /maxRecursionDepth/i,
    );

    await assert.rejects(
      () =>
        convertMdxToPdfWithReport("hello", {
          limits: { maxMarkupBytes: 3 },
        }),
      /maxMarkupBytes/i,
    );
  });

  test("lazy loader and AI tools mdx_to_pdf / pdf_to_mdx work end-to-end", async () => {
    const mod = await loadMdxPipeline();
    assert.equal(typeof mod.convertMdxToPdf, "function");

    const store = new Map<string, Uint8Array>();
    const exec = createPdfToolExecutor({
      getBytes: async (ref) => {
        const b = store.get(ref);
        if (!b) throw new Error(`Missing ${ref}`);
        return b;
      },
      putBytes: async (b) => {
        const ref = `pdf-${store.size + 1}`;
        store.set(ref, b);
        return ref;
      },
    });

    const gen = await exec("mdx_to_pdf", {
      mdx: "# Tool MDX\n\nHello from MDX tool.",
    });
    assert.equal(gen.ok, true);
    const genData = gen.data as Record<string, unknown> | undefined;
    const outRef = String(genData?.["outputRef"]);
    const back = await exec("pdf_to_mdx", { fileRef: outRef });
    assert.equal(back.ok, true);
    const backData = back.data as Record<string, unknown> | undefined;
    assert.match(String(backData?.["mdx"]), /Tool MDX/);
  });

  test("regression: parseMarkdownToBlocks handles #hashtag without hanging and keeps backticks intact across emphasis", () => {
    const blocks = parseMarkdownToBlocks(
      "#hashtag without space\n####### seven hashes\n# Real Heading\n\nUse `foo_bar` and `baz_qux` with _a `b_c` d_.",
    );
    assert.equal(blocks[0]?.kind, "paragraph");
    assert.equal(blocks[1]?.kind, "heading");
    assert.equal(blocks[2]?.kind, "paragraph");
    if (blocks[2]?.kind === "paragraph" && blocks[2].runs) {
      const codeRuns = blocks[2].runs.filter((r) => r.code).map((r) => r.text);
      assert.deepEqual(codeRuns, ["foo_bar", "baz_qux", "b_c"]);
    } else {
      assert.fail("Expected paragraph with runs");
    }
  });

  test("regression: parseMdxAst buffers fenced code blocks verbatim without matching ESM/JSX/expressions", () => {
    const mdx = [
      "```tsx",
      'import React from "react";',
      "<Callout>",
      "{dangerous()}",
      "</Callout>",
      "```",
      "",
      "~~~js",
      "export const x = { a: 1 };",
      "~~~",
    ].join("\n");
    const warnings: string[] = [];
    const ast = parseMdxAst(mdx, {
      maxRecursionDepth: 16,
      expressionPolicy: "reject",
      warnings,
    });
    assert.equal(warnings.length, 0);
    assert.equal(ast.length, 1);
    assert.equal(ast[0]?.kind, "markdown");
    if (ast[0]?.kind === "markdown") {
      assert.match(ast[0].content, /import React from "react"/);
      assert.match(ast[0].content, /export const x = \{ a: 1 \}/);
    }
  });

  test("regression: escapeMdxText preserves YAML frontmatter and inline code spans", () => {
    const input = [
      "---",
      'title: "<Draft> {v1}"',
      "---",
      "",
      "Inline `<Box foo={1}>` stays untouched while {bar} and <Tag> are escaped.",
      "```tsx",
      "<Keep foo={bar} />",
      "```",
    ].join("\n");
    const escaped = escapeMdxText(input);
    assert.match(escaped, /^---\ntitle: "<Draft> \{v1\}"\n---/);
    assert.match(
      escaped,
      /Inline `<Box foo=\{1\}>` stays untouched while \\\{bar\\\} and \\<Tag> are escaped\./,
    );
    assert.match(escaped, /```tsx\n<Keep foo=\{bar\} \/>\n```/);
  });

  test("regression: maxBlocks counts nested children recursively", async () => {
    const nested = [
      "<Callout>",
      "Para 1",
      "",
      "Para 2",
      "",
      "Para 3",
      "</Callout>",
    ].join("\n");
    await assert.rejects(
      () =>
        convertMdxToPdfWithReport(nested, {
          limits: { maxBlocks: 3 },
        }),
      /exceeding maxBlocks/i,
    );
  });

  test("regression: FORBIDDEN_PROP_KEYS is case-insensitive", () => {
    const warnings: string[] = [];
    const ast = parseMdxAst(
      '<Badge label="ok" dangerouslySetInnerHTML="x" DANGEROUSLYSETINNERHTML="y" SrcDoc="z" FormAction="w" CONSTRUCTOR="c" onClick="bad" />',
      {
        maxRecursionDepth: 16,
        expressionPolicy: "inert-text",
        warnings,
      },
    );
    assert.equal(ast.length, 1);
    assert.equal(ast[0]?.kind, "component");
    if (ast[0]?.kind === "component") {
      assert.deepEqual(Object.keys(ast[0].node.props), ["label"]);
    }
  });

  test("regression: pdf_to_mdx and mdx_to_pdf schemas, MCP annotations, and length bounds", async () => {
    const pdfToMdxDef = PDF_TOOL_DEFINITIONS.find(
      (t) => t.name === "pdf_to_mdx",
    );
    assert.ok(pdfToMdxDef);
    const props = pdfToMdxDef.inputSchema["properties"] as Record<
      string,
      Record<string, unknown>
    >;
    assert.equal(props["startPage"]?.["minimum"], 0);
    assert.equal(props["endPage"]?.["minimum"], 0);

    const mcp = toMcpTools();
    const mcpPdfToMdx = mcp.find((t) => t.name === "pdf_to_mdx");
    const mcpMdxToPdf = mcp.find((t) => t.name === "mdx_to_pdf");
    assert.equal(mcpPdfToMdx?.annotations.readOnlyHint, true);
    assert.equal(mcpPdfToMdx?.annotations.destructiveHint, false);
    assert.equal(mcpMdxToPdf?.annotations.readOnlyHint, false);
    assert.equal(mcpMdxToPdf?.annotations.destructiveHint, false);

    const exec = createPdfToolExecutor({
      getBytes: async () => new Uint8Array(),
      putBytes: async () => "ref-1",
    });
    const emptyRes = await exec("mdx_to_pdf", { mdx: "" });
    assert.equal(emptyRes.ok, false);
    assert.equal(emptyRes.error?.code, "PDF1006_INVALID_TOOL_ARGS");

    const hugeRes = await exec("mdx_to_pdf", {
      mdx: "a".repeat(2_097_153),
    });
    assert.equal(hugeRes.ok, false);
    assert.equal(hugeRes.error?.code, "PDF1006_INVALID_TOOL_ARGS");
  });
});
