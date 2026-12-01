import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";
import { Window } from "happy-dom";
import { extractText, PdfError } from "../dist/index.js";
import {
  convertHtmlToPdf,
  convertHtmlToPdfWithReport,
  type PdfElementLike,
} from "../dist/html/index.js";
import { createPdfToolExecutor } from "../dist/tools/index.js";

test("[PDF-HTML-01] [PDF-HTML-02] [PDF-HTML-03] vector HTML-to-PDF preserves Vietnamese text and ignores web-only CSS", async () => {
  const res = await convertHtmlToPdfWithReport(
    `
      <style>
        .card { border: 1px solid #cbd5e1; background-color: #f8fafc; padding: 12pt; break-inside: avoid; }
        .badge { position: fixed; transform: scale(1.1); display: grid; }
      </style>
      <div class="badge"><h1>Báo cáo HTML</h1></div>
      <div class="card"><p>Tiếng Việt chuẩn xác với <strong>vector</strong> text.</p></div>
      <table>
        <thead><tr><th>Hạng mục</th><th>Giá trị</th></tr></thead>
        <tbody><tr><td>Mục 1</td><td>500.000 đ</td></tr></tbody>
      </table>
    `,
    { headerText: "Header {{page}}/{{totalPages}}" },
  );

  assert.ok(res.pageCount >= 1);
  assert.ok(res.warnings.some((w) => w.code === "unsupported-css-ignored"));
  const pages = await extractText(res.pdfBytes);
  assert.ok(pages[0]?.text.includes("Báo cáo HTML"));
  assert.ok(pages[0]?.text.includes("Tiếng Việt chuẩn xác"));
});

test("[PDF-HTML-04] [PDF-HTML-05] live DOM element snapshot in happy-dom & PDF4007 in non-DOM", async () => {
  await assert.rejects(
    () =>
      convertHtmlToPdf({
        nodeType: 1,
        tagName: "DIV",
        ownerDocument: null,
      } satisfies PdfElementLike),
    (err: unknown) =>
      err instanceof PdfError && err.code === "PDF4007_DOM_UNAVAILABLE",
  );

  const win = new Window();
  const el = win.document.createElement("div");
  const p = win.document.createElement("p");
  p.textContent = "Snapshot DOM Vietnamese: Xin chào!";
  el.appendChild(p);

  const pdfBytes = await convertHtmlToPdf(el as unknown as PdfElementLike);
  const pages = await extractText(pdfBytes);
  assert.ok(pages[0]?.text.includes("Xin chào!"));
  await win.close();
});

test("[PDF-HTML-05] onAssetError handles placeholder vs throw (PDF4008)", async () => {
  const rep = await convertHtmlToPdfWithReport(
    `<img src="https://invalid.example.test/logo.png" alt="Logo">`,
    {
      assetFetcher: async () => {
        throw new Error("network_down");
      },
      onAssetError: "placeholder",
    },
  );
  assert.ok(rep.warnings.some((w) => w.code === "asset-failed"));

  await assert.rejects(
    () =>
      convertHtmlToPdf(
        `<img src="https://invalid.example.test/logo.png" alt="Logo">`,
        {
          assetFetcher: async () => {
            throw new Error("network_down");
          },
          onAssetError: "throw",
        },
      ),
    (err: unknown) =>
      err instanceof PdfError && err.code === "PDF4008_ASSET_LOAD_FAILED",
  );
});

test("[PDF-TOP-02] root @zealakit/pdf bundle excludes ./html and ./render", async () => {
  const out = await build({
    stdin: {
      contents: `import { inspectPdf, generatePdf, openPdf } from "@zealakit/pdf"; console.log(inspectPdf, generatePdf, openPdf);`,
      resolveDir: process.cwd(),
      loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "browser",
  });
  const code = out.outputFiles[0]?.text ?? "";
  assert.equal(code.includes("convertHtmlToPdf"), false);
  assert.equal(code.includes("pdf_render_wasm"), false);
});

test("[PDF-TOOL-01] pdf_convert_html executes via dynamic ./html import", async () => {
  const store = new Map<string, Uint8Array>();
  let seq = 1;
  const exec = createPdfToolExecutor({
    getBytes: async () => new Uint8Array(),
    putBytes: async (bytes) => {
      const ref = `html_${seq++}`;
      store.set(ref, bytes);
      return ref;
    },
  });

  const res = await exec("pdf_convert_html", {
    html: "<h1>Tool HTML</h1><p>Vector output</p>",
  });
  assert.equal(res.ok, true);
  if (res.ok) {
    const data = res.data as {
      readonly outputRef: string;
      readonly pageCount: number;
    };
    assert.ok(data.pageCount >= 1);
    assert.ok(store.has(data.outputRef));
  }
});
