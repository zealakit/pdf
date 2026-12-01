#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const FORBIDDEN_IN_VIEW = [
  "annotate",
  "shapes",
  "insert",
  "measure",
  "fill-sign",
  "history",
];
const failures = [];

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (/\.(ts|tsx|js|svelte)$/.test(entry)) out.push(full);
  }
  return out;
}

const pdfRootIndex = path.join(root, "packages", "pdf", "src", "index.ts");
if (existsSync(pdfRootIndex)) {
  const rootText = readFileSync(pdfRootIndex, "utf8");
  if (rootText.includes("./render")) {
    failures.push("packages/pdf/src/index.ts must NEVER import ./render");
  }
  if (rootText.includes("./html")) {
    failures.push("packages/pdf/src/index.ts must NEVER import ./html");
  }
  if (rootText.includes("./markdown")) {
    failures.push("packages/pdf/src/index.ts must NEVER import ./markdown");
  }
  if (rootText.includes("./latex")) {
    failures.push("packages/pdf/src/index.ts must NEVER import ./latex");
  }
  if (rootText.includes("./session")) {
    failures.push("packages/pdf/src/index.ts must NEVER import ./session");
  }
}

for (const fw of ["vanilla", "react", "vue", "svelte"]) {
  const viewDir = path.join(root, "packages", `pdf-${fw}`, "src", "view");
  for (const file of walk(viewDir)) {
    const text = readFileSync(file, "utf8");
    for (const sub of FORBIDDEN_IN_VIEW) {
      if (text.includes(`../${sub}`) || text.includes(`/${sub}`)) {
        failures.push(
          `${path.relative(root, file)}: ./view must not import ./${sub}`,
        );
      }
    }
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("check-domains: dual-Wasm and ./view modular boundaries verified.");
