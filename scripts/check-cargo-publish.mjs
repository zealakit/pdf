#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));

const CRATE_ORDER = [
  { name: "zealakit-pdf-common", dir: "crates/pdf-common" },
  { name: "zealakit-pdf-core", dir: "crates/pdf-core-wasm" },
  { name: "zealakit-pdf-render", dir: "crates/pdf-render-wasm" },
  { name: "zealakit-pdf", dir: "crates/zealakit-pdf" },
];

const failures = [];
const expectedVersion = JSON.parse(
  readFileSync(path.join(root, "package.json"), "utf8"),
).version;
const escapedVersion = expectedVersion.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const rootCargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
if (!new RegExp(`version\\s*=\\s*"${escapedVersion}"`).test(rootCargo)) {
  failures.push(`root Cargo.toml version must be pinned to ${expectedVersion}`);
}

for (const crate of CRATE_ORDER) {
  const dir = path.join(root, crate.dir);
  const cargoPath = path.join(dir, "Cargo.toml");
  if (!existsSync(cargoPath)) {
    failures.push(`${crate.name}: missing ${crate.dir}/Cargo.toml`);
    continue;
  }
  const toml = readFileSync(cargoPath, "utf8");
  for (const field of [
    `name = "${crate.name}"`,
    "version.workspace = true",
    "license.workspace = true",
    "authors.workspace = true",
    "repository.workspace = true",
    "homepage.workspace = true",
    "description =",
    'readme = "README.md"',
    "keywords =",
    "categories =",
  ]) {
    if (!toml.includes(field)) {
      failures.push(`${crate.name}: Cargo.toml missing "${field}"`);
    }
  }
  if (!existsSync(path.join(dir, "README.md"))) {
    failures.push(`${crate.name}: missing ${crate.dir}/README.md`);
  }

  for (const line of toml.split("\n")) {
    if (
      line.includes('path = "../') &&
      !line.includes(`version = "${expectedVersion}"`)
    ) {
      failures.push(
        `${crate.name}: path dependency missing explicit version = "${expectedVersion}": ${line.trim()}`,
      );
    }
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}

const rootPkgRes = spawnSync(
  "cargo",
  [
    "package",
    "--offline",
    "--no-verify",
    "--allow-dirty",
    "-p",
    "zealakit-pdf-common",
  ],
  { cwd: root, encoding: "utf8" },
);
if (rootPkgRes.status !== 0) {
  console.error(
    `check-cargo-publish: cargo package failed for zealakit-pdf-common:\n${rootPkgRes.stderr || rootPkgRes.stdout}`,
  );
  process.exit(rootPkgRes.status ?? 1);
}

for (const crate of CRATE_ORDER) {
  const listRes = spawnSync(
    "cargo",
    ["package", "--list", "--allow-dirty", "-p", crate.name],
    { cwd: root, encoding: "utf8" },
  );
  if (listRes.status !== 0) {
    console.error(
      `check-cargo-publish: cargo package --list failed for ${crate.name}:\n${listRes.stderr || listRes.stdout}`,
    );
    process.exit(listRes.status ?? 1);
  }
}

console.log(
  `check-cargo-publish: verified ${CRATE_ORDER.length} crate(s) are ready for crates.io.`,
);
