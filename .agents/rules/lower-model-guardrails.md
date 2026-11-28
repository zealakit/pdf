---
trigger: always_on
description: Mandatory anti-hallucination, version-lock, Oxc/node:test, skill, branch, and commit rules for @zealakit/pdf
---

# Mandatory `@zealakit/pdf` Guardrails

1. Read `../_plan/00-lower-model-rules-1.md`, `../_plan/00-lower-model-rules-2.md`, and the active plan part before editing.
2. Keep `"version": "1.0.0-beta.1"` on every `package.json` and `Cargo.toml` (`D23`). Work only on `feat/pdf-mvp`; never commit on `main` or include co-author trailers.
3. `@zealakit/pdf` keeps `"dependencies": {}`, `"peerDependencies": {}`, zero DOM globals, and root `.` never statically imports `./render` (`[PDF-TOP-01]`, `[PDF-TOP-02]`).
4. UI packages import ONLY the 8 verified `@zealakit/ui-engine` entry points (`.`, `./pointer`, `./keyboard`, `./position`, `./floating`, `./presence`, `./drag`, `./clipboard`) and maintain strict `X36` isolation.
5. Use `oxlint@1.94.0`, `oxfmt@0.79.0`, and `node:test` + `happy-dom@^21.0.4` against built `dist/`. Never use `eslint`, `prettier`, or `vitest`.
6. Enforce `type` aliases only (zero `interface`, zero `any`, zero `!` in `src/**`), strict `kebab-case` filenames (`X30`), `asChild` only (Vue pure `.ts` `h()`, Svelte `svelte-package`), raw `+simd128` Wasm ABI, and all 16 `NS3` sink bans.
