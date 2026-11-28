#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const ALLOWED = new Set([
  "@zealakit/ui-engine",
  "@zealakit/ui-engine/pointer",
  "@zealakit/ui-engine/keyboard",
  "@zealakit/ui-engine/position",
  "@zealakit/ui-engine/floating",
  "@zealakit/ui-engine/presence",
  "@zealakit/ui-engine/drag",
  "@zealakit/ui-engine/clipboard",
]);
const ENGINE_RE = /@zealakit\/ui-engine(?:\/[a-zA-Z0-9_/-]+)?/g;

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    if (entry === "node_modules" || entry === "dist" || entry === "target")
      continue;
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (/\.(ts|tsx|js|mjs|svelte)$/.test(entry)) out.push(full);
  }
  return out;
}

const failures = [];
for (const file of walk(path.join(root, "packages"))) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(ENGINE_RE)) {
    if (!ALLOWED.has(match[0])) {
      failures.push(
        `${path.relative(root, file)}: forbidden engine import ${match[0]}`,
      );
    }
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  "check-engine-usage: all @zealakit/ui-engine imports match the 8 public entry points.",
);
