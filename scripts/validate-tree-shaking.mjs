#!/usr/bin/env node
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { build } from "esbuild";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const pdfDist = path.join(root, "packages", "pdf", "dist", "index.js");

if (!existsSync(pdfDist)) {
  console.error(
    "validate-tree-shaking: packages/pdf/dist/index.js is missing; run build first.",
  );
  process.exit(1);
}

const coreOut = await build({
  stdin: {
    contents: `import { inspectPdf, extractText } from "@zealakit/pdf"; console.log(inspectPdf, extractText);`,
    resolveDir: path.join(root, "packages", "pdf"),
    loader: "ts",
  },
  bundle: true,
  write: false,
  format: "esm",
  platform: "browser",
});
const coreCode = coreOut.outputFiles[0]?.text ?? "";
if (
  coreCode.includes("pdf_render_wasm") ||
  coreCode.includes("registerPdfRasterizerAdapter") ||
  coreCode.includes("convertHtmlToPdf") ||
  coreCode.includes("convertPdfToHtml") ||
  coreCode.includes("convertPdfToMarkdown") ||
  coreCode.includes("verifySignatureWithWebCrypto") ||
  coreCode.includes("signPdfCryptographic")
) {
  console.error(
    "validate-tree-shaking: root @zealakit/pdf pulled ./render, ./html, ./markdown, or ./sign symbols!",
  );
  process.exit(1);
}

for (const fw of ["vanilla", "react", "vue", "svelte"]) {
  const viewEntry = path.join(
    root,
    "packages",
    `pdf-${fw}`,
    "dist",
    "index.js",
  );
  if (!existsSync(viewEntry)) {
    console.error(
      `validate-tree-shaking: missing built entry ${path.relative(root, viewEntry)}`,
    );
    process.exit(1);
  }
  const viewOut = await build({
    entryPoints: [viewEntry],
    bundle: true,
    minify: true,
    write: false,
    format: "esm",
    platform: "browser",
    external: [
      "react",
      "react-dom",
      "vue",
      "svelte",
      "*.svelte",
      "@zealakit/pdf",
      "@zealakit/ui-engine",
    ],
  });
  const text = viewOut.outputFiles[0]?.text ?? "";
  const gz = gzipSync(Buffer.from(text), { level: 9 }).byteLength;
  if (
    text.includes("PdfAnnotationLayer") ||
    text.includes("PdfSignatureLayer") ||
    text.includes("PdfFormLayer") ||
    text.includes("PdfDiffOverlay")
  ) {
    console.error(
      `validate-tree-shaking: pdf-${fw} root pulled optional subpath symbols!`,
    );
    process.exit(1);
  }
  if (gz > 25600) {
    console.error(`validate-tree-shaking: pdf-${fw} root gz ${gz} > 25600`);
    process.exit(1);
  }
}
console.log(
  "validate-tree-shaking: dual-Wasm and UI root tree-shaking verified.",
);
