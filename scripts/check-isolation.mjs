#!/usr/bin/env node
import {
  lstatSync,
  readdirSync,
  readFileSync,
  realpathSync,
  statSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SELF = "pdf";
const COMPONENTS = [
  "overlay",
  "treeview",
  "omniselect",
  "chrono",
  "notice",
  "pattern-input",
  "datagrid",
  "disclosure",
  "quill",
  "media",
].filter((n) => n !== SELF);
const NAMES = COMPONENTS.join("|");
const PATTERN = new RegExp(`@zealakit/(?:${NAMES})(?![a-zA-Z0-9])`, "g");
const SIBLING_PATH = new RegExp(
  `(?:^|[^\\w.-])(?:\\.\\./)+(?:${NAMES})(?=[/\\\\\\s"'\`),;]|$)`,
  "g",
);
const SKIP_DIRS = new Set([
  "node_modules",
  ".git",
  "dist",
  "target",
  "build",
  "coverage",
  "artifacts",
  ".next",
  ".svelte-kit",
  "test-results",
  ".turbo",
  ".pnpm-store",
]);
const SKIP_FILE =
  /(^|\/)(README[^/]*|CHANGELOG[^/]*|pnpm-lock\.yaml|package-lock\.json|yarn\.lock|bun\.lockb|.*\.tsbuildinfo|scripts\/check-isolation\.mjs)$/i;

function* walk(dir, seen = new Set()) {
  let real;
  try {
    real = realpathSync(dir);
  } catch {
    return;
  }
  if (seen.has(real)) return;
  seen.add(real);
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const stats = lstatSync(full);
    if (stats.isSymbolicLink()) {
      let target;
      try {
        target = realpathSync(full);
      } catch {
        continue;
      }
      const targetStats = statSync(target);
      if (targetStats.isDirectory()) yield* walk(full, seen);
      else if (targetStats.isFile()) yield { file: full, read: target };
      continue;
    }
    if (stats.isDirectory()) {
      if (!SKIP_DIRS.has(entry)) yield* walk(full, seen);
      continue;
    }
    if (stats.isFile()) yield { file: full, read: full };
  }
}

const rootDir = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const failures = [];
for (const { file, read } of walk(rootDir)) {
  const relative = path.relative(rootDir, file).split(path.sep).join("/");
  if (SKIP_FILE.test(relative)) continue;
  let text;
  try {
    text = readFileSync(read, "utf8");
  } catch {
    continue;
  }
  for (const match of text.matchAll(PATTERN)) {
    const line = text.slice(0, match.index ?? 0).split("\n").length;
    failures.push(`${relative}:${line}: ${match[0]}`);
  }
  for (const match of text.matchAll(SIBLING_PATH)) {
    const line = text.slice(0, match.index ?? 0).split("\n").length;
    failures.push(`${relative}:${line}: sibling path ${match[0].trim()}`);
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("check-isolation: zero sibling component references.");
