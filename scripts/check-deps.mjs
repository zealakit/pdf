#!/usr/bin/env node
import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const packagesDir = path.join(root, "packages");
const failures = [];
const rootPkg = JSON.parse(
  readFileSync(path.join(root, "package.json"), "utf8"),
);
if (rootPkg.version !== "1.0.0-beta.2")
  failures.push("root version must be 1.0.0-beta.2");

if (existsSync(packagesDir)) {
  for (const dirName of readdirSync(packagesDir)) {
    const pkgPath = path.join(packagesDir, dirName, "package.json");
    if (!existsSync(pkgPath)) continue;
    const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
    if (pkg.version !== "1.0.0-beta.2")
      failures.push(`${dirName}: version must be 1.0.0-beta.2`);
    if (pkg.name === "@zealakit/pdf") {
      if (Object.keys(pkg.dependencies ?? {}).length !== 0)
        failures.push("pdf: dependencies must be {}");
      if (Object.keys(pkg.peerDependencies ?? {}).length !== 0)
        failures.push("pdf: peerDependencies must be {}");
    } else if (pkg.private === false) {
      if (Object.keys(pkg.dependencies ?? {}).length !== 0)
        failures.push(`${dirName}: dependencies must be {}`);
      if (pkg.peerDependencies?.["@zealakit/pdf"] !== "^1.0.0-beta.2")
        failures.push(`${dirName}: missing @zealakit/pdf ^1.0.0-beta.2 peer`);
      if (pkg.peerDependencies?.["@zealakit/ui-engine"] !== "^1.0.0-beta.3")
        failures.push(
          `${dirName}: missing @zealakit/ui-engine ^1.0.0-beta.3 peer`,
        );
    }
  }
}
if (failures.length > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("check-deps: all dependency and version invariants passed.");
