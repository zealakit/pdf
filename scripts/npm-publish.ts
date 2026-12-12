#!/usr/bin/env node
/**
 * Manual npm publish helper for @zealakit/pdf packages.
 *
 *   pnpm npm:publish:check
 *   pnpm npm:publish:all [--tag beta] [--dry-run]
 */
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const PROJECT_ROOT = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);
const ARTIFACT_DIR = path.join(PROJECT_ROOT, "artifacts");

const PUBLIC_PACKAGES = [
  "@zealakit/pdf",
  "@zealakit/pdf-vanilla",
  "@zealakit/pdf-react",
  "@zealakit/pdf-vue",
  "@zealakit/pdf-svelte",
] as const;

function fail(message: string): never {
  console.error(`npm-publish: ${message}`);
  process.exit(1);
}

function runInherited(command: string, args: readonly string[]): void {
  const res = spawnSync(command, args, {
    cwd: PROJECT_ROOT,
    stdio: "inherit",
    env: process.env,
  });
  if (res.error) {
    fail(`could not run ${command}: ${res.error.message}`);
  }
  if (res.status !== 0) {
    fail(
      `\`${command} ${args.join(" ")}\` failed with exit code ${res.status ?? 1}.`,
    );
  }
}

const rawArgs = process.argv.slice(2);
const cmd = rawArgs[0] ?? "check";
const dryRun = rawArgs.includes("--dry-run");
const tagIdx = rawArgs.indexOf("--tag");
let distTag = "beta";
if (tagIdx !== -1) {
  const candidate = rawArgs[tagIdx + 1];
  if (!candidate || candidate.startsWith("-") || /\s/.test(candidate)) {
    fail("missing or invalid value for --tag");
  }
  distTag = candidate;
}

function packAndVerifyTarballs(): string[] {
  runInherited("node", ["scripts/pack-packages.mjs"]);
  const tarballs = fs
    .readdirSync(ARTIFACT_DIR)
    .filter((f) => f.endsWith(".tgz"))
    .sort();
  if (tarballs.length !== PUBLIC_PACKAGES.length) {
    fail(
      `expected ${PUBLIC_PACKAGES.length} tarballs in artifacts/, found ${tarballs.length}`,
    );
  }
  for (const tgz of tarballs) {
    const list = spawnSync("tar", ["-tzf", path.join(ARTIFACT_DIR, tgz)], {
      cwd: PROJECT_ROOT,
      encoding: "utf8",
    });
    if (list.status !== 0) fail(`could not list ${tgz}`);
    const entries = list.stdout.split("\n").filter(Boolean);
    for (const req of [
      "package/package.json",
      "package/README.md",
      "package/LICENSE",
      "package/dist/index.js",
      "package/dist/index.d.ts",
    ]) {
      if (!entries.includes(req)) {
        fail(`${tgz}: missing required entry ${req}`);
      }
    }
    const forbidden: readonly RegExp[] = [
      /\/src\//,
      /\/tests\//,
      /(^|\/)node_modules\//,
      /(^|\/)\.npmrc$/,
      /(^|\/)\.env(?:\.|$)/,
      /(^|\/)pnpm-lock\.yaml$/,
      /(^|\/)\.tsbuildinfo$/,
    ];
    for (const entry of entries) {
      if (forbidden.some((re) => re.test(entry))) {
        fail(`${tgz}: forbidden file in tarball: ${entry}`);
      }
    }
    if (/^zealakit-pdf-\d+\./.test(tgz)) {
      if (
        !entries.includes("package/wasm/pdf_core_wasm.wasm") ||
        !entries.includes("package/wasm/pdf_render_wasm.wasm")
      ) {
        fail(`${tgz}: missing Wasm binaries in package/wasm/`);
      }
    }
  }
  return tarballs;
}

if (cmd === "check") {
  const tarballs = packAndVerifyTarballs();
  console.log(
    `npm-publish: verified ${tarballs.length} tarball(s) in artifacts/.`,
  );
  process.exit(0);
}

if (cmd !== "all") {
  fail(`unknown command "${cmd}". Expected check | all`);
}

const tarballs = packAndVerifyTarballs();
for (const tgz of tarballs) {
  const args = [
    "publish",
    path.join(ARTIFACT_DIR, tgz),
    "--access",
    "public",
    "--tag",
    distTag,
  ];
  if (dryRun) args.push("--dry-run");
  runInherited("npm", args);
}
