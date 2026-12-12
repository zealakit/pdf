#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const manifests = [path.join(root, "package.json")];
for (const sub of ["packages", "examples"]) {
  const dir = path.join(root, sub);
  if (!existsSync(dir)) continue;
  for (const name of readdirSync(dir)) {
    const p = path.join(dir, name, "package.json");
    if (existsSync(p)) manifests.push(p);
  }
}

const localLinks = [];
for (const p of manifests) {
  const pkg = JSON.parse(readFileSync(p, "utf8"));
  for (const sec of [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
  ]) {
    const deps = pkg[sec] ?? {};
    for (const [name, ver] of Object.entries(deps)) {
      if (
        typeof ver === "string" &&
        (ver.startsWith("link:") ||
          ver.startsWith("file:") ||
          ver.startsWith("portal:"))
      ) {
        localLinks.push(`${path.relative(root, p)} -> ${sec}.${name}: ${ver}`);
      }
    }
  }
}

if (localLinks.length > 0) {
  console.error(
    `check-local-engine: ${localLinks.length} pre-publish local link(s):\n${localLinks.join("\n")}`,
  );
  process.exit(1);
}
console.log(
  "check-local-engine: no local link:/file:/portal: dependencies present.",
);
