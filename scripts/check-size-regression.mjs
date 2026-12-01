#!/usr/bin/env node
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const baselinePath = path.join(root, "size-baseline.json");
const baseline = JSON.parse(readFileSync(baselinePath, "utf8"));
const writeMode = process.argv.includes("--write");

const measured = {};
const failures = [];
for (const [relPath, ceiling] of Object.entries(baseline.ceilingsGzBytes)) {
  const full = path.join(root, relPath);
  if (!existsSync(full)) {
    failures.push(`${relPath}: missing built asset`);
    continue;
  }
  const gzBytes = gzipSync(readFileSync(full), { level: 9 }).byteLength;
  measured[relPath] = gzBytes;
  if (gzBytes > ceiling) {
    failures.push(`${relPath}: ${gzBytes} B gz > ceiling ${ceiling} B gz`);
  }
}

if (writeMode) {
  baseline.lastMeasuredGzBytes = measured;
  writeFileSync(baselinePath, `${JSON.stringify(baseline, null, 2)}\n`);
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log(
  `check-size-regression: verified ${Object.keys(measured).length} built asset(s) within ceilings.`,
);
