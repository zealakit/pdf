import assert from "node:assert/strict";
import { existsSync, lstatSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, it } from "node:test";

const root = process.cwd();

describe("step-1b pdf scaffold invariants", () => {
  it("locks root manifest and Cargo workspace at 1.0.0-beta.1", () => {
    const pkg = JSON.parse(
      readFileSync(path.join(root, "package.json"), "utf8"),
    ) as {
      readonly version: string;
      readonly private: boolean;
      readonly devDependencies: Readonly<Record<string, string>>;
    };
    assert.equal(pkg.version, "1.0.0-beta.1");
    assert.equal(pkg.private, true);
    assert.equal(
      pkg.devDependencies["@zealakit/ui-engine"],
      "link:../../../starup-projects/ui-engine",
    );

    const cargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
    assert.match(cargo, /version\s*=\s*"1\.0\.0-beta\.1"/);
  });

  it("enforces single-threaded +simd128 wasm flags without atomics", () => {
    const cfg = readFileSync(path.join(root, ".cargo", "config.toml"), "utf8");
    assert.match(cfg, /\+simd128/);
    assert.equal(cfg.includes("+atomics"), false);
  });

  it("keeps root AGENTS.md, CLAUDE.md, and .cursor as .agents symlinks", () => {
    assert.equal(
      lstatSync(path.join(root, "AGENTS.md")).isSymbolicLink(),
      true,
    );
    assert.equal(
      lstatSync(path.join(root, "CLAUDE.md")).isSymbolicLink(),
      true,
    );
    assert.equal(lstatSync(path.join(root, ".cursor")).isSymbolicLink(), true);
    assert.equal(existsSync(path.join(root, ".oxlintrc.json")), true);
    assert.equal(existsSync(path.join(root, ".oxfmtrc.json")), true);
    assert.equal(existsSync(path.join(root, "size-baseline.json")), true);
  });
});
