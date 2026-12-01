import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, describe, test } from "node:test";
import { deflateSync } from "node:zlib";

import {
  PdfError,
  disposePdfWorkers,
  generatePdf,
  inspectPdf,
  openPdf,
  setPdfEncryption,
  validatePdfArchival,
} from "../dist/index.js";
import {
  convertLatexToPdf,
  convertLatexToPdfWithReport,
  convertPdfToLatex,
  latexToPdf,
  pdfToLatex,
} from "../dist/latex/index.js";
import {
  PDF_TOOL_DEFINITIONS,
  createPdfToolExecutor,
  toMcpTools,
} from "../dist/tools/index.js";

function crc32(buf: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of buf) {
    crc ^= byte;
    for (let i = 0; i < 8; i++) {
      const mask = -(crc & 1);
      crc = (crc >>> 1) ^ (0xedb88320 & mask);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.byteLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.byteLength, false);
  for (let i = 0; i < 4; i++) {
    out[4 + i] = type.charCodeAt(i);
  }
  out.set(data, 8);
  view.setUint32(
    8 + data.byteLength,
    crc32(out.subarray(4, 8 + data.byteLength)),
    false,
  );
  return out;
}

function make1x1Png(): Uint8Array {
  const sig = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const ihdr = new Uint8Array(13);
  const ihdrView = new DataView(ihdr.buffer);
  ihdrView.setUint32(0, 1, false);
  ihdrView.setUint32(4, 1, false);
  ihdr[8] = 8;
  ihdr[9] = 2;
  const idat = Uint8Array.from(deflateSync(Uint8Array.from([0, 220, 40, 40])));
  const c1 = pngChunk("IHDR", ihdr);
  const c2 = pngChunk("IDAT", idat);
  const c3 = pngChunk("IEND", new Uint8Array(0));
  const full = new Uint8Array(
    sig.byteLength + c1.byteLength + c2.byteLength + c3.byteLength,
  );
  let off = 0;
  for (const part of [sig, c1, c2, c3]) {
    full.set(part, off);
    off += part.byteLength;
  }
  return full;
}

after(async () => {
  await disposePdfWorkers();
});

