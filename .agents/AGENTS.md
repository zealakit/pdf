# `@zealakit/pdf` Repository Guide

Standalone monorepo (`github.com/zealakit/pdf`) for `@zealakit/pdf` and `@zealakit/pdf-{vanilla,react,vue,svelte}`.

- **Specs & Plans:** Normative specs live in `../_spec/pdf-spec.md`; sequential execution plans live in `../_plan/README.md`.
- **9-Locale Docs:** Root `README.md` is a short overview at root `README.md`, with 9-locale overviews in `docs/overview/overview.<locale>.md` and `docs/packages/<pkg>/overview.<locale>.md`, plus concise real `packages/<pkg>/README.md` npm cards (verified by `pnpm readme:check`).
- **Version Freeze (`D23`):** All `package.json` manifests and `Cargo.toml` `[workspace.package]` stay pinned at `"version": "1.0.0-beta.2"`. Never bump versions, tag, or publish, except my approvement.
- **Branch & Commit Hygiene (`D18`):** Work strictly on `feat/pdf-mvp` (never `main`, `develop`, `staging`, or detached `HEAD`). Commit single-subject conventional messages (`<= 72` chars) with zero co-author or AI attribution trailers.
- **Universal Core & Dual-Wasm Split (`[PDF-TOP-01]`, `[PDF-TOP-02]`):** `packages/pdf` keeps `"dependencies": {}`, `"peerDependencies": {}`, zero DOM globals, and root `.` never statically imports `./render` (`pdf_render_wasm.wasm`).
- **UI Engine & `X36` Isolation (`[PDF-TOP-04]`, `[PDF-TOP-05]`):** UI adapters import ONLY from the 8 verified `@zealakit/ui-engine` public entry points (`.`, `./pointer`, `./keyboard`, `./position`, `./floating`, `./presence`, `./drag`, `./clipboard`), linked locally via `link:../../../starup-projects/ui-engine` (root) and `link:../../../../../starup-projects/ui-engine` (`packages/*`), with zero sibling Zealakit component references.
- **Toolchain & Code Rules:** Use `oxlint@1.94.0` + `oxfmt@0.79.0`, `node:test` + `happy-dom@^21.0.4`, strict `type` aliases only (zero `interface`, zero `any`, zero `!` in `src/**`), strict `kebab-case` file/folder names (`X30`), `asChild` only (pure `.ts` Vue, `svelte-package` for Svelte), raw single-threaded `+simd128` Wasm ABI, and zero unsafe HTML/style/eval sinks (`NS3`).
