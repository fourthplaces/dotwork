# AGENTS.md — Dotwork Repository Guide

Concise orientation for AI coding agents and human contributors working in this repo.

## Essential Commands (Always Use These Exact Wrappers on macOS)

| Purpose | Command |
|---|---|
| Fast inner-loop verification | `RUSTC_WRAPPER='' pnpm check:fast` |
| Full repo gate (walls, `.pc`, Rust, TS, Tauri, Swift) | `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` |
| Architecture walls & wall self-tests | `node scripts/check-walls.mjs && pnpm test:walls` |
| Build / verify `.machine` contexts (Tinkertank) | `pnpm machine:build` / `pnpm machine:check` |
| Regenerate `.pc.tsx` / `.pc.css` from `.pc` | `RUSTC_WRAPPER='' pnpm pc:build` |
| Regenerate `docs/ENGINE_SPEC.md` | `node scripts/generate-engine-spec.mjs` |
| Build WASM player (`pkg-player`) | `RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh` |
| Build release Apple XCFrameworks | `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer bash scripts/build-swift-xcframeworks.sh --release` |
| Scaffold a custom rendering engine | `dotwork new engine <name>` |
| Native Metal preview / cross-backend diff | `dotwork preview <file.dotwork> --metal` / `--diff` |

> **macOS Environment Notes:**
> - Always prefix Cargo commands with `RUSTC_WRAPPER=''` so stale global sccache wrappers do not interfere.
> - Always prefix `swift test` / `swift build` with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.
> - Studio/Desktop `.machine` contexts compile via the sibling `../tinkertank` repo pinned in `.tinkertank-rev` (override with `TINKERTANK_DIR` / `MACHINE_BIN_DIR`).

---

## Architecture Map (24 Rust Crates + Zero-Leak Walls)

### Rust Workspace (`libs/rust/` — 23 Workspace Crates + Tauri Desktop)
- **`dotwork-workspace-core`** — Pure, zero-I/O workspace domain types, revision/incarnation validation, reader visibility, and typed paths (Wall 15f).
- **`dotwork-workspace-store`** — OS-boundary 2PC host-disk transactions (`disk_tx`), cross-process locks, single CAS publisher (`publish_cas_locked_with_healer`), and strict `head.json` reader (Wall 15g).
- **`dotwork-runtime`** — Pure, zero-I/O, zero-GPU core IR, `.dotwork` bundle/skin schemas, expression evaluator, and safe `Player`. (`legacy-codecs` feature-gated off for `pkg-player` & `dotwork-player-ffi`.)
- **`dotwork-brushwork`** — Pure, zero-I/O, zero-GPU peer Brushwork particle engine, `.dwpt` v1 binary painting codec, and single-source 4-pass WGSL shaders (`brushwork_strokes`, `bloom_h/v`, `present`).
- **`dotwork-compiler`** — CPU-only WGSL → MSL/GLSL/SPIR-V/WGSL (`naga`), `portable-gpu` profile validator & `instanceLayout` generator, `.dotwork` ZIP/JSON exporter, stateless compile/check/inspect service, and in-process `oxc` TypeScript/TSX bundler (`code_bundler`). Zero `wgpu`, zero `paperclip`.
- **`dotwork-designer-core`** — Pure, zero-I/O portable designer interaction core (selection, scopes, gestures, cancellation).
- **`paperclip`** — Pure, target-agnostic Paperclip DSL parser, semantic graph, typechecker, AST mutator, `engine` protocol, and `live` session. Zero `dotwork-*`, zero HTML/CSS types.
- **`paperclip-mount`** — Pure, zero-I/O, Dotwork-agnostic `.pcm` mount compiler & `binding.evidence.v1` contract emitter.
- **`paperclip-html`** — `target html` CSS/DOM/React codegen, `pc-react`, and `pc-dom` (`--changed`/`--json`) CLIs (`--dw-*` prefixed tokens, single `:root`). Dotwork-agnostic.
- **`paperclip-native`** — `target swiftui` (Swift 6 + `#Preview`) & `target compose` (Jetpack Compose + `@Preview`).
- **`paperclip-lsp`** — Pure Paperclip LSP library (injects `TargetSchemaRegistry` + auto-discovers `engines/*/schema.json`). Zero `dotwork-*` deps.
- **`dotwork-paperclip`** — Dotwork target adapter registering `dotwork/skin` & `dotwork/brushwork`, schema-driven `MountCodegen`, and pure `scaffold`/`slice`/`kit` planners (zero subprocess/socket I/O).
- **`dotwork-env`** — Host project environment readiness, ecosystem drivers (`node`/`rust`/`swift`), trust store, and `ManagedWebStage` lifecycle shared by `dotwork-cli` and `dotwork-server`.
- **`dotwork-mcp-schema`** — Pure, zero-I/O canonical MCP tool definitions, profiles, and capability allowlists.
- **`dotwork-headless-render`** — Leaf `wgpu` headless PNG renderer (CLI only).
- **`dotwork-cli`** — `dotwork` CLI (`build`, `compile`, `check`, `export`, `render`, `preview`, `new`, `init`, `dev`, `mcp`) and `pc-lsp` binary.
- **`dotwork-server`** — Single-port local Studio HTTP/WS/MCP server & live workspace reactors.
- **`dotwork-wasm` / `dotwork-brushwork-wasm` / `dotwork-designer-wasm`** — Strictly isolated WASM bindings (`pkg-player` < 1 MB raw, `pkg-brushwork`, `pkg-designer`).
- **`dotwork-player-ffi` / `dotwork-compiler-ffi` / `dotwork-designer-ffi`** — Thin C-ABI bindings (`dotwork-player-ffi` feature-gates `brushwork` cleanly inside one staticlib).

