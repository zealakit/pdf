# @zealakit/pdf

![Zealakit PDF cover](https://github.com/zealakit/pdf/blob/main/assets/images/pdf-cover.jpg?raw=true)

A fast, zero-dependency Rust/WebAssembly PDF toolkit for **Browsers, Node.js (`>=20`), Bun, Edge runtimes, and AI Agents** — with optional headless UI adapters for **React, Vue 3, Svelte 5, and Vanilla DOM**.

Status: **`1.0.0-beta.2` — beta pre-release; APIs may change until `1.0.0`.**

> **Note**
> `@zealakit/pdf` is a dual-Wasm PDF engine (`pdf_core_wasm.wasm` + `pdf_render_wasm.wasm`) with zero runtime dependencies. The four UI adapters (`@zealakit/pdf-react`, `@zealakit/pdf-vue`, `@zealakit/pdf-svelte`, `@zealakit/pdf-vanilla`) provide view-only headless primitives (`asChild`, zero default CSS); interactive editing controls belong in your application using `@zealakit/pdf`.

## Installation

```bash
# Core PDF engine (required)
pnpm add @zealakit/pdf

# Optional: pick a view-only UI adapter for your framework
pnpm add @zealakit/pdf-react @zealakit/ui-engine
pnpm add @zealakit/pdf-vue @zealakit/ui-engine
pnpm add @zealakit/pdf-svelte @zealakit/ui-engine
pnpm add @zealakit/pdf-vanilla @zealakit/ui-engine
```

## Documentation

- **Full Overview:**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/overview/overview.de-DE.md)
- **Core (`@zealakit/pdf`):**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf/overview.de-DE.md)
- **React (`@zealakit/pdf-react`):**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-react/overview.de-DE.md)
- **Vue (`@zealakit/pdf-vue`):**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vue/overview.de-DE.md)
- **Svelte (`@zealakit/pdf-svelte`):**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-svelte/overview.de-DE.md)
- **Vanilla (`@zealakit/pdf-vanilla`):**
  - [English](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.en-US.md)
  - [Tiếng Việt](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.vi-VN.md)
  - [中文](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.zh-CN.md)
  - [Русский](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ru-RU.md)
  - [Español](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.es-ES.md)
  - [日本語](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.ja-JP.md)
  - [ລາວ](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.lo-LA.md)
  - [Français](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.fr-FR.md)
  - [Deutsch](https://github.com/zealakit/pdf/blob/main/docs/packages/pdf-vanilla/overview.de-DE.md)

## License

MIT © nqhed - Huy Ed. Nguyen
