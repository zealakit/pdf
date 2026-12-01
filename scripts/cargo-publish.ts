#!/usr/bin/env node
/**
 * Manual crates.io publish helper for zealakit-pdf Rust crates in dependency order.
 *
 *   pnpm cargo:publish:check
 *   pnpm cargo:publish:all [--allow-dirty] [--dry-run]
 *   node --strip-types scripts/cargo-publish.ts <check|common|core|render|umbrella|all>
 */
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const PROJECT_ROOT = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);

type CrateId = "common" | "core" | "render" | "umbrella";
type Command = "check" | CrateId | "all";

type CrateMeta = {
  readonly id: CrateId;
  readonly name: string;
  readonly waitAfterPublishMs: number;
};

const CRATES: readonly CrateMeta[] = [
  { id: "common", name: "zealakit-pdf-common", waitAfterPublishMs: 15_000 },
  { id: "core", name: "zealakit-pdf-core", waitAfterPublishMs: 15_000 },
  { id: "render", name: "zealakit-pdf-render", waitAfterPublishMs: 15_000 },
  { id: "umbrella", name: "zealakit-pdf", waitAfterPublishMs: 0 },
];

function fail(message: string): never {
  console.error(`cargo-publish: ${message}`);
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
const cmd = (rawArgs[0] ?? "check") as Command;
const allowDirty = rawArgs.includes("--allow-dirty");
const dryRun = rawArgs.includes("--dry-run");

if (cmd === "check") {
  runInherited("node", ["scripts/check-cargo-publish.mjs"]);
  console.log("cargo-publish: check passed.");
  process.exit(0);
}

const targets = cmd === "all" ? CRATES : CRATES.filter((c) => c.id === cmd);
if (targets.length === 0) {
  fail(
    `unknown target "${cmd}". Expected check | common | core | render | umbrella | all`,
  );
}

for (const crate of targets) {
  const args = ["publish", "-p", crate.name];
  if (allowDirty) args.push("--allow-dirty");
  if (dryRun) args.push("--dry-run");
  runInherited("cargo", args);
  if (!dryRun && crate.waitAfterPublishMs > 0) {
    console.log(
      `cargo-publish: waiting ${crate.waitAfterPublishMs / 1000}s for crates.io index...`,
    );
    await new Promise((r) => setTimeout(r, crate.waitAfterPublishMs));
  }
}
