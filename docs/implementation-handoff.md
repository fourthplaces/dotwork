# Dotwork Build & Verification Reference

This document summarizes the verified architecture state and the canonical commands to build and verify every layer of the Dotwork repository.

## Shipped Architecture Summary

| Layer | Location | Key Capabilities |
|---|---|---|
| **Rust Core & CLI** | `libs/rust/` | `dotwork-schema`, `dotwork-eval` (O(1) `StateRun`, analytic velocity-preserving springs, binary `FrameArena`), `dotwork-shader` (`naga` WGSL → MSL / GLSL ES 3.00 / SPIR-V / WGSL), `dotwork-export` (`.dotwork` JSON/ZIP/progressive bundles + TS/Swift/Kotlin codegen), `dotwork-studio`, `dotwork-server`, `dotwork-cli`. |
| **Apple Native FFI & Swift Package** | `libs/rust/dotwork-{player,compiler}-ffi` + `libs/swift/` | Two-product Swift Package: `DotworkPlayer` (iOS + macOS Metal renderer, persisted `MTLBinaryArchive`, async `DotworkView`, zero compiler/Naga deps) and macOS-only `DotworkCompiler` (instant zero-compile `inspect`, `check`, `compile`, `export`). Includes verified `Examples/DotworkIOSDemo` iOS Simulator app. |
| **Web Consumer Player** | `libs/player/` (`@dotwork/player`) | WebGPU primary renderer (`engines/webgpu.ts`) with direct WebGL2 fallback (`engines/gl.ts` `renderArena`), zero-JSON binary `FrameArena` over lean `pkg-player` WASM, lazy `legacy-canvas.ts` adapter, in-phase `ScrollSpring`, CSS variable `roles` reactivity, `<dotwork-canvas>`, React `<DotworkCanvas />`, and lean shader-only embed `dist/dotwork-player-shader.js`. |
| **Web Studio** | `designers/dotwork-web/` + `libs/render-host/` | React + Vite Web Studio over `dotwork-wasm` (`pkg-studio` / `pkg-reader`) and `dotwork-server`, plus Brushwork (`@dotwork/particle-host` / `@dotwork/particle-shapes`). |
| **Golden State Vectors** | `libs/bridge/` | Cross-language state-machine parity test suite (`states.vectors.json` / `states.test.js`) passing identically in Node and Rust (`dotwork-eval`). |

## Canonical Verification Commands

Run from the repository root (`/Users/craig/Developer/fourthplaces/dotwork`):

```sh
# 1. Rust workspace tests & strict Clippy
RUSTC_WRAPPER="" cargo test --manifest-path libs/rust/Cargo.toml --workspace
RUSTC_WRAPPER="" cargo clippy --manifest-path libs/rust/Cargo.toml --workspace --all-targets -- -D warnings

# 2. Rebuild WASM packages (pkg-studio, pkg-reader, pkg-player)
RUSTC_WRAPPER="" ./scripts/build-rust-wasm.sh

# 3. Rebuild Apple XCFrameworks (DotworkPlayerFFI + DotworkCompilerFFI) & run Swift tests
RUSTC_WRAPPER="" DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer ./scripts/build-swift-xcframeworks.sh
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift test --package-path libs/swift

# 4. Web architecture walls (Walls 1-16), typecheck, player build, and tests
pnpm check:dotwork
pnpm --filter @dotwork/player build
pnpm --filter @dotwork/player test
node libs/bridge/states.test.js
```

## Notes

- Keep `RUSTC_WRAPPER=""` in sandboxed shells where global `sccache` sockets are blocked.
- Use `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` for iOS Simulator builds and XCFramework assembly.
- Built XCFrameworks under `libs/swift/Artifacts/` are gitignored local build outputs; regenerate with `./scripts/build-swift-xcframeworks.sh` after modifying Rust FFI crates.
