#!/usr/bin/env node
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const PUBLIC_UNITS = [
  "",
  "packages/pdf",
  "packages/pdf-vanilla",
  "packages/pdf-react",
  "packages/pdf-vue",
  "packages/pdf-svelte",
];

if (!existsSync(path.join(root, "README.md"))) {
  console.log("check-readmes: READMEs not yet authored (scheduled in 13-1).");
  process.exit(0);
}

const failures = [];
for (const unit of PUBLIC_UNITS) {
  const dir = unit ? path.join(root, unit) : root;
  for (const lang of ["README.md", "README_VI.md", "README_CN.md"]) {
    const f = path.join(dir, lang);
    if (!existsSync(f)) failures.push(`Missing ${path.relative(root, f)}`);
    else if (readFileSync(f, "utf8").includes(".agents/skills")) {
      failures.push(`${path.relative(root, f)}: forbidden .agents/skills link`);
    }
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  `check-readmes: verified ${PUBLIC_UNITS.length * 3} trilingual README files.`,
);
