# Dotwork Unified Engine & Architecture Overview

> **Goal:** Document the pure-Dotwork architecture spanning the shared Rust engine (`libs/rust/`), the `@dotwork/player` Web runtime (`libs/player/`), the two-product Apple Swift package (`libs/swift/`), the Web Studio (`designers/dotwork-web/`), and the mechanical architectural walls (`scripts/check-walls.mjs`).
>
> **Companion Specs:**
> - [export-and-player-api.md](export-and-player-api.md) — Closed-algebra `.dotwork` bundle format (`skin + config + baked`), 4-stage dependency-hashed compile pipeline, and consumer player APIs.
> - [skin-dsl-and-springs.md](skin-dsl-and-springs.md) — Canonical 6-primitive `dotwork.skin/v1` IR, compiler-generated `FrameUniforms` (`y_sign`) + std140 `Params`, executable multi-pass/feedback DAG, and analytic O(1) velocity-preserving springs.
> - [studio-host-and-swift-ffi.md](studio-host-and-swift-ffi.md) — Lean `DotworkPlayer` / `DotworkCompiler` Swift FFI split and portable `DotworkStudio` HTTP/WS host.
> - [dotwork-transitions-and-natural-motion.md](dotwork-transitions-and-natural-motion.md) — Natural motion philosophy and `Node → States → Enter / Change / Exit` cascade.
> - [multiplayer-studio-blueprint.md](multiplayer-studio-blueprint.md) — Zero-agent Multiplayer Studio & Headless Designer architecture (Workspace Channels, Participants, Follow Mode, Select → Edit Knobs, Unified Threads, MCP Participant Adapter, and L1–L6 Collision Litmus Tests).

---

## 1. Core Principles

1. **Pure engine, host-agnostic boundary:** Dotwork owns the skin IR, evaluator, WGSL cross-compiler, `.dotwork` bundle format, consumer players (Web + Apple), CLI, and Web Studio. External native host applications consume Dotwork cleanly through the versioned Swift Package (`DotworkPlayer` + `DotworkCompiler`) or CLI — never via host-specific logic inside Dotwork.
2. **One canonical IR, zero platform shader forks:** Write WGSL once (`dotwork-shader` via `naga`) → compile to WGSL (WebGPU), highp GLSL ES 3.00 (WebGL2 & Android GLES3), Metal MSL 2.4 (iOS & macOS), and SPIR-V (Vulkan).
3. **Zero-JSON binary hot paths:** Both `@dotwork/player` (via `pkg-player` WASM `FrameArena`) and `DotworkPlayer` (via `dotwork_player_eval_frame_into`) evaluate clocks, analytic springs, and uniform bytes directly into flat binary buffers with zero per-frame JSON serialization.
4. **Lean consumer runtimes:** Compiler (`naga`) and studio authoring crates never link into consumer players (`dotwork-player-ffi` on Apple, `pkg-player` / `dist/dotwork-player-shader.js` on Web).

---

## 2. Repository Map

