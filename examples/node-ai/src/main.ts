import { readFile } from "node:fs/promises";
import path from "node:path";
import {
  convertToPdfA,
  extractText,
  inspectPdf,
  openPdf,
  optimizePdf,
  searchText,
  validatePdfArchival,
} from "@zealakit/pdf";
import { diffPdfs } from "@zealakit/pdf/diff";
import {
  convertHtmlToPdfWithReport,
  convertPdfToHtml,
} from "@zealakit/pdf/html";
import {
  convertLatexToPdfWithReport,
  convertPdfToLatex,
} from "@zealakit/pdf/latex";
import { convertPdfToMarkdown } from "@zealakit/pdf/markdown";
import { renderPage } from "@zealakit/pdf/render";
import {
  createWebCryptoSigner,
  signPdfCryptographic,
  verifyPdfSignatures,
} from "@zealakit/pdf/sign";
import {
  PDF_TOOL_DEFINITIONS,
  createPdfToolExecutor,
} from "@zealakit/pdf/tools";

const SAMPLE_LATEX = `\\documentclass{article}
\\usepackage[margin=54pt]{geometry}
\\usepackage{booktabs}
\\title{Báo cáo Kỹ thuật Tiếng Việt}
\\author{Zealakit PDF}
\\begin{document}
\\maketitle
\\section{Tổng quan}
Biên dịch \\textbf{LaTeX} sang PDF với $E = mc^2$.
\\begin{tabular}{lr}
\\toprule
Hạng mục & Giá trị \\\\
\\midrule
Hiệu năng & 99\\% \\\\
\\bottomrule
\\end{tabular}
\\end{document}
`;

function derTlv(tag: number, content: Uint8Array): Uint8Array {
  const len =
    content.length < 0x80
      ? new Uint8Array([content.length])
      : content.length <= 0xff
        ? new Uint8Array([0x81, content.length])
        : new Uint8Array([
            0x82,
            (content.length >> 8) & 0xff,
            content.length & 0xff,
          ]);
  const out = new Uint8Array(1 + len.length + content.length);
  out[0] = tag;
  out.set(len, 1);
  out.set(content, 1 + len.length);
  return out;
}

function concatBytes(...chunks: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(chunks.reduce((a, c) => a + c.length, 0));
  let off = 0;
  for (const c of chunks) {
    out.set(c, off);
    off += c.length;
  }
  return out;
}

function buildSelfSignedX509WithSpki(spkiDer: Uint8Array): Uint8Array {
  const enc = new TextEncoder();
  const ver = derTlv(0xa0, derTlv(0x02, new Uint8Array([0x02])));
  const ser = derTlv(0x02, new Uint8Array([0x01, 0x02, 0x03]));
  const alg = derTlv(
    0x30,
    new Uint8Array([
      0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02,
    ]),
  );
  const cn = derTlv(
    0x30,
    concatBytes(
      new Uint8Array([0x06, 0x03, 0x55, 0x04, 0x03]),
      derTlv(0x0c, enc.encode("Zealakit Signer")),
    ),
  );
  const name = derTlv(0x30, derTlv(0x31, cn));
  const val = derTlv(
    0x30,
    concatBytes(
      derTlv(0x17, enc.encode("260101000000Z")),
      derTlv(0x17, enc.encode("300101000000Z")),
    ),
  );
  const tbs = derTlv(
    0x30,
    concatBytes(ver, ser, alg, name, val, name, spkiDer),
  );
  return derTlv(
    0x30,
    concatBytes(tbs, alg, derTlv(0x03, new Uint8Array([0x00, 0x01]))),
  );
}

const samplePath = path.resolve(
  import.meta.dirname,
  "../../../../_sample/sample (1).pdf",
);
const sampleBytes = new Uint8Array(await readFile(samplePath));

const inspection = await inspectPdf(sampleBytes);
const text = await extractText(sampleBytes);
const matches = await searchText(sampleBytes, { query: "Lorem" });
const rendered = await renderPage(sampleBytes, 0, {
  format: "png",
  maxDimension: 600,
});

const doc = await openPdf(sampleBytes);
const annotated = await doc.applyEditsAndExport({
  annotations: [
    {
      kind: "note",
      id: "demo-note",
      pageUid: "p0",
      pageIndex: 0,
      pointPt: { x: 72, y: 700 },
      content: "Reviewed locally",
      color: "#facc15",
    },
  ],
});
await doc.dispose();

