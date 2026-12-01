import assert from "node:assert/strict";
import { describe, test } from "node:test";

import {
  convertToPdfA,
  generatePdf,
  openPdf,
  PdfError,
  validatePdfArchival,
} from "../dist/index.js";
import { diffPdfs } from "../dist/diff/index.js";
import { convertHtmlToPdfWithReport } from "../dist/html/index.js";
import { convertLatexToPdf } from "../dist/latex/index.js";
import { convertMarkdownToPdfWithReport } from "../dist/markdown/index.js";
import { isBlockedPrivateHost } from "../dist/net-safety.js";
import { renderPage } from "../dist/render/index.js";
import { createPdfSession } from "../dist/session/index.js";
import {
  createPkcs12Signer,
  unwrapRfc3161TimeStampToken,
} from "../dist/sign/index.js";
import {
  createPdfToolExecutor,
  PDF_TOOL_DEFINITIONS,
  toMcpTools,
} from "../dist/tools/index.js";

describe("Phase 8 Post-MVP Hardening (EC-PDF-52..EC-PDF-56)", () => {
  test("[EC-PDF-52] blocks SSRF hosts in HTML/LaTeX, parses Markdown styles, and hardens diff", async () => {
    assert.equal(isBlockedPrivateHost("fdic.gov"), false);
    assert.equal(isBlockedPrivateHost("fc2.com"), false);
    assert.equal(isBlockedPrivateHost("[::ffff:7f00:1]"), true);
    assert.equal(isBlockedPrivateHost("[::1]"), true);
    assert.equal(isBlockedPrivateHost("fc00::1"), true);

    const htmlRes = await convertHtmlToPdfWithReport(
      '<p>Hi</p><img src="http://169.254.169.254/latest/meta-data" alt="ssrf">',
      { onAssetError: "placeholder" },
    );
    assert.ok(
      htmlRes.warnings.some((w) => w.target?.includes("169.254.169.254")),
    );

    await assert.rejects(
      () =>
        convertLatexToPdf(
          String.raw`\documentclass{article}\begin{document}\includegraphics[width=180pt]{http://127.0.0.1/secret.png}\end{document}`,
          { onAssetError: "throw" },
        ),
      (err: unknown) => err instanceof PdfError,
    );

    const mdReport = await convertMarkdownToPdfWithReport(
      "Hello **bold** _italic_ ~~strike~~ [link](https://example.com)",
    );
    assert.equal(mdReport.pageCount, 1);
    assert.ok(mdReport.pdfBytes.byteLength > 200);

    const a = await generatePdf({
      title: "Alpha",
      metadata: { author: "Alice" },
      blocks: [{ kind: "paragraph", text: "Hello World" }],
    });
    const b = await generatePdf({
      title: "Alpha",
      metadata: { author: "Bob" },
      blocks: [{ kind: "paragraph", text: "hello world" }],
    });
    const diffCI = await diffPdfs(a, b, { ignoreCase: true });
    assert.ok(
      diffCI.metadataDiffs.some(
        (m) => m.key === "author" && m.before === "Alice" && m.after === "Bob",
      ),
    );
    assert.equal(diffCI.changes.length, 0);
  });

  test("[EC-PDF-53] unwraps RFC 3161 TimeStampResp and rejects legacy encrypted PKCS#12", async () => {
    const contentInfo = new Uint8Array([0x30, 0x03, 0x06, 0x01, 0x00]);
    const pkiStatus = new Uint8Array([0x30, 0x03, 0x02, 0x01, 0x00]);
    const resp = new Uint8Array([
      0x30,
      pkiStatus.length + contentInfo.length,
      ...pkiStatus,
      ...contentInfo,
    ]);
    const unwrapped = unwrapRfc3161TimeStampToken(resp);
    assert.deepEqual(unwrapped, contentInfo);

    const badStatus = new Uint8Array([0x30, 0x03, 0x02, 0x01, 0x02]);
    const badResp = new Uint8Array([0x30, badStatus.length, ...badStatus]);
    assert.throws(
      () => unwrapRfc3161TimeStampToken(badResp),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF4014_TIMESTAMP_FAILED",
    );

    await assert.rejects(
      () =>
        createPkcs12Signer({
          pfxBytes: new Uint8Array([0x30, 0x03, 0x02, 0x01, 0x03]),
        }),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF4016_CERT_CHAIN_INVALID",
    );
  });

  test("[EC-PDF-54] convertToPdfA produces PDF/A-2b compliant document with valid ICC & ID", async () => {
    const raw = await generatePdf({
      title: "Archival Test",
      blocks: [{ kind: "paragraph", text: "Archive me" }],
    });
    const before = await validatePdfArchival(raw);
    assert.equal(before.compliant, false);

    const { pdfBytes, report } = await convertToPdfA(raw, {
      profile: "PDF/A-2b",
    });
    assert.equal(report.compliant, true);
    const after = await validatePdfArchival(pdfBytes);
    assert.equal(after.compliant, true);
  });

  test("[EC-PDF-55] session returns defensive copies and renderPage renders cleanly", async () => {
    const raw = await generatePdf({
      title: "Session Test",
      blocks: [{ kind: "paragraph", text: "Page 1" }],
    });
    const session = await createPdfSession(raw);
    try {
      const snap = session.getBytes();
      snap[0] = 0x00;
      const fresh = session.getBytes();
      assert.equal(fresh[0], 0x25);

      const rendered = await renderPage(session.handle, 0, {
        format: "png",
        scale: 0.5,
      });
      assert.equal(rendered.format, "png");
      assert.ok(rendered.widthPx > 0);
    } finally {
      await session.dispose();
    }
  });

  test("[EC-PDF-56] AI tools validate schemas, enforce READ_ONLY_TOOLS, and block linkUrl SSRF", async () => {
    const pdfBytes = await generatePdf({
      title: "Tool Doc",
      blocks: [{ kind: "paragraph", text: "Hello AI" }],
    });
    const docs = new Map<string, Uint8Array>([["doc-1", pdfBytes]]);
    let seq = 1;
    const host = {
      getBytes: async (ref: string) => {
        const b = docs.get(ref);
        if (!b) throw new Error("missing");
        return b;
      },
      putBytes: async (bytes: Uint8Array) => {
        const ref = `out-${seq++}`;
        docs.set(ref, bytes);
        return ref;
      },
    };
    const mcpTools = toMcpTools();
    assert.equal(
      mcpTools.find((t) => t.name === "pdf_get_form_fields")?.annotations
        .readOnlyHint,
      true,
    );
    assert.equal(
      Boolean(
        mcpTools.find((t) => t.name === "pdf_get_annotations")?.annotations
          ?.readOnlyHint,
      ),
      false,
    );
    assert.equal(PDF_TOOL_DEFINITIONS.length, 22);

    const exec = createPdfToolExecutor(host, { maxInputBytes: 5_000_000 });
    const invalidSchemaRes = await exec("pdf_extract_text", {});
    assert.equal(invalidSchemaRes.ok, false);
    if (!invalidSchemaRes.ok) {
      assert.equal(invalidSchemaRes.error.code, "PDF1006_INVALID_TOOL_ARGS");
    }

    const badLink = await exec("pdf_generate", {
      outputId: "out-1",
      spec: {
        blocks: [
          {
            kind: "paragraph",
            text: "Bad link",
            runs: [{ text: "click", linkUrl: `${"java"}script:alert(1)` }],
          },
        ],
      },
    });
    assert.equal(badLink.ok, false);

    const doc = await openPdf(pdfBytes);
    try {
      assert.equal(doc.pageCount, 1);
    } finally {
      await doc.dispose();
    }
  });
});
