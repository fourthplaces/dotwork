# Dotwork GPUI Studio (Dual-Target: macOS Native Desktop + Embeddable Web WASM)

End-to-end dual-target GPUI Studio spike built on **Paperclip (`.pc` -> GPUI)** and the
**`@fourthplaces/machine`** Rust architecture (domain slices + pure reducers + side-effecting
engines + dumb `RenderOnce` UI + 60fps `StageTelemetry`), running completely in parallel with
`designers/dotwork-web` and `designers/dotwork-desktop`.

## Workspace Map

| Crate / Path | Role | Targets |
|---|---|---|
| `libs/rust/paperclip-gpui` | Pure Dotwork-agnostic `.pc` -> GPUI 0.3 `RenderOnce` compiler + `pc-gpui` CLI | Host CLI |
| `crates/dotwork-studio-machine` | Pure `@fourthplaces/machine` Rust core (`DotworkState`, `DotworkEvent`, `reduce()`, `Engine`, `selectors`, `StageTelemetry`) | Native + `wasm32` |
| `crates/dotwork-gpui-studio` | Embeddable GPUI Studio core: `.pc`-compiled tokens & components (`src/pc/`), infinite canvas, DialKit inspector, timeline drawer, multi-engine live `StageRuntime` (`dotwork-runtime` Player + SwiftUI bounds + HTML host) | macOS Metal + `wasm32` WebGPU/WebGL2 |
| `crates/dotwork-gpui-desktop` | Native macOS Desktop shell wrapping `DotworkStudioView` + **Gallery window** + native macOS menu bar | `aarch64-apple-darwin` |
| `crates/dotwork-gpui-web` + `web/` | **Embeddable** WebAssembly `<canvas>` shell (`embed_mode = true`, zero Gallery chrome) | `wasm32-unknown-unknown` |

## Commands

```bash
cd designers/dotwork-gpui

make pc                 # Recompile studio-ui.dotproj/*.pc -> crates/dotwork-gpui-studio/src/pc/*.rs
make test               # Run machine & web-shell unit tests
make desktop            # Build native macOS Metal desktop app (with Gallery)
make run-desktop        # Launch native macOS desktop app
make run-desktop-embed  # Launch native macOS directly in embeddable Studio mode (no Gallery)
make web                # Build WebAssembly embeddable Studio into web/pkg/
make serve-web          # Build + serve embeddable Web Studio at http://127.0.0.1:4180
```
