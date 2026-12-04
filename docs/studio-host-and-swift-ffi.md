# Portable `DotworkStudio` Host & Apple Swift FFI Architecture

> **Goal:** Document how Dotwork separates its **lean cross-platform Player FFI** (`dotwork-player-ffi` → `DotworkPlayer` for iOS & macOS), its **macOS-only stateless Compiler FFI** (`dotwork-compiler-ffi` → `DotworkCompiler`), and its **portable Studio HTTP/WebSocket host** (`dotwork-server` + `dotwork-studio` for `designers/dotwork-web` and external hosts).

---

## 1. Document & Artifact Model

Dotwork cleanly separates authoring workspaces from compiled consumer deliverables:

- **`.dotwork` (Compiled Deliverable):** Closed-algebra single artwork (`skin + config + baked`), stored transparently as plain JSON (shader-only bundles) or deterministic ZIP (when binary media, posters, or SPIR-V are present). Consumed directly by `@dotwork/player` (Web) and `DotworkPlayer` (iOS/macOS) or remixed via `dotwork compile`.
- **`.dotwork-board` (Authoring Board):** Multi-page authoring board (`Pages → Canvases`) referencing external skin folders or embedded `bundle:<id>` skins, stored as plain JSON or a self-contained ZIP archive (`dotwork_export::BoardArchive`).

---

## 2. Two-Product Apple Swift Package (`libs/swift/`)

Consumer apps (especially iOS apps) must **never** pay for Naga shader compilers, filesystem studio sessions, or authoring code. Dotwork splits its native Apple C-ABI into two distinct static XCFrameworks and two Swift Package products:

```mermaid
flowchart TB
    subgraph AppleApp["iOS / macOS Consumer App"]
        View["DotworkPlayer<br/>• DotworkView (SwiftUI / UIKit / AppKit)<br/>• DotworkMetalRenderer + MTLBinaryArchive<br/>• DotworkBundle + DotworkPlayerHandle"]
    end

    subgraph MacHost["macOS Authoring Host (Optional)"]
        Comp["DotworkCompiler (macOS only)<br/>• DotworkCompiler.inspect(path:) (<1 ms, zero compile)<br/>• DotworkCompiler.compile(path:targets:output:)<br/>• DotworkCompiler.check(path:) / export(...)"]
    end

    subgraph Rust["libs/rust/"]
        PFFI["dotwork-player-ffi<br/>• dotwork-schema + dotwork-eval ONLY<br/>• Zero Naga / zero compiler deps<br/>• Zero-alloc eval_frame_into hot path"]
        CFFI["dotwork-compiler-ffi<br/>• dotwork-schema + dotwork-shader + dotwork-export<br/>• Stateless inspect / check / compile / export"]
    end

    View -->|"DotworkPlayerFFI.xcframework<br/>(iOS arm64 + iOS Sim + macOS arm64)"| PFFI
    Comp -->|"DotworkCompilerFFI.xcframework<br/>(macOS arm64 only)"| CFFI
```

### 2.1 `DotworkPlayer` (`libs/rust/dotwork-player-ffi` → `DotworkPlayerFFI.xcframework`)
- **Minimal dependency closure:** Links ONLY `dotwork-schema`, `dotwork-eval`, and `zip` (zero `naga`, zero `wgpu`, zero `dotwork-studio`).
- **Panic-guarded C-ABI (`dotwork_player_ffi.h`):**
  - `dotwork_player_open_bytes` / `dotwork_player_open_file` / `dotwork_player_destroy`
  - `dotwork_player_interface_json` / `dotwork_player_pass_descriptors_json` / `dotwork_player_shader_source_json` / `dotwork_player_asset_bytes`
  - `dotwork_player_set_param` / `dotwork_player_set_role` / `dotwork_player_set_scene` / `dotwork_player_set_driver` / `dotwork_player_fire_cue` / `dotwork_player_reset`
  - **Hot path (`dotwork_player_eval_frame_into`):** Evaluates clocks, velocity-preserving springs, and all live passes in one zero-JSON, zero-heap-allocation call directly into a caller-owned uniform arena (`MTLBuffer.contents()`), returning per-pass byte slices and animation state.