describe("@zealakit/pdf /latex bidirectional compilation & security", () => {
  test("[PDF-LATEX-01] exposes isolated subpath aliases, enforces canCopy, and keeps root bundle decoupled", async () => {
    assert.equal(pdfToLatex, convertPdfToLatex);
    assert.equal(latexToPdf, convertLatexToPdf);

    const rootBundle = readFileSync(
      new URL("../dist/index.js", import.meta.url),
      "utf8",
    );
    assert.ok(!rootBundle.includes("./latex"));

    const pdfBytes = await generatePdf({
      title: "Protected Report",
      blocks: [
        { kind: "heading", level: 1, text: "Confidential" },
        { kind: "paragraph", text: "Copying disabled for this document." },
      ],
    });
    const restrictedBytes = await setPdfEncryption(pdfBytes, {
      algorithm: "AES-128",
      userPassword: "u1",
      ownerPassword: "o1",
      permissions: {
        canPrint: true,
        canCopy: false,
        canModify: false,
      },
    });

    await assert.rejects(
      () => convertPdfToLatex(restrictedBytes, { password: "u1" }),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF2003_PERMISSION_DENIED",
    );
  });

  test("[PDF-LATEX-02] [EC-PDF-51] convertPdfToLatex performs best-effort structural reflow and escapes metacharacters", async () => {
    const pdfBytes = await generatePdf({
      title: "Financial & Technical Summary",
      blocks: [
        { kind: "heading", level: 1, text: "Growth 100% & Key_Metrics" },
        {
          kind: "paragraph",
          text: "Budget is $500 #1 with {braces}, ~tilde, ^caret.",
        },
        {
          kind: "table",
          headers: ["Quarter", "Revenue"],
          rows: [
            ["Q1", "$120K"],
            ["Q2", "$150K"],
          ],
        },
      ],
    });

    const booktabsRes = await convertPdfToLatex(pdfBytes, {
      includePreamble: true,
      documentClass: "report",
      tableStyle: "booktabs",
    });
    assert.equal(booktabsRes.isBestEffortReflow, true);
    assert.equal(booktabsRes.pageCount, 1);
    assert.ok(booktabsRes.preamble.includes("\\documentclass{report}"));
    assert.ok(booktabsRes.preamble.includes("\\usepackage{booktabs}"));
    assert.ok(booktabsRes.latex.includes("100\\%"));
    assert.ok(booktabsRes.latex.includes("Key\\_Metrics"));
    assert.ok(booktabsRes.latex.includes("\\$500"));
    assert.ok(booktabsRes.latex.includes("\\#1"));
    assert.ok(
      booktabsRes.warnings.some((w) => w.code === "best-effort-layout-reflow"),
    );

    const bodyOnly = await convertPdfToLatex(pdfBytes, {
      includePreamble: false,
      tableStyle: "tabular",
    });
    assert.equal(bodyOnly.latex, bodyOnly.body);
    assert.ok(!bodyOnly.latex.includes("\\documentclass"));
  });

  test("[PDF-LATEX-03] latexToPdf compiles Vietnamese Unicode, lists, tables, math fallback, macros, assets, and PDF/A-2b", async () => {
    const pngBytes = make1x1Png();
    const latex = `
\\documentclass{article}
\\usepackage[margin=50pt]{geometry}
\\usepackage{booktabs}
\\usepackage{graphicx}
\\title{Hợp đồng Kỹ thuật Tiếng Việt}
\\author{Zealakit Team}
\\newcommand{\\org}{Zealakit}
\\begin{document}
\\maketitle
\\section{Giới thiệu}
Tài liệu của \\textbf{\\org} hỗ trợ Unicode NFC: \\textit{Tiếng Việt chuẩn hóa} và toán học $E = mc^2$.
\\begin{itemize}
  \\item Mục thứ nhất
  \\item Mục thứ hai
\\end{itemize}
\\begin{tabular}{lc}
\\toprule
Hạng mục & Điểm \\\\
\\midrule
Hiệu năng & 99\\% \\\\
\\bottomrule
\\end{tabular}
\\includegraphics[width=100pt]{chart.png}
\\end{document}
`;

    const report = await convertLatexToPdfWithReport(latex, {
      assets: { "chart.png": pngBytes },
      archivalProfile: "PDF/A-2b",
    });

    assert.ok(report.pdfBytes.byteLength > 200);
    assert.ok(report.pageCount >= 1);
    assert.ok(
      report.diagnostics.some((d) => d.code === "math-fallback-unicode"),
    );

    const insp = await inspectPdf(report.pdfBytes);
    assert.equal(insp.pageCount, report.pageCount);
    const archival = await validatePdfArchival(report.pdfBytes);
    assert.equal(archival.compliant, true);

    const handle = await openPdf(report.pdfBytes);
    try {
      const textPages = await handle.extractText({ normalizeNfc: true });
      const text = textPages.map((p) => p.text).join("\n");
      assert.ok(text.includes("Hợp đồng Kỹ thuật Tiếng Việt"));
      assert.ok(text.includes("Zealakit"));
      assert.ok(text.includes("99%"));
    } finally {
      await handle.dispose();
    }
  });

  test("[PDF-LATEX-04] [PDF-LATEX-05] [EC-PDF-50] enforces sandbox, macro bounds, line/col syntax errors, and NS9 asset policies", async () => {
    await assert.rejects(
      () =>
        convertLatexToPdf(
          "\\begin{document}\\immediate\\write18{rm -rf /}\\end{document}",
        ),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4018_LATEX_UNSUPPORTED_FEATURE" &&
        err.category === "latex",
    );

    await assert.rejects(
      () =>
        convertLatexToPdf(
          "\\begin{document}\\input{/etc/passwd}\\end{document}",
        ),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4018_LATEX_UNSUPPORTED_FEATURE" &&
        err.category === "latex",
    );

    await assert.rejects(
      () =>
        convertLatexToPdf(
          "\\newcommand{\\boom}{\\boom\\boom}\\begin{document}\\boom\\end{document}",
          { maxMacroDepth: 8, maxMacroExpansions: 32 },
        ),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4019_LATEX_COMPILE_FAILED" &&
        err.category === "latex",
    );

    await assert.rejects(
      () =>
        convertLatexToPdf("\\begin{itemize}\n\\item Item\n\\end{enumerate}"),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4017_LATEX_SYNTAX_ERROR" &&
        err.category === "latex" &&
        typeof err.details["line"] === "number",
    );

    const warnRes = await convertLatexToPdfWithReport(
      "\\customUnknownCmd{hello}",
      { strictMode: false },
    );
    assert.ok(
      warnRes.diagnostics.some(
        (d) =>
          d.code === "unsupported-latex-command" && d.severity === "warning",
      ),
    );

    await assert.rejects(
      () =>
        convertLatexToPdf("\\customUnknownCmd{hello}", { strictMode: true }),
      (err: unknown) =>
        err instanceof PdfError &&
        err.code === "PDF4018_LATEX_UNSUPPORTED_FEATURE",
    );

    const badScheme = ["javascript", ":alert(1)"].join("");
    await assert.rejects(
      () =>
        convertLatexToPdf(
          `\\begin{document}\\includegraphics{${badScheme}}\\end{document}`,
          { onAssetError: "throw" },
        ),
      (err: unknown) =>
        err instanceof PdfError && err.code === "PDF4008_ASSET_LOAD_FAILED",
    );

    const omitRes = await convertLatexToPdfWithReport(
      "\\begin{document}\\begin{verbatim}\nTiếng Việt % 100%\n\\end{verbatim}\\includegraphics{missing.png}\\end{document}",
      { onAssetError: "omit" },
    );
    assert.ok(omitRes.pdfBytes.byteLength > 100);
    assert.ok(
      !omitRes.warnings.some((w) => w.code === "asset-placeholder-used"),
    );
  });

  test("[PDF-TOOL-01] [PDF-TOOL-02] [PDF-TOOL-05] 22-tool catalog executes latex_to_pdf and pdf_to_latex with imageRefs and MCP hints", async () => {
    assert.equal(PDF_TOOL_DEFINITIONS.length, 22);
    const mcp = toMcpTools(PDF_TOOL_DEFINITIONS);
    const toLatexTool = mcp.find((t) => t.name === "pdf_to_latex");
    const latexToPdfTool = mcp.find((t) => t.name === "latex_to_pdf");
    assert.equal(toLatexTool?.annotations.readOnlyHint, true);
    assert.equal(toLatexTool?.annotations.destructiveHint, false);
    assert.equal(latexToPdfTool?.annotations.readOnlyHint, false);
    assert.equal(latexToPdfTool?.annotations.destructiveHint, false);

    let seq = 0;
    const store = new Map<string, Uint8Array>([["img_1", make1x1Png()]]);
    const badTextBytes = new TextEncoder().encode("not an image");
    store.set("bad_img", badTextBytes);

    const exec = createPdfToolExecutor({
      getBytes: async (ref) => {
        const b = store.get(ref);
        if (!b) {
          throw new Error(`Missing ref ${ref}`);
        }
        return b;
      },
      putBytes: async (bytes) => {
        const ref = `out_${++seq}`;
        store.set(ref, bytes);
        return ref;
      },
    });

    const invalidImgRes = await exec("latex_to_pdf", {
      latex: "\\begin{document}\\includegraphics{fig.png}\\end{document}",
      imageRefs: { "fig.png": "bad_img" },
    });
    assert.equal(invalidImgRes.ok, false);
    if (!invalidImgRes.ok) {
      assert.equal(invalidImgRes.error.code, "PDF1006_INVALID_TOOL_ARGS");
    }

    const compiledRes = await exec("latex_to_pdf", {
      latex:
        "\\begin{document}\\section{Tool Doc}Generated via tool.\\includegraphics{fig.png}\\end{document}",
      imageRefs: { "fig.png": "img_1" },
    });
    assert.equal(compiledRes.ok, true);
    if (!compiledRes.ok) {
      throw new Error("Expected latex_to_pdf to succeed");
    }
    const compiledData = compiledRes.data as {
      readonly outputRef: string;
      readonly pageCount: number;
      readonly byteLength: number;
    };
    assert.ok(compiledData.outputRef.startsWith("out_"));
    assert.ok(compiledData.pageCount >= 1);
    assert.ok(compiledData.byteLength > 100);

    const exportedRes = await exec("pdf_to_latex", {
      fileRef: compiledData.outputRef,
      includePreamble: true,
      storeAsArtifact: true,
    });
    assert.equal(exportedRes.ok, true);
    if (!exportedRes.ok) {
      throw new Error("Expected pdf_to_latex to succeed");
    }
    const exportedData = exportedRes.data as {
      readonly latex?: string | undefined;
      readonly outputRef?: string | undefined;
      readonly isBestEffortReflow: boolean;
      readonly preamble: string;
    };
    assert.equal(exportedData.isBestEffortReflow, true);
    assert.equal(exportedData.latex, undefined);
    assert.ok(exportedData.outputRef !== undefined);
    assert.ok(exportedData.preamble.includes("\\documentclass"));
    const storedTex = new TextDecoder().decode(
      store.get(exportedData.outputRef) ?? new Uint8Array(0),
    );
    assert.ok(storedTex.includes("Generated via tool"));
  });
});
