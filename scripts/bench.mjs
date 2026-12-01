#!/usr/bin/env node
import { performance } from "node:perf_hooks";
import {
  extractText,
  generatePdf,
  openPdf,
} from "../packages/pdf/dist/index.js";
import { diffPdfs } from "../packages/pdf/dist/diff/index.js";
import { renderPage } from "../packages/pdf/dist/render/index.js";

async function measure(label, fn) {
  const t0 = performance.now();
  const res = await fn();
  const ms = (performance.now() - t0).toFixed(2);
  console.log(`bench: ${label.padEnd(28)} ${ms} ms`);
  return res;
}

const pdfA = await measure("generatePdf (10 blocks)", () =>
  generatePdf({
    title: "Bench A",
    blocks: Array.from({ length: 10 }, (_, i) => ({
      kind: "paragraph",
      text: `Benchmark paragraph ${i + 1}: Quick brown fox jumps over the lazy dog.`,
    })),
  }),
);

const pdfB = await measure("generatePdf (revised)", () =>
  generatePdf({
    title: "Bench B",
    blocks: Array.from({ length: 10 }, (_, i) => ({
      kind: "paragraph",
      text: `Benchmark paragraph ${i + 1}: Updated line ${i === 4 ? "delta" : "same"}.`,
    })),
  }),
);

const doc = await measure("openPdf", () => openPdf(pdfA));
try {
  await measure("extractText", () => extractText(pdfA));
  await measure("diffPdfs", () => diffPdfs(pdfA, pdfB));
  await measure("renderPage (0, png)", () =>
    renderPage(doc, 0, { format: "png", scale: 1 }),
  );
} finally {
  await doc.dispose();
}
