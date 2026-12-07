#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));

const installedTargets = spawnSync(
  "rustup",
  ["target", "list", "--installed"],
  {
    encoding: "utf8",
  },
);
if (installedTargets.status === 0) {
  const targets = installedTargets.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  if (!targets.includes("wasm32-unknown-unknown")) {
    console.error(
      "build-wasm: missing Rust target 'wasm32-unknown-unknown'. Install it with: rustup target add wasm32-unknown-unknown",
    );
    process.exit(1);
  }
}

const CRATES = [
  {
    pkg: "zealakit-pdf-core",
    dir: "pdf-core-wasm",
    wasm: "pdf_core_wasm.wasm",
  },
  {
    pkg: "zealakit-pdf-render",
    dir: "pdf-render-wasm",
    wasm: "pdf_render_wasm.wasm",
  },
];

const hasWasmOpt =
  spawnSync("wasm-opt", ["--version"], { stdio: "ignore" }).status === 0;
let built = 0;
for (const crate of CRATES) {
  if (!existsSync(path.join(root, "crates", crate.dir, "Cargo.toml"))) continue;
  const res = spawnSync(
    "cargo",
    [
      "build",
      "--release",
      "--target",
      "wasm32-unknown-unknown",
      "-p",
      crate.pkg,
    ],
    { cwd: root, stdio: "inherit" },
  );
  if (res.status !== 0) process.exit(res.status ?? 1);
  const srcWasm = path.join(
    root,
    "target",
    "wasm32-unknown-unknown",
    "release",
    crate.wasm,
  );
  const destDir = path.join(root, "packages", "pdf", "wasm");
  mkdirSync(destDir, { recursive: true });
  const destWasm = path.join(destDir, crate.wasm);
  if (hasWasmOpt) {
    const opt = spawnSync(
      "wasm-opt",
      ["-Os", "--enable-simd", "-o", destWasm, srcWasm],
      { stdio: "inherit" },
    );
    if (opt.status !== 0) process.exit(opt.status ?? 1);
  } else {
    console.warn(
      `build-wasm: wasm-opt not found on PATH; copying ${crate.wasm}`,
    );
    copyFileSync(srcWasm, destWasm);
  }
  built += 1;
}
console.log(`build-wasm: processed ${built} crate(s).`);
