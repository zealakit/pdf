import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { diffPdfs } from "../dist/diff/index.js";
import {
  configurePdfRuntime,
  disposePdfWorkers,
  embedPdfPages,
  generatePdf,
  openPdf,
} from "../dist/index.js";
import { escapeMdxText } from "../dist/mdx/index.js";
import { isBlockedPrivateHost } from "../dist/net-safety.js";

describe("Hardening regressions (multi-worker routing, IPv6 SSRF, MDX)", () => {
  test("diffPdfs & embedPdfPages route to pinned worker slot when maxWorkers > 1", async () => {
    configurePdfRuntime({ worker: "auto", maxWorkers: 2 });
    try {
      const aBytes = await generatePdf({
        blocks: [{ kind: "paragraph", text: "Alpha" }],
      });
      const bBytes = await generatePdf({
        blocks: [{ kind: "paragraph", text: "Beta" }],
      });
      await using a = await openPdf(aBytes);
      await using b = await openPdf(bBytes);

      const diff = await diffPdfs(a, b);
      assert.equal(diff.identical, false);
      assert.ok(diff.pageSummaries.length >= 1);

      const embedded = await embedPdfPages(aBytes, {
        sourcePdf: bBytes,
        placements: [
          {
            targetPageIndex: 0,
            sourcePageIndex: 0,
            xPt: 10,
            yPt: 10,
            scale: 0.5,
          },
        ],
      });
      assert.ok(embedded.byteLength > 0);
    } finally {
      await disposePdfWorkers();
      configurePdfRuntime({ worker: "auto", maxWorkers: 2 });
    }
  });

  test("isBlockedPrivateHost blocks expanded/canonical IPv6 loopback, mapped, compatible & SIIT forms", () => {
    for (const host of [
      "0:0:0:0:0:ffff:127.0.0.1",
      "0:0:0:0:0:0:127.0.0.1",
      "::ffff:0000:7f00:1",
      "0::1",
      "[::ffff:10.0.0.1]",
      "0:0:0:0:0:0:0:1",
      "0:0:0:0:0:0:0:0",
    ]) {
      assert.equal(
        isBlockedPrivateHost(host),
        true,
        `expected ${host} to be blocked`,
      );
    }
    assert.equal(isBlockedPrivateHost("2606:4700:4700::1111"), false);
  });

  test('escapeMdxText escapes export{a}, import"x", <_Comp/>, and 4-space indented fences', () => {
    const out1 = escapeMdxText("export{a}");
    assert.equal(out1, "\\export\\{a\\}");

    const out2 = escapeMdxText('import"pkg"');
    assert.equal(out2, '\\import"pkg"');

    const out3 = escapeMdxText("<_Comp/> and <$Comp/>");
    assert.equal(out3, "\\<_Comp/> and \\<$Comp/>");

    // 4 spaces is an indented code block, not a fence, so trailing {x} is still escaped
    const out4 = escapeMdxText("    ```\n{x}\n    ```");
    assert.ok(out4.includes("\\{x\\}"));
  });
});
