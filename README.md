# Dotwork & Paperclip (`.pc`)

**A multi-target visual UI compiler & GPU engine platform: compile pure `.pc` components to zero-React Direct-DOM (`@dotwork/pc-dom`), React, SwiftUI, and Jetpack Compose — and run write-once WGSL / `portable-gpu` shaders natively on Apple Metal + `JavaScriptCore` (zero `WKWebView`), WebGPU, and WebGL2.**

> Modern UI codebases drown in framework churn: CSS-in-JS bloat, React VDOM overhead, hand-maintained Shadow DOM hacks, and duplicated web vs. native views.
>
> **Paperclip (`.pc`)** turns appearance into a pure, target-agnostic contract — tokens, layout, variants, slots, and typed `signal` ports — that compiles straight to **direct DOM (`<template>` + `.firstChild`/`.nextSibling`, zero `querySelector`, zero React)**, **React**, **SwiftUI**, or **Jetpack Compose** from the exact same source file.

---

## Why Dotwork & Paperclip (The Selling Point)

- **Zero-React Direct-DOM (`pc-dom` + `@dotwork/pc-dom`):** Compiles `.pc` straight into monomorphic ES6 handle classes with shared `<template>` cloning, O(1) pointer walks, DOM comment-anchor slots with automatic default fallback restoration, LIS keyed diffing, pooled 10k-row virtual scrolling, IME-safe `bindInput` (`commit`/`cancel`), and top-layer `Escape`/focus management — **no VDOM, no bundler required, ~3.4× smaller than React**.
- **True multi-target parity with a 1-flag switch:** Pair `.pc` with [Tinkertank](../tinkertank) (`.machine`) and [Air Rail](../airail) (`.rail`) via `dotwork rail-mounts`:
  - `--target dom` → zero-React compiled Direct-DOM (`mountApp(el, ctxOrMap)`)
  - `--target react` → typed React `<Comp>Screen` + `useSyncExternalStore` `<Comp>Mount({ ctx, Components })` (exact same `ctxOrMap` contract for a 1-flag migration)
  - `--target swiftui` → typed SwiftUI views with `@Bindable` per-context store protocols
- **Encapsulated `signal` contracts & black-box host widgets:** Components expose typed `signal` ports (never leaking internal DOM nodes), and bodyless `.pc` components (`MarkdownStream`, `CodeDiff`, `SpatialCanvas`, WebGL/Metal canvases) mount cleanly as `MountedTarget` host widgets across Direct-DOM, React, and SwiftUI.
- **Write-once GPU engines & `< 1 MB` player:** Author custom WGSL / `portable-gpu` shaders and Brushwork canvases that run natively in **Apple Metal + `JavaScriptCore` (zero `WebKit`)**, **WebGPU**, and **WebGL2**, backed by a `< 1 MB` raw WASM consumer player (`@dotwork/player`).
- **Built for visual editing AND 1-shot AI authoring:** Strict compiler verification (`dotwork verify --fix --json`), compiler-synced syntax cards (`.dotwork/AGENT.md`), LSP (`pc-lsp`), and a visual Studio desktop/web shell.

---

## Examples

### 1. Pure `.pc` Component with Typed `signal`s, Variants, Slots & a Black-Box Host Widget

```pc
// kit/markdown.pc — Bodyless black-box host widget (zero new syntax!)
public component MarkdownStream {
  prop markdown: string = ""
  signal linkClicked(href: string)
}
```

```pc
// app/chat.pc — Imports kit components, declares pure visual & signal contracts
import "../kit/markdown.pc" as md

public token inkPrimary #f8fafc
public token bgSurface  #0f172a
public token accent     #3b82f6
public token space3     12px
public token radiusMd   8px

public component MessageRow {
  prop body: string = ""
  variant selected
  signal copied
  signal linkClicked(href: string)

  render div rowRoot {
    style {
      display: flex
      alignItems: center
      justifyContent: space-between
      gap: space3
      padding: space3
      background: bgSurface
      color: inkPrimary
      borderRadius: radiusMd
    }
    style variant selected {
      outline: 2px solid accent
    }

    md.MarkdownStream (markdown: body) {
      on linkClicked -> linkClicked
    }

    button copyBtn (type: "button") {
      on press -> copied
      text "Copy"
    }
  }
}
```

