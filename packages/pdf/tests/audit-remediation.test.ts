import assert from "node:assert/strict";
import { afterEach, describe, test } from "node:test";

import {
  configurePdfRuntime,
  disposePdfWorkers,
  generatePdf,
  initPdfWasm,
  insertBlankPages,
  openPdf,
} from "../dist/index.js";
import { convertHtmlToPdfWithReport } from "../dist/html/index.js";
import { convertLatexToPdf } from "../dist/latex/index.js";
import { fetchSafeBytes, isBlockedPrivateHost } from "../dist/net-safety.js";

describe("Audit remediation edge-case tests (TEST-PDF-01..03)", () => {
  afterEach(async () => {
    await disposePdfWorkers();
    configurePdfRuntime({ worker: "auto", idleTimeoutMs: 30_000 });
  });

  test("[TEST-PDF-01] insertBlankPages inserts 1 blank page per index and is no-op on []", async () => {
    const basePdf = await generatePdf({
      pageSize: "Letter",
      blocks: Array.from({ length: 6 }, (_, i) =>
        i === 0
          ? [{ kind: "paragraph" as const, text: `Page ${i + 1}` }]
          : [
              { kind: "pageBreak" as const },
              { kind: "paragraph" as const, text: `Page ${i + 1}` },
            ],
      ).flat(),
    });

    const noopBytes = await insertBlankPages(basePdf, []);
    const noopDoc = await openPdf(noopBytes);
    assert.equal(noopDoc.pageCount, 6);
    await noopDoc.dispose();

    const insertedBytes = await insertBlankPages(basePdf, [0, 3, 5]);
    const insertedDoc = await openPdf(insertedBytes);
    assert.equal(insertedDoc.pageCount, 9);
    const texts = await insertedDoc.extractText();
    assert.equal(texts.length, 9);
    assert.match(texts[0]?.text ?? "", /Page 1/);
    assert.equal((texts[1]?.text ?? "").trim(), "");
    assert.match(texts[2]?.text ?? "", /Page 2/);
    assert.match(texts[4]?.text ?? "", /Page 4/);
    assert.equal((texts[5]?.text ?? "").trim(), "");
    assert.match(texts[7]?.text ?? "", /Page 6/);
    assert.equal((texts[8]?.text ?? "").trim(), "");
    await insertedDoc.dispose();
  });

  test("[TEST-PDF-02] worker: 'auto' spawns Worker, propagates initPdfWasm URL, honors idleTimeoutMs and transferInput", async () => {
    const posted: Array<{
      readonly msg: {
        readonly id: number;
        readonly op: string;
        readonly payload: unknown;
      };
      readonly transfer: readonly unknown[] | undefined;
    }> = [];
    let terminated = false;

    class MockWorker {
      onmessage: ((ev: { data: unknown }) => void) | null = null;
      onerror: ((ev: { message: string }) => void) | null = null;
      constructor(_url: URL | string, _opts?: unknown) {}
      postMessage(
        msg: { id: number; op: string; payload: unknown },
        transfer?: unknown[],
      ): void {
        posted.push({ msg, transfer });
        queueMicrotask(() => {
          if (msg.op === "init") {
            this.onmessage?.({ data: { id: msg.id, ok: true, result: null } });
          } else if (msg.op === "open") {
            this.onmessage?.({
              data: {
                id: msg.id,
                ok: true,
                result: { handleId: 77, pageCount: 1 },
              },
            });
          } else {
            this.onmessage?.({ data: { id: msg.id, ok: true, result: null } });
          }
        });
      }
      terminate(): void {
        terminated = true;
      }
    }

    const origWorker = globalThis.Worker;
    (globalThis as { Worker?: unknown }).Worker = MockWorker;
    try {
      configurePdfRuntime({ worker: "auto", idleTimeoutMs: 25 });
      await initPdfWasm({
        core: new URL("https://cdn.example.com/pdf_core_wasm.wasm"),
        render: new URL("https://cdn.example.com/pdf_render_wasm.wasm"),
      });

      const raw = new Uint8Array([0x25, 0x50, 0x44, 0x46]);
      const doc = await openPdf(raw, { transferInput: true });
      assert.equal(doc.pageCount, 1);

      const initCall = posted.find((p) => p.msg.op === "init");
      assert.ok(initCall, "expected init op to be sent to spawned worker");
      const initPayload = initCall.msg.payload as {
        options?: { core?: unknown; render?: unknown };
      };
      assert.equal(
        initPayload.options?.core,
        "https://cdn.example.com/pdf_core_wasm.wasm",
      );
      assert.equal(
        initPayload.options?.render,
        "https://cdn.example.com/pdf_render_wasm.wasm",
      );

      const openCall = posted.find((p) => p.msg.op === "open");
      assert.ok(openCall, "expected open op to be sent to spawned worker");
      assert.equal(openCall.transfer?.length, 1);
      assert.equal(openCall.transfer?.[0], raw.buffer);

      await doc.dispose();
      await new Promise((r) => setTimeout(r, 60));
      assert.equal(terminated, true);
    } finally {
      (globalThis as { Worker?: unknown }).Worker = origWorker;
    }
  });

  test("[TEST-PDF-03] blocks 100.64.0.0/10, 302 redirects to private IPs, and streaming >4 MiB responses", async () => {
    assert.equal(isBlockedPrivateHost("100.100.100.200"), true);
    assert.equal(isBlockedPrivateHost("100.64.0.1"), true);
    assert.equal(isBlockedPrivateHost("100.127.255.254"), true);
    assert.equal(isBlockedPrivateHost("100.128.0.1"), false);
    assert.equal(isBlockedPrivateHost("::ffff:100.100.100.200"), true);

    const origFetch = globalThis.fetch;
    try {
      // 1. 302 redirect to 169.254.169.254
      globalThis.fetch = (async () =>
        new Response(null, {
          status: 302,
          headers: { location: "http://169.254.169.254/latest/meta-data" },
        })) as typeof fetch;

      await assert.rejects(
        () => fetchSafeBytes("https://example.com/image.png"),
        /blocked_redirect_target/,
      );

      // 2. Streaming > 4 MiB abort before buffering
      let cancelled = false;
      globalThis.fetch = (async () => {
        let emitted = 0;
        const stream = new ReadableStream<Uint8Array>({
          pull(controller) {
            if (emitted >= 10) {
              controller.close();
              return;
            }
            emitted++;
            controller.enqueue(new Uint8Array(1024 * 1024));
          },
          cancel() {
            cancelled = true;
          },
        });
        return new Response(stream, { status: 200 });
      }) as typeof fetch;

      await assert.rejects(
        () => fetchSafeBytes("https://example.com/huge.png"),
        /asset_too_large/,
      );
      assert.equal(cancelled, true);

      // 3. Verify convertHtmlToPdfWithReport & convertLatexToPdf enforce the same limits
      await assert.rejects(
        () =>
          convertHtmlToPdfWithReport(
            '<img src="https://example.com/huge.png">',
            { onAssetError: "throw" },
          ),
        /asset_too_large/,
      );
      await assert.rejects(
        () =>
          convertLatexToPdf("\\includegraphics{https://example.com/huge.png}", {
            onAssetError: "throw",
          }),
        /asset_too_large/,
      );
    } finally {
      globalThis.fetch = origFetch;
    }
  });
});
