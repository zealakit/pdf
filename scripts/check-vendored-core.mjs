#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const failures = [];

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    if (entry === "vendor") continue;
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (/\.(js|d\.ts|svelte)$/.test(entry)) out.push(full);
  }
  return out;
}

for (const fw of ["vanilla", "react", "vue", "svelte"]) {
  for (const file of walk(path.join(root, "packages", `pdf-${fw}`, "dist"))) {
    if (readFileSync(file, "utf8").includes("@zealakit/pdf-ui-core")) {
      failures.push(
        `${path.relative(root, file)}: unresolved @zealakit/pdf-ui-core`,
      );
    }
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  "check-vendored-core: all PDF adapter dist/ outputs cleanly vendored.",
);