### 2. Export Manifests & Compile Multi-Target Bindings

```bash
# Compile standalone .pc -> zero-React Direct-DOM (.pc.dom.ts + .pc.css, no .rail required)
dotwork pc-dom pc/app/chat.pc --out ./generated

# Or export canonical ui.manifest.v1 & compile Direct-DOM, React, and SwiftUI from ONE topology.v1.json
dotwork ui-manifest pc/app/chat.pc > manifests/ui.manifest.v1.json
dotwork rail-mounts policy/topology.v1.json \
  --pc pc/app/chat.pc \
  --target all \
  --out ./generated
```

```ts
// Direct-DOM (0 React, 0 bundler) — register black-box host widget + mount multi-context screen
import { registerTargetAdapter } from "@dotwork/pc-dom";
import { mountChatColumn } from "./generated/chat_app.metal.mjs";

registerTargetAdapter("host:MarkdownStream", (el, spec) => {
  renderMarkdown(el, String(spec.params.markdown ?? ""), (href) => {
    spec.emit?.("linkClicked", { href });
  });
  return {
    update(next) { renderMarkdown(el, String(next.markdown ?? "")); },
    destroy() { el.textContent = ""; },
  };
});

const app = mountChatColumn(document.getElementById("app")!, { chat: chatCtx, composer: composerCtx });
```

```tsx
// Or 1-flag `--target react` using the exact same `ctx` contract inside an existing React app:
import { ChatColumnMount } from "./generated/chat_app.mounts";
<ChatColumnMount ctx={{ chat: chatCtx, composer: composerCtx }} Components={{ ...PcComponents, MarkdownStream }} />
```

---

## What Dotwork / Paperclip Is — and Is Not

| Dotwork / Paperclip **IS** | Dotwork / Paperclip **IS NOT** |
| :--- | :--- |
| A pure, declarative **Front Panel** (tokens, layout, variants, slots, typed `signal` contracts, and cross-target GPU/host surfaces) | An application state manager or business-logic runtime (states, timers, async effects, and views live in [Tinkertank](../tinkertank)) |
| A **multi-target UI & GPU compiler** emitting zero-React Direct-DOM, React, SwiftUI, Jetpack Compose, and native Metal/WebGPU/WebGL2 | An architectural dependency checker or security policy engine (layers, capabilities, taint, and wiring live in [Air Rail](../airail)) |
| A **visual Studio & `< 1 MB` player** that preserves clean round-trip editing and strict static linting | An OS sandbox or credential boundary (runtime fencing & approvals live in [Airlock](../airlock)) |

---

## Workspace Layout

