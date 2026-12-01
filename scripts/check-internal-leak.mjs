#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const packagesDir = path.join(root, "packages");
const FORBIDDEN_DTS = [
  "@zealakit/pdf-ui-core",
  "@zealakit/ui-engine/internal",
  "@zealakit/ui-engine/dist/internal",
];

function walkDts(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    if (entry === "vendor") continue;
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walkDts(full, out);
    else if (entry.endsWith(".d.ts")) out.push(full);
  }
  return out;
}

const failures = [];
if (existsSync(packagesDir)) {
  for (const name of readdirSync(packagesDir)) {
    const pkgPath = path.join(packagesDir, name, "package.json");
    if (!existsSync(pkgPath)) continue;
    const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
    if (pkg.private === true) continue;
    for (const dts of walkDts(path.join(packagesDir, name, "dist"))) {
      const text = readFileSync(dts, "utf8");
      for (const marker of FORBIDDEN_DTS) {
        if (text.includes(marker))
          failures.push(`${path.relative(root, dts)}: leaks ${marker}`);
      }
    }
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  "check-internal-leak: zero private symbol leaks in public .d.ts files.",
);
