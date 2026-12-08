# Dotwork Build & Verification Reference

Canonical reference for the verified 11/10 Dotwork architecture and commands to build, test, and verify every layer.

## Shipped Architecture Summary

| Layer | Location | Key Capabilities |
|---|---|---|
| **Rust Core & Compiler** | `libs/rust/` (13 crates) | Pure zero-I/O `dotwork-runtime`, CPU-only `dotwork-compiler` (`naga` WGSL → MSL 2.4 / GLSL ES 3.00 VS+FS / SPIR-V / canonical WGSL, `portable-gpu` validator + `instanceLayout` generator, in-process `oxc` TS bundler, `.dotwork` ZIP/JSON exporter), leaf `dotwork-headless-render`, `dotwork-cli` (`dotwork` + `pc-lsp`), single-port HTTP + `/ws` + MCP `dotwork-server`. |
| **Pure Paperclip Compiler** | `libs/rust/paperclip*` | Target-agnostic `paperclip` core (`TargetSchema`, `OrderedModifiers`, `generic.rs` full eval, `LiveSession`), `paperclip-html` (readable `--dw-*` prefixed tokens, single `:root`, deterministic hashing), `paperclip-native` (SwiftUI `#Preview` + Compose `@Preview`), pure Dotwork-free `paperclip-lsp` with `engines/*/schema.json` auto-discovery. |
| **Apple Native SDK** | `libs/swift/` + `libs/rust/dotwork-{player,compiler}-ffi` | Pure-Metal + `JavaScriptCore` `DotworkPlayer` (zero `WebKit`, thread-safe `DotworkMetalRenderer` with async atomic `MTLBinaryArchive` + `mathMode = .safe`, `DotworkPortableGpuRenderer` for instanced `portable-gpu` engines, serial-queue `DotworkGpuScriptHost` with zero-alloc TypedArray copy + trust policy + deadline quarantine), optional `DotworkBrushworkWeb`, macOS `DotworkCompiler`, and `dotwork-metal-preview` CLI helper. |
| **Shared GPU Runtime & Web Player** | `libs/render-host/` + `libs/player/` | Shared `@dotwork/render-host/gpu` (`GraphRenderer`, `WebGpuRenderer`, `PortableGpuWebGL2Runner` with linear `rgba16float` feedback & zero-copy `embedMode: 'texture'`), single `< 1 MB` raw / `< 400 KB` gzip `pkg-player` WASM, and standalone `<dotwork-canvas>` / `<DotworkCanvas />` player. |
| **Custom Engine DX** | `libs/code-runtime/` + `docs/ENGINE_SPEC.md` | `defineWebEngine()` (`web-dom`) & `defineGpuEngine()` (`portable-gpu`), Proxy fault-isolation (`guardEnginePlugin`), `schemaKit`, auto-generated `docs/ENGINE_SPEC.md`, `dotwork new engine <name>`, and `JSC_useJIT=false` no-JIT CI gate (`<= 2 ms/frame`). |
| **Studio & Thin Designers** | `libs/ui/`, `libs/studio/`, `designers/` | Single-source `--dw-*` tokens (`tokens.pc.css`), 60fps `telemetryBus`, thin Web shell (`designers/dotwork-web/app`), thin Desktop shell + single canonical `/studio/` embed entry (`designers/dotwork-desktop`), zero CSS outside `libs/ui/`. |

## Canonical Verification Commands

Run from the repository root:

```bash
# 1. Fast inner-loop verification
RUSTC_WRAPPER='' pnpm check:fast

# 2. Full repo verification gate (walls 1–21, ENGINE_SPEC drift, .pc check, full Rust workspace,
#    TypeScript, JS/JSC tests, Web/Desktop/Player builds, Tauri check, Swift 6 + Metal tests)
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all

# 3. Rebuild lean consumer WASM (enforces < 1 MB raw / < 400 KB gzip budget)
RUSTC_WRAPPER='' bash scripts/build-rust-wasm.sh

# 4. Rebuild 3-slice release Apple XCFrameworks (macOS + iOS + iOS Simulator)
RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer bash scripts/build-swift-xcframeworks.sh --release

# 5. Native Apple Metal preview & cross-backend parity diff
dotwork preview libs/swift/Tests/DotworkPlayerTests/Resources/currents.dotwork --metal --headless --out /tmp/metal.png
dotwork preview libs/swift/Tests/DotworkPlayerTests/Resources/currents.dotwork --diff --width 128 --height 128 --frames 1 --json
```

## Notes

- Always prefix Cargo commands with `RUSTC_WRAPPER=''` on macOS so global `sccache` wrappers do not interfere.
- Always prefix `swift` commands with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.
- Built XCFrameworks under `libs/swift/Artifacts/` are gitignored local build outputs; regenerate with `scripts/build-swift-xcframeworks.sh --release` after modifying Rust FFI crates.
