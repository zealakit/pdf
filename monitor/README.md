# Dependency Monitor

Local web dashboard for viewing, comparing, and updating dependency versions in the **Zealakit PDF** pnpm monorepo.

This folder follows the shared Zealakit Dependency Monitor architecture (vanilla HTML + Pico CSS, zero extra npm dependencies beyond what the host repo already uses for Node/TypeScript).

Zealakit PDF-specific adaptations: repository name, published npm packages (`@zealakit/pdf`, `@zealakit/pdf-vanilla`, `@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`), full Rust/Cargo support (`Cargo.toml`, `crates/*/Cargo.toml`, `Cargo.lock`, and `crates.io` lookups), Rust/Wasm + TypeScript stack notes in the AI prompt templates, `catalog:` / `workspace:true` / `path:` specs treated as local, and post-write lockfile refresh via `pnpm install --lockfile-only --ignore-scripts` (Node) or `cargo update --workspace` (Rust).

## What it does

- Scans **root** `package.json`, **`packages/*/package.json`**, **root** `Cargo.toml`, and **`crates/*/Cargo.toml`**
- Shows declared ranges, lockfile-resolved versions (`pnpm-lock.yaml` / `Cargo.lock`), and registry latest/patch/minor/major from npm and crates.io
- Groups dependencies into **one card per manifest** (Root, `packages/*`, Cargo Workspace, `crates/*`)
- Lets you pick a target version per row and update individually or in bulk
- Generates an **AI check prompt** and an **AI auto-upgrade prompt** (copy/paste into an external coding agent) — never calls an AI API itself

## What it never does

- Scan or modify `examples/**`
- Publish to npm or crates.io
- Auto-upgrade on server start
- Accept arbitrary filesystem paths or shell commands from the browser
- Edit lockfiles by hand (lockfile refresh goes through `pnpm install --lockfile-only --ignore-scripts` or `cargo update --workspace`)

## Layout

```text
monitor/
├── index.html      # Dashboard UI (served at GET /)
├── server.ts       # Local HTTP API + filesystem / registry / pnpm ops
├── tsconfig.json   # Typecheck for server.ts
├── reports/        # Optional local report output directory
└── README.md       # This file
```

## Requirements

- Node.js 22.18+ (`pnpm monitor` runs `node --strip-types monitor/server.ts`)
- pnpm workspace (refreshes the lockfile with `pnpm install --lockfile-only --ignore-scripts`)
- Root `package.json` + `packages/*`

## Start

From the repository root:

```bash
pnpm monitor
```

Open **http://127.0.0.1:4177** (binds to localhost only; override with `MONITOR_PORT`). If the port is taken, the server tries the next ports up to `+20`.

Typecheck:

```bash
pnpm exec tsc -p monitor/tsconfig.json --noEmit
```

## Monitoring scope

| Included | Excluded |
| --- | --- |
| Root `package.json` + `packages/*/package.json` | `examples/**` |
| Root `Cargo.toml` + `crates/*/Cargo.toml` | `node_modules/`, `dist/`, `wasm/`, `target/`, `artifacts/` |
| Node (`dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies`) & Cargo (`dependencies`, `dev-dependencies`, `build-dependencies`, `workspace.dependencies`) | |

Manifest ids used by the API/UI:

| Id | Meaning |
| --- | --- |
| `.` | Repository root (`package.json`) |
| `packages/<name>` | Workspace package under `packages/` |
| `cargo:.` | Cargo workspace root (`Cargo.toml`) |
| `crates/<name>` | Rust crate under `crates/` |

Discovery is **explicit** (root + `readdir` of `packages/`).

## Architecture

```text
Browser (index.html)
    │  fetch /api/*
    ▼
server.ts  ──► read/write approved package.json files
           ──► query registry.npmjs.org (cached per process)
           ──► execFile("pnpm", ["install", "--lockfile-only", "--ignore-scripts"]) after successful writes
```

- **UI** never talks to the filesystem, registry, or package manager directly.
- **Server** validates every mutation against the known manifest list.
- On package-manager failure after a write, the previous `package.json` content is restored.

## Data model (API rows)

Each dependency declaration becomes one row:

| Field | Description |
| --- | --- |
| `id` | Stable key: `{manifestId}::{depType}::{dependency}` |
| `dependency` | Package name on npm |
| `manifestId` | `.` or `packages/<name>` |
| `packageName` | `name` from that manifest |
| `depType` | `dependencies` \| `devDependencies` \| `peerDependencies` \| `optionalDependencies` |
| `declared` | Version range/string in the manifest |
| `resolved` | Lockfile version when parsed from `pnpm-lock.yaml` |
| `ecosystem` | Currently `"node"` |
| `local` | `true` for `workspace:` / `file:` / `link:` / `portal:` / `catalog:` / git-url style specs |
| `registry` | Latest/patch/minor/major, version list, deprecated flag, classification, optional error |

### Update classifications

| Classification | Meaning |
| --- | --- |
| `up-to-date` | Declared base ≥ latest stable |
| `patch-available` | Newer patch within same major.minor |
| `minor-available` | Newer minor within same major |
| `major-available` | Newer major exists |
| `deprecated` | Registry marks package/version deprecated |
| `registry-check-failed` | Network/HTTP/parse failure (not treated as up-to-date) |
| `skipped` | Non-registry / local spec |

Summary cards count **unique dependency names** (worst classification wins across locations), not raw declaration rows.

## HTTP API

All JSON. Local `Host` only (`127.0.0.1` / `localhost`).

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/` | Serve `index.html` |
| `GET` | `/api/packages` | Monitored manifests |
| `GET` | `/api/dependencies` | All rows + `summary` |
| `GET` | `/api/summary` | Counters only |
| `POST` | `/api/refresh` | Clear registry cache, reload rows |
| `GET` | `/api/versions?name=` | Registry info for one package |
| `POST` | `/api/update` | Update one declaration |
| `POST` | `/api/update-bulk` | Update many declarations |

### Update payload

```json
{
  "manifestId": ".",
  "dependency": "typescript",
  "depType": "devDependencies",
  "targetVersion": "6.0.3",
  "preserveRange": true,
  "dryRun": false,
  "allowMajor": false
}
```

| Field | Notes |
| --- | --- |
| `manifestId` | Must match a discovered manifest; `examples/*` rejected |
| `targetVersion` | Exact semver (no path/`..`/whitespace); range prefix re-applied when `preserveRange` is true (`^` / `~`) |
| `dryRun` | Plan only; no writes |
| `allowMajor` | Major bumps refused unless `true` |

## UI behavior

### Header actions

| Action | Behavior |
| --- | --- |
| **Refresh Data** | `POST /api/refresh` |
| **Get AI Check Prompt** | Builds a copyable check prompt from selected outdated rows, or outdated rows in the **current filter view** if none selected. Includes each row’s selected target version. Does not modify packages. |
| **Get AI Upgrade Prompt** | Builds a copyable prompt that tells the agent to **apply** upgrades to the latest stable versions (majors included), then verify with `pnpm build:ts`, `pnpm vendor:core`, `pnpm typecheck`, `pnpm test`, `pnpm test:step-1b`, `pnpm lint`, `pnpm format:check`, Cargo checks, and boundary checks. Same row scope. The monitor still does not write files. |
| **Update All Outdated** | Opens a **review dialog** (not an immediate upgrade). Targets default to conservative patch/minor. User can change/remove rows, then confirm. |

## Security model

- Bind `127.0.0.1` only
- Reject non-local `Host` headers
- Reject cross-origin and non-JSON `POST` mutation requests (`Origin`, `Sec-Fetch-Site`, `Content-Type`)
- Resolve packages only via discovered manifest ids (no client-supplied absolute paths)
- `execFile` with fixed argv (`pnpm install --lockfile-only --ignore-scripts`) — no user-controlled shell strings
- Registry failures surface as `registry-check-failed`, never as “up to date”

## Current Zealakit PDF defaults

| Setting | Value |
| --- | --- |
| Package managers | pnpm (`packageManager` in root `package.json`) + Cargo (`Cargo.toml`) |
| Scope | root + `packages/{pdf,pdf-vanilla,pdf-react,pdf-vue,pdf-svelte,ui-core,conformance}` + `Cargo.toml` + `crates/*` |
| Excluded | `examples/**`, `packages/*/wasm/**`, `target/**` |
| URL | http://127.0.0.1:4177 |
| Stack | Multi-ecosystem (`ecosystem: "node" \| "rust"`) |
| Post-write | `pnpm install --lockfile-only --ignore-scripts` (Node), `cargo update --workspace` (Rust) |