```text
dotwork/
├── libs/
│   ├── rust/                           # Cargo workspace (Dotwork Rust Engine)
│   │   ├── dotwork-schema/             # Skin IR, board/module/bundle codecs, validation
│   │   ├── dotwork-eval/               # Dials, analytic springs, O(1) StateRun, RenderPlan, FrameArena packing
│   │   ├── dotwork-shader/             # WGSL spice assembly & Naga -> MSL / GLSL ES 300 / SPIR-V / WGSL
│   │   ├── dotwork-export/             # .dotwork JSON/ZIP/progressive bundles, TS/Swift/Kotlin codegen, BoardArchive
│   │   ├── dotwork-studio/             # Stateful WorkspaceHost, BoardSession, Undo, Activity, CommandCatalog
│   │   ├── dotwork-server/             # HTTP + WebSocket/SSE adapter over WorkspaceHost
│   │   ├── dotwork-brushwork/          # Native wgpu/WGSL Brushwork painterly prototype
│   │   ├── dotwork-player-ffi/         # Lean panic-guarded C ABI for iOS/macOS players (zero Naga/studio)
│   │   ├── dotwork-compiler-ffi/       # Stateless macOS C ABI for inspect / check / compile / export
│   │   ├── dotwork-wasm/               # wasm-bindgen builds (pkg-studio, pkg-reader, pkg-player)
│   │   └── dotwork-cli/                # Single `dotwork` binary (serve, compile, export, render, check, pack, mcp)
│   │
│   ├── swift/                          # Two-product Swift Package (DotworkPlayer + macOS DotworkCompiler)
│   │   ├── Package.swift
│   │   ├── Sources/DotworkPlayer/      # DotworkView, DotworkMetalRenderer, MTLBinaryArchive, DotworkBundle
│   │   ├── Sources/DotworkCompiler/    # DotworkCompiler.inspect / check / compile / export
│   │   ├── Tests/                      # Swift Testing suites for Player & Compiler
│   │   └── Examples/DotworkIOSDemo/    # Verified iOS Simulator Metal sample app
│   │
│   ├── player/                         # @dotwork/player (WebGPU primary + WebGL2 fallback + React + <dotwork-canvas>)
│   │   ├── src/engines/webgpu.ts       # WebGPU primary shader engine (direct FrameArena upload)
│   │   ├── src/engines/gl.ts           # WebGL2 fallback engine (renderArena + gl.bufferSubData)
│   │   ├── src/engines/shader.ts       # Unified WGSL shader engine + binary FrameArena bridge
│   │   ├── src/engines/legacy-canvas.ts# Lazy-loaded Brushwork & sandboxed web-frame adapter
│   │   ├── dist/dotwork-player-shader.js # Lean shader-only standalone embed (~30 KB gz)
│   │   └── examples/scroll-demo/       # Interactive editorial WebGPU/WebGL2 scroll demo
│   │
│   ├── spices/                         # Shared shader spice library (wgsl/, metal/, glsl/, js/)
│   ├── bridge/                         # Shared state-machine golden vectors (states.vectors.json, states.test.js)
│   ├── stage-protocol/                 # @dotwork/stage-protocol (zero-dep TS wire contract)
│   ├── machine/                        # @dotwork/machine (sole TS package allowed to import immer)
│   ├── particle-shapes/                # @dotwork/particle-shapes (standalone WebGL2 Brushwork engine)
│   ├── particle-host/                  # @dotwork/particle-host (StageHost adapter over particle-shapes)
│   └── render-host/                    # @dotwork/render-host (Web Studio host + compiled WASM packages)
│
├── designers/
│   └── dotwork-web/                    # Dotwork Web Studio (React + Vite)
│       ├── app/                        # @dotwork/studio (domains, engines, stateless containers)
│       └── ui/                         # @dotwork/ui (pure React UI primitives & CSS)
│
├── examples/                           # Shared example skins & boards
├── server/                             # Local dev helper scripts
├── scripts/                            # check-walls.mjs (Walls 1–16), build-rust-wasm.sh, build-swift-xcframeworks.sh
└── docs/                               # Architecture & format specifications
```

---

## 3. Architectural Diagram

```mermaid
flowchart TB
    subgraph Web["Web Consumers & Studio"]
        WebStudio["designers/dotwork-web/<br/>React + @dotwork/ui"]
        WebPlayer["libs/player/ (@dotwork/player)<br/>WebGPU Primary + WebGL2 Fallback<br/>Binary FrameArena · React · &lt;dotwork-canvas&gt;"]
    end

    subgraph Apple["Apple Consumers & External Native Hosts"]
        SwiftPlayer["libs/swift/ DotworkPlayer<br/>iOS + macOS Metal + MTLBinaryArchive"]
        SwiftCompiler["libs/swift/ DotworkCompiler<br/>macOS-only inspect / check / compile / export"]
    end

    subgraph Rust["libs/rust/ — Unified Rust Core"]
        Core["dotwork-schema · dotwork-eval · dotwork-shader · dotwork-export"]
        Studio["dotwork-studio · dotwork-server · dotwork-cli"]
        WASM["dotwork-wasm (pkg-studio / pkg-reader / pkg-player)"]
        PFFI["dotwork-player-ffi (zero compiler deps)"]
        CFFI["dotwork-compiler-ffi (stateless)"]
    end

    WebStudio --> WASM
    WebStudio -->|"HTTP/WS"| Studio
    WebPlayer -->|"pkg-player WASM"| WASM
    SwiftPlayer -->|"DotworkPlayerFFI.xcframework"| PFFI
    SwiftCompiler -->|"DotworkCompilerFFI.xcframework"| CFFI

    WASM --> Core
    PFFI --> Core
    CFFI --> Core
    Studio --> Core
```

---

## 4. Mechanical Boundary Walls (`scripts/check-walls.mjs`)

Every commit is checked mechanically by `node scripts/check-walls.mjs` (Walls 1–16):

- **Walls 1–3:** `libs/particle-shapes` is standalone; `immer` lives only in `libs/machine`; `libs/stage-protocol` is zero-dep; `libs/particle-host` and `libs/render-host` are UI-free; `render-host` does not import `particle-host`.
- **Walls 4–5:** `designers/dotwork-web/ui` is pure & dumb (no `fetch`, storage, clock, `Math.random`, or `@dotwork/machine`); all Web Studio CSS lives in `ui`; `app` imports UI only through `@dotwork/ui`.
- **Walls 6–12:** No cross-domain sideways imports; pure domain/app core; single reducer writer per state key; stateless containers; one `createMachine`; every declared event has both a dispatcher and a reader; scoped engine dispatches.
- **Wall 13:** No file under `libs/` may import from `designers/`.
- **Wall 14:** No designer under `designers/<A>/` may import from `designers/<B>/`.
- **Wall 15:** Pure core runtime crates remain free of studio/filesystem/network coupling.
- **Wall 16:** Zero external host product leakage across `libs/`, `designers/dotwork-web/`, and `docs/`.
