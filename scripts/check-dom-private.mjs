#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const FORBIDDEN_RE =
  /\b(?:window|document|HTMLElement|HTMLCanvasElement|CanvasRenderingContext2D)\b/;
const failures = [];

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (/\.(ts|js)$/.test(entry)) out.push(full);
  }
  return out;
}

for (const file of walk(path.join(root, "packages", "pdf", "src"))) {
  const stripped = readFileSync(file, "utf8")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|[^:\\])\/\/[^\n]*/g, "$1")
    .replace(/(["'`])(?:\\.|(?!\1)[^\\\r\n])*\1/g, '""');
  if (FORBIDDEN_RE.test(stripped)) {
    failures.push(
      `${path.relative(root, file)}: forbidden DOM symbol in Universal Core`,
    );
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("check-dom-private: zero DOM globals in @zealakit/pdf.");
