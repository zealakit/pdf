#!/usr/bin/env node
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const FORBIDDEN_IN_UI_ROOT = [
  "annotate",
  "forms",
  "sign",
  "diff",
  "outline",
  "thumbnails",
  "search",
  "layers",
  "createPdfEditorExtensions",
  "PdfRedactionTool",
];
const failures = [];

const pdfRootIndex = path.join(root, "packages", "pdf", "src", "index.ts");
if (existsSync(pdfRootIndex)) {
  const rootText = readFileSync(pdfRootIndex, "utf8");
  for (const sub of [
    "./render",
    "./html",
    "./markdown",
    "./mdx",
    "./latex",
    "./session",
    "./diff",
    "./sign",
    "./tools",
  ]) {
    if (rootText.includes(sub)) {
      failures.push(`packages/pdf/src/index.ts must NEVER import ${sub}`);
    }
  }
}

for (const fw of ["vanilla", "react", "vue", "svelte"]) {
  const rootEntry = path.join(root, "packages", `pdf-${fw}`, "src", "index.ts");
  if (!existsSync(rootEntry)) {
    failures.push(`${path.relative(root, rootEntry)} is missing`);
    continue;
  }
  const text = readFileSync(rootEntry, "utf8");
  for (const sym of FORBIDDEN_IN_UI_ROOT) {
    if (text.includes(`./${sym}`) || text.includes(sym)) {
      failures.push(
        `${path.relative(root, rootEntry)}: root must stay view-only and not reference ${sym}`,
      );
    }
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  "check-domains: dual-Wasm and UI view-only modular boundaries verified.",
);
