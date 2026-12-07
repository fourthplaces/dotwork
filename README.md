# Dotwork

Visual particle & GPU shader engine, multi-target `.dotwork` compiler, native Swift Package (`DotworkPlayer` + `DotworkCompiler`), lean Web Player (`@dotwork/player`), and visual Designer (`designers/dotwork-web/`).

## Workspace layout

| Path | Description |
| --- | --- |
| `libs/rust/` | Shared Rust workspace: `dotwork-core`, `dotwork-schema`, `dotwork-eval`, `dotwork-shader`, `dotwork-export`, `dotwork-studio`, `dotwork-server`, `dotwork-wasm`, `dotwork-player-ffi`, `dotwork-compiler-ffi`, `dotwork-cli`, `dotwork-brushwork`. |
| `libs/swift/` | Two-product Swift Package (`DotworkPlayer` for macOS/iOS + `DotworkCompiler` for macOS) and `Examples/DotworkIOSDemo/`. |
| `libs/player/` | Lean consumer Web Player (`@dotwork/player`), `<dotwork-canvas>` Web Component, React `<DotworkCanvas />`, and scroll-bound Currents demo. |
| `libs/render-host/` | WGSL / WebGL2 Render Module runtime, WASM bindings, and starter modules. |
| `libs/particle-shapes/` | Standalone WebGL2 Brushwork particle & painterly engine (`@dotwork/particle-shapes`). |
| `libs/particle-host/` | Stage host adapter over `particle-shapes` (`@dotwork/particle-host`). |
| `libs/stage-protocol/` | Zero-dependency engine/stage wire contract (`@dotwork/stage-protocol`). |
| `libs/machine/` | Deterministic state-machine runtime (`@dotwork/machine`). |
| `libs/spices/` | Shared shader libraries (`wgsl/`, `glsl/`, `metal/`). |
| `designers/dotwork-web/app` | Dotwork Web Designer (`@dotwork/studio`). |
| `designers/dotwork-web/ui` | Pure React UI kit and styling (`@dotwork/ui`). |
| `designers/dotwork-native/` | Spike: a native macOS designer (GPUI with AppKit controls, wgpu, `dotwork-player-ffi`). Its own Cargo workspace; see its README. |
| `server/` | Local Python backend for projects, studio state, notes, and layered image decomposition. |
| `scripts/check-walls.mjs` | Architectural boundary checker (walls 1–16). |
| `docs/` | Architecture, skin DSL & springs, export & player API specs. |

## Running locally

```bash
pnpm install
```

Start the local project & API server in one terminal:

```bash
pnpm server
```

Start the Studio UI in another terminal:

```bash
pnpm dev
```

Open http://localhost:5185/.

## Local design projects (gitignored)

Personal design files, books, sketches, references, and studio workspace state are stored locally in `projects/` (ignored by Git) — never committed to the repository.

Set `DOTWORK_PROJECTS_DIR=/path/to/your/projects` to point the local server at any folder on your machine.

## Verification

```bash
RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml --workspace
pnpm check:dotwork
swift test --package-path libs/swift
```
