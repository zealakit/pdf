#!/usr/bin/env node
import { existsSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const KEBAB_SEGMENT = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const EXEMPT_FILES = new Set([
  "README.md",
  "README_VI.md",
  "README_CN.md",
  "CHANGELOG.md",
  "LICENSE",
  "AGENTS.md",
  "CLAUDE.md",
  "SKILL.md",
  "vite.config.ts",
  "next.config.ts",
  "svelte.config.js",
  "next-env.d.ts",
]);
const SKIP_DIRS = new Set([
  "node_modules",
  "dist",
  "target",
  ".next",
  ".svelte-kit",
  ".git",
]);

function checkSegment(relPath, failures) {
  const parts = relPath.split("/");
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (!part) continue;
    if (i === parts.length - 1) {
      if (EXEMPT_FILES.has(part)) continue;
      const base = part.replace(
        /(?:\.d\.ts|\.test\.ts|\.test\.mjs|\.spec\.ts|\.svelte\.ts|\.[a-z0-9]+)$/i,
        "",
      );
      if (!KEBAB_SEGMENT.test(base)) {
        failures.push(`${relPath}: filename "${part}" must be kebab-case`);
      }
    } else if (!KEBAB_SEGMENT.test(part)) {
      failures.push(`${relPath}: directory "${part}" must be kebab-case`);
    }
  }
}

function walk(dir, failures) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = path.join(dir, entry);
    const rel = path.relative(root, full).split(path.sep).join("/");
    if (statSync(full).isDirectory()) {
      walk(full, failures);
    } else {
      if (/-vue\/src\//.test(rel) && entry.endsWith(".vue")) {
        failures.push(`${rel}: .vue SFC files are forbidden in *-vue adapters`);
      }
      checkSegment(rel, failures);
    }
  }
}

const failures = [];
for (const dir of [
  "scripts",
  "tests",
  "e2e",
  "tests-e2e",
  "examples",
  "skills",
]) {
  walk(path.join(root, dir), failures);
}
const packagesDir = path.join(root, "packages");
if (existsSync(packagesDir)) {
  for (const name of readdirSync(packagesDir)) {
    walk(path.join(packagesDir, name, "src"), failures);
    walk(path.join(packagesDir, name, "tests"), failures);
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("check-file-names: all files and folders obey kebab-case.");