| Path | Description |
| --- | --- |
| `libs/rust/` | 20-crate Rust workspace: pure zero-I/O `dotwork-runtime`, `dotwork-brushwork`, `dotwork-designer-core`, CPU-only `dotwork-compiler` (Naga WGSL → MSL/GLSL/SPIR-V/WGSL + `portable-gpu` validator + in-process `oxc` TS bundler), pure `paperclip`, `paperclip-html` (`pc-react` + compiled Direct-DOM `dom.rs`), `paperclip-native` (SwiftUI/Compose), pure `paperclip-lsp`, `dotwork-paperclip`, `dotwork-env`, `dotwork-mcp-schema`, leaf `dotwork-headless-render`, `dotwork-cli` (`dotwork` + `pc-lsp`), single-port HTTP/WS/MCP `dotwork-server`, and isolated WASM / C-ABI FFI crates. |
| `libs/pc-dom/` | Zero-React, zero-dependency Direct-DOM runtime (`@dotwork/pc-dom`): `<template>` caching, comment-anchor slots, LIS keyed reconciler, 10k-row pooled virtual lists, IME-safe `bindInput`, top-layer dismiss stack, and `MountedTarget` host widget registry. |
| `libs/swift/` | Swift 6 Package with pure-Metal + JSC `DotworkPlayer` (zero `WebKit`), optional `DotworkBrushworkWeb`, macOS `DotworkCompiler`, lightweight `dotwork-metal-preview` CLI helper, and `Examples/DotworkIOSDemo/`. |
| `libs/player/` | Standalone consumer Web Player (`@dotwork/player`): `<dotwork-canvas>` Web Component, React `<DotworkCanvas />`, shared `@dotwork/render-host/gpu`, and `< 1 MB` `pkg-player` WASM. |
| `libs/render-host/` | Shared WebGPU/WebGL2 + `portable-gpu` runtime (`@dotwork/render-host/gpu`), lean `pkg-player` WASM (`< 1 MB` raw / `< 400 KB` gzip), and `dotwork/skin` Studio host. |
| `libs/code-runtime/` | Custom engine authoring kit: `defineWebEngine()`, `defineShaderEngine()`, `defineGpuEngine()`, Proxy fault-isolation (`guardEnginePlugin()`), `schemaKit`, and zero-DOM `behavior.js` runner. |
| `libs/html-host/` | Zero-React Shadow DOM HTML/CSS live renderer (`@dotwork/html-host`). |
| `libs/particle-shapes/` & `libs/particle-host/` | Standalone painterly Brushwork engine and stage host adapter. |
| `libs/stage-protocol/` | Zero-dependency engine/stage/inspector wire contract (`@dotwork/stage-protocol`). |
| `libs/ui/` | Paperclip-authored Studio UI primitives & views with single-source `--dw-*` tokens (`tokens.pc.css`). |
| `libs/studio/` | Portable `<DotworkStudio />` SDK, live `/ws` session client, and 60fps `telemetryBus`. |
| `libs/spices/` | Single-source WGSL shader libraries (`wgsl/`, compiled via Naga) + deterministic Mulberry32 `js/rng.js`. |
| `designers/dotwork-web/app` | Thin web Studio shell mounting `<DotworkStudio />` against `dotwork-server`. |
| `designers/dotwork-desktop` | Thin Tauri desktop shell + unified `/studio/` embed entry. |
| `scripts/check-walls.mjs` | Mechanical architecture boundary enforcer (Walls 1–24 + 34 self-tests). |
| `docs/` | Auto-generated [`ENGINE_SPEC.md`](docs/ENGINE_SPEC.md), architecture & player API specs, and [`AGENTS.md`](AGENTS.md). |

---

## Quick Start

> **Prerequisite — Tinkertank `.machine` Compiler:** Studio and Desktop state contexts (`libs/studio/machines/`, `designers/dotwork-desktop/machines/`) are compiled by the sibling [`tinkertank`](https://github.com/fourthplaces/tinkertank) repo pinned in [`.tinkertank-rev`](.tinkertank-rev). Clone `fourthplaces/tinkertank` next to this repo (`../tinkertank`) or set `TINKERTANK_DIR` / `MACHINE_BIN_DIR`; `pnpm machine:ensure` builds and syncs the generated `.gen.ts` / `runtime.ts` files automatically.

```bash
pnpm install

# Scaffold a new project or custom rendering engine
dotwork init
dotwork new engine my-sim

# Run the single-port Dotwork Studio server (HTTP + /ws + MCP)
pnpm server

# Start the Studio UI
pnpm dev

# Preview a compiled .dotwork bundle natively on Apple Metal or diff Metal vs reference GPU
dotwork preview path/to/art.dotwork --metal
dotwork preview path/to/art.dotwork --diff --frames 60
```

## Verification Gates

```bash
# Fast inner-loop verification (< 2 min)
RUSTC_WRAPPER='' pnpm check:fast

# Full repo gate (walls, ENGINE_SPEC, .pc, Rust workspace, TypeScript, JS tests, Web/Desktop/Player builds, Tauri, Swift 6 + Metal)
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all

# Direct-DOM runtime unit tests
node --test libs/pc-dom/test/metal.test.ts

# Rebuild < 1 MB consumer WASM (pkg-player)
RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh

# Rebuild 3-slice release Apple XCFrameworks (macOS + iOS + iOS Simulator)
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer bash scripts/build-swift-xcframeworks.sh --release
```
