#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const CRATES = ["pdf-core-wasm", "pdf-render-wasm"];

const hasWasmOpt =
  spawnSync("wasm-opt", ["--version"], { stdio: "ignore" }).status === 0;
let built = 0;
for (const crate of CRATES) {
  if (!existsSync(path.join(root, "crates", crate, "Cargo.toml"))) continue;
  const res = spawnSync(
    "cargo",
    ["build", "--release", "--target", "wasm32-unknown-unknown", "-p", crate],
    { cwd: root, stdio: "inherit" },
  );
  if (res.status !== 0) process.exit(res.status ?? 1);
  const wasmFile = `${crate.replaceAll("-", "_")}.wasm`;
  const srcWasm = path.join(
    root,
    "target",
    "wasm32-unknown-unknown",
    "release",
    wasmFile,
  );
  const destDir = path.join(root, "packages", "pdf", "wasm");
  mkdirSync(destDir, { recursive: true });
  const destWasm = path.join(destDir, wasmFile);
  if (hasWasmOpt) {
    const opt = spawnSync(
      "wasm-opt",
      ["-Os", "--enable-simd", "-o", destWasm, srcWasm],
      { stdio: "inherit" },
    );
    if (opt.status !== 0) process.exit(opt.status ?? 1);
  } else {
    console.warn(`build-wasm: wasm-opt not found on PATH; copying ${wasmFile}`);
    copyFileSync(srcWasm, destWasm);
  }
  built += 1;
}
console.log(`build-wasm: processed ${built} crate(s).`);
