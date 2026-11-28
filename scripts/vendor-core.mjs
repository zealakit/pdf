#!/usr/bin/env node
import {
  cpSync,
  existsSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const coreDist = path.join(root, "packages", "ui-core", "dist");
const SPECIFIER_RE = /(["'])@zealakit\/pdf-ui-core(?:\/(view|extensions))?\1/g;

function rewrite(dir, vendorPath) {
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) {
      if (entry === "vendor") continue;
      rewrite(full, vendorPath);
      continue;
    }
    if (!/\.(?:js|d\.ts|svelte)$/.test(entry)) continue;
    const source = readFileSync(full, "utf8");
    if (!source.includes("@zealakit/pdf-ui-core")) continue;
    const next = source.replace(SPECIFIER_RE, (_m, _q, sub) => {
      const targetFile =
        sub === "view"
          ? path.join(vendorPath, "controllers", "viewer-controller.js")
          : sub === "extensions"
            ? path.join(vendorPath, "controllers", "editor-extensions.js")
            : path.join(vendorPath, "index.js");
      const rel = path
        .relative(path.dirname(full), targetFile)
        .split(path.sep)
        .join("/");
      return JSON.stringify(rel.startsWith(".") ? rel : `./${rel}`);
    });
    writeFileSync(full, next);
  }
}

function vendorInto(targetRel) {
  const adapterDist = path.join(root, targetRel, "dist");
  if (!existsSync(adapterDist)) return false;
  const vendorPath = path.join(adapterDist, "vendor", "ui-core");
  rmSync(path.join(adapterDist, "vendor"), { recursive: true, force: true });
  cpSync(coreDist, vendorPath, { recursive: true });
  rewrite(adapterDist, vendorPath);
  console.log(`vendor-core: vendored ${path.relative(root, vendorPath)}`);
  return true;
}

if (!existsSync(coreDist)) {
  console.log("vendor-core: packages/ui-core/dist not present yet; skipping.");
  process.exit(0);
}

const arg = process.argv[2];
if (arg) {
  if (!vendorInto(arg)) process.exit(1);
} else {
  for (const fw of ["vanilla", "react", "vue", "svelte"]) {
    vendorInto(path.join("packages", `pdf-${fw}`));
  }
}