- **Metal runtime (`DotworkMetalRenderer`):**
  - Uses `.storageModeShared` uniformly across macOS and iOS.
  - Compiles MSL off the main thread and persists compiled pipelines to a hash-keyed `MTLBinaryArchive` (`Library/Caches/Dotwork/Pipelines/`).
  - Supports single-pass and multi-pass DAGs, `stopAtPass` intermediate pass inspection, ping-pong feedback passes, image/mask `MTLTexture` slot uploads (`setSlotImage`), and `framebufferOnly = true` on drawables.

### 2.2 `DotworkCompiler` (`libs/rust/dotwork-compiler-ffi` → `DotworkCompilerFFI.xcframework`, macOS-only)
- **Stateless C-ABI (`dotwork_compiler_ffi.h`):**
  - `dotwork_compiler_inspect_json(path)`: Parses a `skin.json` folder or `.dotwork` bundle and returns its full `DotworkInterface` (`name`, `about`, `params`, `roles`, `defaultRoles`, `slots`, `scenes`, `drivers`, `cues`, `passes`) in `<1 ms` with **zero Naga shader compilation** and **zero temp files**.
  - `dotwork_compiler_check_json(path)`: Validates a skin folder or bundle and returns structured diagnostics.
  - `dotwork_compiler_compile_json(input_path, targets_csv, out_path, spices_dir_or_null)`: Compiles a skin folder (or remixes an existing `.dotwork`) into a `.dotwork` bundle targeting `web`, `ios`, and/or `android`.
  - `dotwork_compiler_export_json(input_path, target, out_dir, spices_dir_or_null)`: Exports standalone Web, raw Metal, or `.dotwork` bundles.

---

## 3. Portable Web Studio Host (`dotwork-server` + `dotwork-studio`)

For `designers/dotwork-web` and external CLI/MCP automation, `dotwork-server` wraps `dotwork-studio::WorkspaceHost` over HTTP + WebSocket/SSE:

- **Control plane (`dotwork-studio`):** Multi-page `BoardSession` / `CanvasSession`, undo/redo, Activity log, held-dial deferral, unified `CommandCatalog`, and `ProjectStore` (`FileSystemStore` locally, extensible to remote cloud storage).
- **Unified `dotwork` CLI (`libs/rust/dotwork-cli`):**
  - `dotwork serve [dir]` — HTTP/WS Studio server
  - `dotwork compile <in>` — 4-stage compile & `.dotwork` remix + TS/Swift/Kotlin type codegen
  - `dotwork export <in>` — Standalone Web, raw Metal, or `.dotwork` export
  - `dotwork render <in>` — Headless GPU render to PNG
  - `dotwork pack` / `dotwork unpack` — Deterministic board ZIP packing
  - `dotwork check <path>` — Schema & unknown-key validation
  - `dotwork workspace` / `dotwork call` / `dotwork mcp` — Gallery inspection, remote command dispatch, and stdio MCP server

---

## 4. Swift 6 Concurrency & FFI Invariants

1. **Panic containment:** Every `extern "C"` entrypoint wraps its body in `std::panic::catch_unwind`, converting panics into structured error responses instead of unwinding across FFI.
2. **Memory ownership:** Rust-allocated C strings are always freed via `dotwork_player_string_free` / `dotwork_compiler_string_free` inside Swift `defer` helpers.
3. **Swift 6 `MainActor` isolation:** Any C callback trampolines must be declared `private nonisolated static let` and hop explicitly to `Task { @MainActor in ... }` so worker threads never trap on an implicit MainActor executor check.
4. **Header namespacing:** `scripts/build-swift-xcframeworks.sh` stages headers under module-named subdirectories (`CDotworkPlayerFFI/`, `CDotworkCompilerFFI/`) so targets linking both XCFrameworks never collide on `include/module.modulemap`.
5. **Toolchain note:** Export `RUSTC_WRAPPER=""` when building Rust in sandboxed environments where `sccache` sockets are unavailable, and `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` when building iOS slices or running `xcodebuild`.
