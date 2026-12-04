# Portable `DotworkStudio` Host & Swift 6 Pressure-Test Plan

> **Goal:** Design a clean, document-centric portable Rust **`DotworkStudio` Host** centered on cross-platform single-file **`.layerthing` projects** (`Project → Pages → Canvases` — plain JSON OR self-contained ZIP archive with embedded `bundle:<id>` skins, assets, and `preview.png`) — embedded **in-process via FFI** inside native macOS Swift (`designers/layerthing-macos/`) and runnable as **`dotwork-server`** (HTTP/WebSocket) for the Web Designer (local or hosted online) — and **pressure-test it concretely in a real Swift 6 + Metal target** before committing to the full wiring.

---

## 0. Document-Centric Single-File Project Model (`*.layerthing` vs `*.dotwork`)

**One project file = one Studio window**, using the existing `.layerthing` extension across macOS, Windows, Linux, iOS, and Web — mirroring `.dotwork`'s "one extension, two containers" pattern:

```text
MyProject.layerthing     ← ONE extension across macOS, Windows, Linux, iOS, Web
├── Plain JSON form      ← lightweight `layerthing.board` v1 JSON referencing external look folders
└── ZIP archive form     ← single self-contained file (double-click on any OS, drag into Web):
    ├── preview.png      ← stored uncompressed (STORE) for instant QuickLook / Web thumbnails
    ├── board.json       ← `layerthing.board` v1 JSON (pages[] → canvases[], DEFLATE)
    ├── skins/<id>/...   ← embedded looks/skins referenced as "bundle:<id>" in `canvas.look`
    └── assets/...       ← embedded textures/media (STORE for binary media, DEFLATE for text)
```