### TypeScript Workspace (`libs/` & `designers/`)
- **`@dotwork/stage-protocol`** — Target-agnostic engine/stage/inspector contracts (`StageHost`, `PointerSample`, `rectSpace`).
- **`@dotwork/code-runtime`** — `defineWebEngine()`, `defineShaderEngine()`, `defineGpuEngine()`, Proxy `guardEnginePlugin()`, `schemaKit` (`compileSchemaToControls`, `generateEngineDts`), and zero-DOM `behavior.js` runner.
- **`@dotwork/html-host`** — Zero-React Shadow DOM HTML/CSS live renderer.
- **`@dotwork/pc-dom`** — Zero-React direct-DOM Paperclip projection runtime.
- **`@dotwork/live-bar`, `@dotwork/vite`, & `@dotwork/bundler-core`** — Zero-React Shadow-DOM Live Design Bar, Vite 7 `.pc`/HMR plugin, and shared daemon/overlay controller.
- **`@fourthplaces/a2ui`** — Host-agnostic, React-free A2UI protocol & store.
- **`@dotwork/render-host` & `@dotwork/particle-host` / `@dotwork/particle-shapes`** — Shared WebGPU/WebGL2 + `portable-gpu` host (`@dotwork/render-host/gpu`), `< 1 MB` `pkg-player` WASM, and Brushwork particle host.
- **`@dotwork/player`** — Standalone web `<dotwork-canvas>` player.
- **`@dotwork/ui` & `@dotwork/studio`** — Paperclip-authored Studio UI (single-source `--dw-*` tokens) & state/orchestration + 60fps `telemetryBus`.
- **`designers/dotwork-desktop` & `designers/dotwork-web`** — Thin Tauri desktop (with single canonical `/studio/` embed entry) and web shells (zero CSS outside `libs/ui`).

### Native SDKs (`libs/swift/` & `libs/android/`)
- **Apple (`libs/swift/`):** Pure Metal + `JavaScriptCore` native iOS/macOS player (`DotworkPlayer` — zero `WebKit`, `DotworkPortableGpuRenderer`, `DotworkGpuScriptHost`), optional `DotworkBrushworkWeb`, macOS `DotworkCompiler`, and `dotwork-metal-preview`.
- **Android (`libs/android/`):** Rust JNI (`dotwork-player-ffi` `arm64-v8a`) + Kotlin Jetpack Compose + GLES 3.0 player AAR (verified in CI `android-sdk` job).

### Fractal Architecture & Executable Contracts
- See [`.fractal/PROJECT.md`](./.fractal/PROJECT.md), [`.fractal/FLOOR.md`](./.fractal/FLOOR.md), [`.fractal/USE-CASES.md`](./.fractal/USE-CASES.md), [`.fractal/gradesheets/architecture.md`](./.fractal/gradesheets/architecture.md), and [`contracts/README.md`](./contracts/README.md) for settled rulings, demand ledger, and executable verification contracts.

---

## Custom Engines (`engines/<name>/`)

Read [`docs/ENGINE_SPEC.md`](docs/ENGINE_SPEC.md) (or invoke MCP tool `dotwork_engine_spec`) before authoring or modifying custom engines. Never modify Rust or Studio core to add a new custom engine.

## Architectural Rules (Enforced by `scripts/check-walls.mjs`)

1. Never break `.pc` language syntax/grammar.
2. Never add `std::fs`, `wgpu`, or `naga` to `dotwork-runtime`.
3. Never add `dotwork-*` dependencies to `paperclip`, `paperclip-html`, or `paperclip-lsp`.
4. Never import across designers (`designers/*`) or import a designer from `libs/*`.
5. Never deep-import into another workspace package's `src/` or `wasm/` internals.
6. **Tinkertank (`.machine`) state boundary:** All Studio & Designer application/shell state, transitions, timers, effects, and cross-slice coordination live in `.machine` contexts (zero `useState`/`useReducer` in `designers/*` shells or `libs/studio/src/containers/`). Only live non-serializable ports/60fps telemetry (`StageHost`, `StageTelemetryBus`, DOM/Tauri handles) and leaf widget interaction inside pure `libs/ui` primitives stay outside `.machine`.
7. Every PR/wave must exit 0 on `pnpm check:all`.

<!-- dotwork:agent:start -->
## Paperclip (`.pc`) UI Authoring
- Read [`.dotwork/AGENT.md`](./.dotwork/AGENT.md) for the compiler-synced Paperclip v2 syntax card and this repo's live tokens, styles, components, and targets.
- Scaffold strict-lint multi-target UI primitives with `dotwork add <primitive>` (`--list` to inspect) or MCP `dotwork_kit`.
- Verify & auto-fix every `.pc` edit with `dotwork verify --fix --json <file.pc>` (or MCP `dotwork_verify` with `autoFix: true`).
- Refresh `.dotwork/AGENT.md` after design-system changes with `dotwork agent sync`.
<!-- dotwork:agent:end -->
