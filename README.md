# Dotwork

Multi-target visual design & GPU engine platform: pure target-agnostic Paperclip DSL (`.pc`), write-once WGSL & `portable-gpu` custom engines running natively on **Apple Metal + `JavaScriptCore` (zero `WKWebView`)**, **WebGPU**, and **WebGL2**, lean `< 1 MB` WASM consumer player (`@dotwork/player`), native Apple Swift SDK (`DotworkPlayer`, `DotworkBrushworkWeb`, `DotworkCompiler`), and thin Web & Tauri Desktop Studio shells.

## Workspace Layout

| Path | Description |
| --- | --- |
| `libs/rust/` | 20-crate Rust workspace: pure zero-I/O `dotwork-runtime`, `dotwork-brushwork`, `dotwork-designer-core`, CPU-only `dotwork-compiler` (Naga WGSL → MSL/GLSL/SPIR-V/WGSL + `portable-gpu` validator + in-process `oxc` TS bundler), pure `paperclip`, `paperclip-html`, `paperclip-native` (SwiftUI/Compose), pure `paperclip-lsp`, `dotwork-paperclip`, `dotwork-env`, `dotwork-mcp-schema`, leaf `dotwork-headless-render`, `dotwork-cli` (`dotwork` + `pc-lsp`), single-port HTTP/WS/MCP `dotwork-server`, and isolated WASM / C-ABI FFI crates. |
| `libs/swift/` | Swift 6 Package with pure-Metal + JSC `DotworkPlayer` (zero `WebKit`), optional `DotworkBrushworkWeb`, macOS `DotworkCompiler`, lightweight `dotwork-metal-preview` CLI helper, and `Examples/DotworkIOSDemo/`. |
| `libs/player/` | Standalone consumer Web Player (`@dotwork/player`): `<dotwork-canvas>` Web Component, React `<DotworkCanvas />`, shared `@dotwork/render-host/gpu`, and `< 1 MB` `pkg-player` WASM. |
| `libs/render-host/` | Shared WebGPU/WebGL2 + `portable-gpu` runtime (`@dotwork/render-host/gpu`), lean `pkg-player` WASM (`< 1 MB` raw / `< 400 KB` gzip), and `dotwork/skin` Studio host. |
| `libs/code-runtime/` | Custom engine authoring kit: `defineWebEngine()`, `defineShaderEngine()`, `defineGpuEngine()`, Proxy fault-isolation (`guardEnginePlugin()`), `schemaKit` (`compileSchemaToControls`, `generateEngineDts`), and zero-DOM `behavior.js` runner. |
| `libs/html-host/` | Zero-React Shadow DOM HTML/CSS live renderer (`@dotwork/html-host`). |
| `libs/particle-shapes/` & `libs/particle-host/` | Standalone painterly Brushwork engine and stage host adapter. |
| `libs/stage-protocol/` | Zero-dependency engine/stage/inspector wire contract (`@dotwork/stage-protocol`). |
| `libs/ui/` | Paperclip-authored Studio UI primitives & views with single-source `--dw-*` tokens (`tokens.pc.css`). |
| `libs/studio/` | Portable `<DotworkStudio />` SDK, live `/ws` session client, and 60fps `telemetryBus`. |
| `libs/spices/` | Single-source WGSL shader libraries (`wgsl/`, compiled via Naga) + deterministic Mulberry32 `js/rng.js`. |
| `designers/dotwork-web/app` | Thin web Studio shell mounting `<DotworkStudio />` against `dotwork-server`. |
| `designers/dotwork-desktop` | Thin Tauri desktop shell + unified `/studio/` embed entry. |
| `scripts/check-walls.mjs` | Mechanical architecture boundary enforcer (Walls 1–24 + self-test suite). |
| `docs/` | Auto-generated [`ENGINE_SPEC.md`](docs/ENGINE_SPEC.md), architecture & player API specs, and [`AGENTS.md`](AGENTS.md). |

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

# Rebuild < 1 MB consumer WASM (pkg-player)
RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh

# Rebuild 3-slice release Apple XCFrameworks (macOS + iOS + iOS Simulator)
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer bash scripts/build-swift-xcframeworks.sh --release
```