const htmlReport = await convertHtmlToPdfWithReport(
  "<h1>Báo cáo Vector HTML</h1><p>Xuất PDF chuẩn vector với Tiếng Việt.</p>",
);
const diff = await diffPdfs(sampleBytes, annotated);
const optimized = await optimizePdf(sampleBytes, { preset: "web" });

const kp = await crypto.subtle.generateKey(
  { name: "ECDSA", namedCurve: "P-256" },
  true,
  ["sign", "verify"],
);
const spkiDer = new Uint8Array(
  await crypto.subtle.exportKey("spki", kp.publicKey),
);
const certDer = buildSelfSignedX509WithSpki(spkiDer);
const signed = await signPdfCryptographic(sampleBytes, {
  signer: createWebCryptoSigner(kp.privateKey, [certDer], {
    signatureAlgorithm: "ECDSA",
    hashAlgorithm: "SHA-256",
  }),
  reason: "Node AI Demo",
});
const sigVerify = await verifyPdfSignatures(signed);
const pdfA = await convertToPdfA(sampleBytes, { profile: "PDF/A-2b" });
const archival = await validatePdfArchival(pdfA.pdfBytes, {
  profile: "PDF/A-2b",
});
const exportedHtml = await convertPdfToHtml(sampleBytes, {
  mode: "semantic",
  standalone: true,
});
const exportedMd = await convertPdfToMarkdown(sampleBytes, {
  includeFrontmatter: true,
});
const latexPdf = await convertLatexToPdfWithReport(SAMPLE_LATEX);
const exportedLatex = await convertPdfToLatex(sampleBytes, {
  includePreamble: true,
  tableStyle: "booktabs",
});

const toolStore = new Map<string, Uint8Array>();
let toolSeq = 0;
const executePdfTool = createPdfToolExecutor({
  getBytes: async (ref) => {
    const found = toolStore.get(ref);
    if (!found) {
      throw new Error(`Missing tool ref: ${ref}`);
    }
    return found;
  },
  putBytes: async (bytes) => {
    const ref = `tool_${++toolSeq}`;
    toolStore.set(ref, bytes);
    return ref;
  },
});
const latexToolCompiled = await executePdfTool("latex_to_pdf", {
  latex: SAMPLE_LATEX,
});
const latexToolExported =
  latexToolCompiled.ok &&
  typeof (latexToolCompiled.data as { readonly outputRef?: unknown })
    .outputRef === "string"
    ? await executePdfTool("pdf_to_latex", {
        fileRef: (latexToolCompiled.data as { readonly outputRef: string })
          .outputRef,
        tableStyle: "booktabs",
      })
    : null;

console.log(
  JSON.stringify(
    {
      tools: PDF_TOOL_DEFINITIONS.map((t) => t.name),
      latexPdf: {
        pageCount: latexPdf.pageCount,
        bytes: latexPdf.pdfBytes.byteLength,
        diagnostics: latexPdf.diagnostics.length,
      },
      exportedLatex: {
        pageCount: exportedLatex.pageCount,
        isBestEffortReflow: exportedLatex.isBestEffortReflow,
        chars: exportedLatex.latex.length,
      },
      latexToolRoundtrip: {
        compiledOk: latexToolCompiled.ok,
        exportedOk: latexToolExported?.ok ?? false,
      },
      sampleInspection: {
        title: inspection.metadata.title,
        author: inspection.metadata.author,
        pageCount: inspection.pageCount,
        extractedChars: text[0]?.text.length ?? 0,
        loremMatches: matches.length,
        renderedPngBytes:
          rendered.format === "png" ? rendered.data.byteLength : 0,
      },
      htmlPages: htmlReport.pageCount,
      exportedHtmlChars: exportedHtml.html.length,
      exportedMarkdownChars: exportedMd.markdown.length,
      diffIdentical: diff.identical,
      optimizedSavingsPct: Number((optimized.savingsRatio * 100).toFixed(1)),
      signatureCount: sigVerify.signatures.length,
      pdfACompliant: archival.compliant,
    },
    null,
    2,
  ),
);