- **Clear product/engine naming split (never conflated):**
  - **LayerThing = the designer app → `*.layerthing` (Authoring Project — Issue #2):** Multi-page Studio project (`Pages → Canvases`). Plain JSON for lightweight repo boards OR deterministic single-file ZIP (`dotwork_export::BoardArchive`) carrying embedded skins, assets, and `preview.png`. `BoardArchive::pack_folder` / `unpack_to_folder` convert losslessly between single-file `.layerthing` and an unpacked Git folder (`board.json`, `preview.png`, `skins/`, `assets/`).
  - **Dotwork = the engine → `*.dotwork` (Compiled Deliverable — Issue #1):** Closed-algebra compiled single artwork (`skin + config + baked`) produced by the Dotwork engine and consumed by `@dotwork/player` / `DotworkPlayer` or remixed via `dotwork compile`.
- **Optional Recents / Cloud Library:** On desktop, Finder/Explorer + native `Open Recent` is primary; on Web/Cloud, a lightweight library view lists `.layerthing` projects backed by `FileSystemStore` or S3+Postgres.

---

## 1. Two-Plane Architecture (Control Plane vs. Local GPU Render Plane)

```mermaid
flowchart TB
    subgraph Mac["Native macOS App (Swift 6 + AppKit / SwiftUI)"]
        MacUI["Native Chrome<br/>• Project Gallery / Welcome &amp; NSDocument<br/>• AppKit Dials Pane, Sidebar, Graph, Drawer<br/>• @MainActor @Observable ViewModels"]
        MacGPU["120fps Local GPU Render Plane<br/>• MetalCanvasHost + MetalResampler<br/>• Direct MTLBuffer.contents() fill (0 copies)<br/>• WebCanvasHost (WKWebView) + Core ML"]
        Bridge["BridgeKit (Thin Swift Wrapper)<br/>• ~12 C-ABI calls + 1 event callback<br/>• Zero business logic"]
        MacUI --> Bridge
        MacGPU -->|"Zero-copy float4*"| Bridge
    end

    subgraph Web["Web Designer (React + @dotwork/ui)"]
        WebUI["React Chrome<br/>• HomeLibrary Gallery &amp; Designer UI"]
        WebGPU["60fps Local GPU Render Plane<br/>• Client-side WasmRenderPlayer + WebGL2<br/>• Brushwork WebGL2 Engine"]
        WebUI -->|"HTTP / WebSocket"| Server
    end

    subgraph Core["Portable Rust `DotworkStudio` Core (libs/rust/)"]
        Server["dotwork-server (Thin HTTP/WS Adapter)<br/>Local folders today → Postgres + S3 online"]
        Studio["dotwork-studio::WorkspaceHost<br/>• Project Gallery &amp; Workspace discovery<br/>• Open arbitrary .layerthing / .dotwork files<br/>• Board &amp; Canvas sessions, Undo, Activity, Held-dial deferral<br/>• 4-Stage Compiler (dotwork compile)<br/>• Unified Command Catalog + MCP Server"]
        Store["ProjectStore Trait (5 methods)<br/>• FileSystemStore (default)<br/>• RemoteStore / S3+Postgres (future cloud)"]
        Server --> Studio
        Studio --> Store
    end

    Bridge -->|"In-process C-ABI FFI (0ms)"| Studio
```

### Why This Split Is Clean & Optimal
- **Zero daemon friction on macOS:** Linking `DotworkStudio` **in-process** into the Swift app means zero port conflicts, zero zombie helper processes, instant cold start, and direct memory access for Metal.
- **Zero lift to Web / Online:** Wrapping the **exact same `WorkspaceHost`** in `dotwork serve` (HTTP/WebSocket) serves the React Web Designer locally (eventually replacing Python `server/serve.py`) and deploys straight to a hosted cloud backend by swapping `FileSystemStore` → `RemoteStore` (Postgres + S3/R2).
- **120fps / 60fps never touches HTTP or JSON:** Pixel rendering always stays local to the client GPU (`MTLDevice` on macOS, WebGL2/WASM in browser).

### 1.1 One Unified `dotwork` CLI Composing Every Submodule (Paperclip Pattern)
Every capability lives as a clean Rust library crate under `libs/rust/`, and a **single native `dotwork` binary** (`libs/rust/dotwork-cli`, with a `layerthing` alias for backward compatibility) composes all of them as subcommands — feeding Vite plugins, CI pipelines, Roots Art, Claude MCP, and the Web Designer alike:

| Subcommand | Composed Crate(s) | What It Does |
|---|---|---|
| `dotwork serve [dir]` | `dotwork-server` + `dotwork-studio` | Runs the portable Studio Server (HTTP/WS gallery, file watching, `dotwork compile` API, MCP bridge) — powers local Web Designer & Dotwork Online |
| `dotwork compile <in>` | `dotwork-export` + `dotwork-shader` | Runs the 4-stage pipeline (`Medium → Prepare → Bake → Live`) on a skin OR remixes an existing `.dotwork` with overrides, emitting `.dotwork` + `.d.ts` + `RenderReceipt` |
| `dotwork export <in>` | `dotwork-export` | Exports standalone Web folder, raw Metal folder, or `.dotwork` bundle |
| `dotwork render <in>` | `dotwork-eval` + `dotwork-shader` + `wgpu` | Headless GPU render to lossless PNG (any `SizePreset` / 300ppi) or `--fps 60` frame sequence |
| `dotwork pack <dir> -o <file.layerthing>` | `dotwork-export` | Packs an unpacked Git project folder into a cross-platform single-file ZIP `.layerthing` archive |
| `dotwork unpack <file.layerthing> -o <dir>` | `dotwork-export` | Unpacks a ZIP `.layerthing` archive into a Git-friendly folder (`board.json`, `skins/`, `assets/`) |
| `dotwork check <path>` | `dotwork-schema` | Validates `*.layerthing`, `look.json`, `graph.json`, `*.dotwork`, and unknown keys |
| `dotwork workspace ...` | `dotwork-studio::workspace` | Lists, inspects, or scaffolds projects in the workspace gallery from CLI/scripts |
| `dotwork call <cmd>` | `dotwork-studio::commands` | Sends any CommandCatalog call to running macOS LayerThing (Unix socket) OR `dotwork serve` (HTTP/WS) |
| `dotwork mcp` | `dotwork-studio::commands` | Stdio MCP server for Claude / Astra routing transparently to macOS LayerThing OR `dotwork serve` |

---

## 2. Minimal C-ABI Surface (`dotwork_ffi.h` — ~12 Functions Total)

To keep the Swift ↔ Rust bridge tiny, debuggable, and impossible to drift:

```c
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct DotworkStudioHandle DotworkStudioHandle;
typedef void (*DotworkEventCallback)(void* ctx, const char* event_json);

// Memory
void dotwork_string_free(char* ptr);

// Lifecycle & Push Events (Rust → Swift MainActor)
DotworkStudioHandle* dotwork_studio_create(const char* workspace_dir_or_null);
void dotwork_studio_destroy(DotworkStudioHandle* studio);
uint64_t dotwork_studio_subscribe(DotworkStudioHandle* studio, void* ctx, DotworkEventCallback cb);
void dotwork_studio_unsubscribe(DotworkStudioHandle* studio, uint64_t sub_id);

// Control Plane (Workspace Gallery, Open/Save, All 27+11 Commands, Compile/Export)
char* dotwork_studio_dispatch_json(DotworkStudioHandle* studio,
                                   const char* origin,       // "designer" | "claude"
                                   const char* command_name, // "workspace.list" | "board.open" | "dials.set" | ...
                                   const char* params_json);
char* dotwork_studio_snapshot_json(const DotworkStudioHandle* studio, const char* board_id);

// 120fps Hot Path (Zero JSON, Zero Heap Allocation per Frame — Single-Pass & Multi-Pass DAGs)
// Evaluates clocks, velocity-preserving springs, and state layers, writing packed FrameUniforms
// and Params bytes for every live pass directly into a caller-owned arena (e.g. MTLBuffer.contents()).
bool dotwork_canvas_eval_frame(DotworkStudioHandle* studio,
                               const char* board_id,
                               const char* canvas_id,
                               const DotworkFrameInput* input,
                               DotworkPassUniformSlice* out_passes,
                               size_t max_passes,
                               uint8_t* out_uniform_arena,
                               size_t arena_capacity,
                               size_t* out_pass_count);

// Convenience single-pass helper for legacy LayerThing float4-per-dial Metal looks:
size_t dotwork_canvas_pack_dials_f32x4(const DotworkStudioHandle* studio,
                                       const char* board_id,
                                       const char* canvas_id,
                                       float* out_floats,
                                       size_t max_floats);
```

### Workspace Commands Added to the Unified Catalog
| Command | Params | Result |
|---|---|---|
| `workspace.roots` | `{ add?: path, remove?: path }` | Configured project folders (`projects/`, `examples/`, user folders) |
| `workspace.list` | `{ kind?: "board" \| "look" \| "dotwork" \| "brushwork", query?: string }` | Gallery cards: `id`, `title`, `kind`, `path`, `updatedAt`, `thumbnailPath`, `tags` |
| `workspace.open` | `{ path }` | Loads any `.layerthing`, `look.json`, or `.dotwork` (even outside workspace roots, e.g., Finder double-click) |
| `workspace.create` | `{ kind, template?, title, folder }` | Scaffolds a new board/look/Brushwork project on disk |
| `workspace.compile` | `{ input, overrides?, out }` | Runs the 4-stage `dotwork compile` pipeline asynchronously, emitting progress events via callback |

---

## 3. Pressure-Testing the 5 Real Swift ↔ Rust Risks

Before building the full integration, we must explicitly pressure-test and solve the 5 failure modes that commonly ruin Rust-inside-Swift Mac apps:

### Risk 1: Swift 6 Strict Concurrency (`MainActor` + `Sendable`) vs. Rust Threading
- **Reality:** LayerThing uses Swift 6 with `SWIFT_DEFAULT_ACTOR_ISOLATION = MainActor` and `SWIFT_APPROACHABLE_CONCURRENCY = YES`.
- **Design:**
  - Rust's `DotworkStudioHandle` is internally `Send + Sync` (fine-grained `RwLock`/`Mutex` per board; heavy work like directory scans, `naga` WGSL compiles, and `dotwork compile` run on Rust worker threads, NEVER holding the lock across I/O or blocking the UI thread).
  - Swift wraps `OpaquePointer` inside a `@MainActor final class StudioClient` (with `nonisolated` async helpers for heavy `workspace.list` / `workspace.compile` calls off the main actor).

### Risk 2: Native macOS `NSDocument` + Finder Double-Click vs. Workspace Gallery
- **Reality:** Mac users expect BOTH a Gallery window (browsing `projects/` and `examples/`) AND standard macOS `File ▸ Open…` / Finder double-click on *any* `.layerthing` or `.dotwork` file anywhere on disk.
- **Design:** `workspace.list` scans configured roots for the Gallery, while `BoardDocument` calls `workspace.open(path: url.path)` for any arbitrary file URL and keeps `NSDocument`'s native autosave, Versions, and window tabbing intact.

### Risk 3: Push Reactivity (`Rust → Swift @Observable`) Without Polling
- **Reality:** When Claude calls `dials.set` over MCP, or `LookWatcher` reloads a shader, or an async compile finishes, AppKit/SwiftUI views must update immediately.
- **Design:** Rust fires `DotworkEventCallback(ctx, json)` on mutation with a tiny typed diff (`{ type: "dialsChanged", boardId, canvasId, changed: [...] }`, `{ type: "activityAdded", ... }`, `{ type: "workspaceUpdated" }`). `BridgeKit` hops to `Task { @MainActor in ... }` and mutates the `@Observable` Swift proxy — existing `track(...)` observers update automatically.

### Risk 4: Developer Build Loop Speed (`cargo` + Xcode)
- **Reality:** Rebuilding a release `XCFramework` on every Rust line edit kills iteration speed.
- **Design:**
  - **Dev loop:** Link directly against `libs/rust/target/debug/libdotwork_ffi.a` + `dotwork_ffi.h` via a fast pre-build step (**< 1.5s** incremental Rust rebuilds).
  - **Release / CI:** `scripts/build-rust-ffi.sh --release` packages `DotworkFFI.xcframework`.

### Risk 5: Panic Safety & Zero-Leak Memory Ownership
- **Reality:** Any Rust panic unwinding across `extern "C"` aborts the Mac app with UB; forgotten `char*` strings leak RAM.
- **Design:**
  - Every `extern "C"` function wraps its body in `std::panic::catch_unwind`, converting panics into `{ "ok": false, "error": "internal panic: ..." }`.
  - Swift uses a single 4-line `takeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String` helper with `defer { dotwork_string_free(ptr) }`, eliminating manual frees everywhere else.

---

## 4. Concrete Proof-of-Concept Pressure-Test Spike (Runnable on This Mac)

To empirically prove this works cleanly in Swift 6 + Metal (without disturbing Astra's active `codex/unified-engine` branch), we can build a tiny standalone spike in a temporary scratch directory (or isolated branch once Astra lands Phase 0) with **5 hard pass/fail assertions**:

1. **Build & Link Spike:** Compile a minimal Rust `staticlib` (`libdotwork_ffi.a`) + `dotwork_ffi.h` + `module.modulemap` and link it into a Swift 6 package/test target (`swift test` with `MainActor` default isolation) — verify clean build & <2s incremental rebuild.
2. **Gallery Discovery Test:** Call `workspace.list` from Swift pointing at `examples/` → decode strongly-typed Swift `[ProjectCard]` structs (`pop`, `specks`, `tide`, `screen`, `poster`, `examples.layerthing`) in < 5ms.
3. **Collaborative Command Test:** Open a board, hold a dial as `"designer"`, dispatch `dials.set` as `"claude"` → verify `deferred` response + `"<Action> by Claude"` undo label round-trips into Swift cleanly.
4. **120fps Zero-Copy Metal Buffer Test:** Allocate a real `MTLDevice` + `MTLBuffer` in Swift, call `dotwork_canvas_tick` + `dotwork_canvas_pack_dials_f32x4` directly into `buffer.contents()` for **1,000 frames** → verify bit-exact `SIMD4<Float>` values in `MTLBuffer` and average frame cost **< 0.05 ms/frame** (400× faster than an 8.3ms 120fps budget!).
5. **Async Push Callback + `@Observable` Test:** Trigger a mutation from a background Rust thread → verify `DotworkEventCallback` hops safely onto Swift `MainActor`, updates an `@Observable` Swift view model, and fires `withObservationTracking` without data races or leaks.

---

## 5. Verified Pressure-Test Results (Apple Silicon + Swift 6.2.4 + Rust 1.90.0)

**All 5 assertions compiled and passed (`5 tests in 1 suite passed after 0.039s`)** with real Metal GPU buffers and `SWIFT_DEFAULT_ACTOR_ISOLATION = MainActor`:

| Metric / Assertion | Result |
|---|---|
| Rust `libdotwork_ffi.a` compile | **0.24 s** (`RUSTC_WRAPPER="" cargo build`) |
| Swift 6.2 incremental build + link | **1.63 s** (cold full build: **5.02 s**) |
| `workspace.list` (6 entries in `examples/`) | **0.236 ms** warm / **1.581 ms** cold — **PASS** |
| Collaborative held-dial deferral + `"Set Lines by Claude"` | **PASS** |
| Rust panic caught cleanly at `extern "C"` (`catch_unwind`) | **PASS** (Swift process unaffected) |
| **1,000 zero-copy `MTLBuffer.contents()` frames** | **0.30 µs/frame** (0.0003 ms — **27,700× faster** than 120fps 8.33ms budget) — **PASS** |
| Async Rust worker thread → Swift 6 `MainActor` `@Observable` | **PASS** |

### Real Gotcha Caught Empirically (Save Hours for Astra!)
Under Swift 6.2's **`defaultIsolation(MainActor.self)`** (matching LayerThing's `project.yml`), an inline C callback closure passed to `dotwork_studio_subscribe(...)` inherits `@MainActor` isolation — causing Swift's runtime to synthesize an implicit MainActor executor check inside the C trampoline and **crash with `SIGTRAP` (signal 5)** the instant a Rust background thread invokes it!

**Proven Fix (verified in Test 5):** Always declare the C callback trampoline as an explicit **`nonisolated static let`** (and use a `Sendable` weak box to hop onto `Task { @MainActor in ... }`):
```swift
private nonisolated static let eventTrampoline: DotworkEventCallback = { rawCtx, rawJSON in
    guard let rawCtx, let rawJSON else { return }
    let text = String(cString: rawJSON)
    let box = Unmanaged<CallbackBox>.fromOpaque(rawCtx).takeUnretainedValue()
    Task { @MainActor in
        box.client?.handlePushEvent(text)
    }
}
```
Also note: when building Rust inside sandboxed environments where global `sccache` is configured, unset `RUSTC_WRAPPER=""` if `sccache` fails on socket permissions.

