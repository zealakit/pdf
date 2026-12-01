#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const rootDir = path.dirname(path.dirname(fileURLToPath(import.meta.url)));

const RULES = [
  { name: "dangerouslySetInnerHTML", pattern: /dangerouslySetInnerHTML/ },
  { name: "v-html", pattern: /\bv-html\b/ },
  { name: "svelte-html", pattern: /\{@html\b/ },
  { name: "innerHTML", pattern: /\.innerHTML\s*[+]?=/ },
  { name: "outerHTML", pattern: /\.outerHTML\s*[+]?=/ },
  { name: "insertAdjacentHTML", pattern: /insertAdjacentHTML/ },
  { name: "document.write", pattern: /document\.write(ln)?\s*\(/ },
  { name: "createContextualFragment", pattern: /createContextualFragment/ },
  { name: "DOMParser", pattern: /new\s+DOMParser\s*\(/ },
  { name: "srcdoc", pattern: /\bsrcdoc\b/ },
  { name: "style-attribute", pattern: /setAttribute\(\s*["']style["']/ },
  { name: "cssText", pattern: /\.style\.cssText/ },
  { name: "eval", pattern: /\beval\s*\(/ },
  { name: "new Function", pattern: /new\s+Function\s*\(/ },
  { name: "string-timer", pattern: /(setTimeout|setInterval)\s*\(\s*["'`]/ },
  { name: "native-popover", pattern: /\bpopover\s*=\s*["'](auto|)["']/ },
];

const CODE = /\.(ts|tsx|js|mjs|cjs|svelte|vue)$/;
const SKIP_DIRS = new Set(["node_modules", "dist", "coverage", ".git"]);

function stripComments(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|[^:\\])\/\/[^\n]*/g, "$1");
}

function walk(dir, files = []) {
  if (!existsSync(dir)) return files;
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) walk(full, files);
    else if (CODE.test(entry)) files.push(full);
  }
  return files;
}

const failures = [];
const packagesDir = path.join(rootDir, "packages");
if (existsSync(packagesDir)) {
  for (const name of readdirSync(packagesDir)) {
    const manifestPath = path.join(packagesDir, name, "package.json");
    if (!existsSync(manifestPath)) continue;
    const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    if (manifest.private === true) continue;
    for (const file of walk(path.join(packagesDir, name, "src"))) {
      const relative = path.relative(rootDir, file);
      const source = stripComments(readFileSync(file, "utf8"));
      for (const rule of RULES) {
        if (rule.pattern.test(source)) {
          failures.push(`${relative}: ${rule.name}`);
        }
      }
    }
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  "check-html-sinks: no unsafe HTML/style/eval sinks in published sources.",
);
