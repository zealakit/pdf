# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

[English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md) · [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md) · [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md) · [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md) · [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md) · [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md) · [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md) · [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md) · [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)

A fast, zero-dependency Rust/WebAssembly PDF toolkit for **Browsers, Node.js (`>=20`), Bun, Edge runtimes, and AI Agents** — with optional headless UI adapters for **React, Vue 3, Svelte 5, and Vanilla DOM**.

Status: **`1.0.0-beta.3` — beta pre-release; APIs may change until `1.0.0`.**

> **Note**
> `@zealakit/pdf` is a dual-Wasm PDF engine (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) with zero runtime dependencies. The four UI adapters (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) provide view-only headless primitives (`asChild`, zero default CSS); interactive editing controls belong in your application using `@zealakit/pdf`.

## Highlights

- **Zero-dependency Rust/Wasm engine**: Parse, extract text/tables, manipulate pages, fill forms, generate PDFs, sign with PAdES, convert to PDF/A-2b, and rasterize via `@zealakit/pdf/render`.
- **View-only headless UI adapters**: Composable, zero-CSS primitives (`9` tree-shakeable subpaths, `asChild`) for React, Vue 3, Svelte 5, and Vanilla DOM.
- **AI-ready & runtime-agnostic**: Built-in `/tools` for AI agents and identical behavior across Browsers, Node.js, Bun, and Edge workers.

## Quick Install

```bash
# Core PDF engine (required)
pnpm add @zealakit/pdf

# Optional: pick a view-only UI adapter for your framework
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

## Packages

- [`@zealakit/pdf`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md) — Core Rust/Wasm PDF parser, extractor, manipulator, generator, signer, and rasterizer.
- [`@zealakit/pdf-react`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md) — Composable, view-only headless React primitives (`asChild`, zero default CSS).
- [`@zealakit/pdf-vue`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.en-US.md) — Composable, view-only headless Vue 3 primitives (`h()` + `asChild`, zero default CSS).
- [`@zealakit/pdf-svelte`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.en-US.md) — Composable, view-only headless Svelte 5 primitives (`$props()` + `asChild` + `child` snippet).
- [`@zealakit/pdf-vanilla`](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.en-US.md) — Zero-style, view-only programmatic Vanilla DOM adapter.

---

### 👉 [Read full documentation](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md)

---

## License

MIT © nqhed - Huy Ed. Nguyen
