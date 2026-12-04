# Dotwork Unified Engine & Designers — Architecture & Implementation Blueprint (Astra Handoff)

> **Audience:** Astra (implementing engineer) and the Dotwork / LayerThing design team.  
> **Goal:** Fold Tim's native macOS **LayerThing** (`git@github.com:fourthplaces/layerthing.git`) into the **Dotwork** monorepo, build **one shared Rust Editor Core (`libs/rust/`)** owned natively inside `dotwork`, hollow out LayerThing's duplicated Swift engine guts so both **LayerThing macOS** and **Dotwork Web Designer** run on the exact same Rust core, and support **Brushwork** (Dotwork's painterly/living-canvas engine) as a first-class capability across both designers.  
> **Companion Specs:**
> - [export-and-player-api.md](export-and-player-api.md) — Closed-algebra `.dotwork` bundle format (`skin` + `config` + `baked`), 4-stage dependency-hashed compile pipeline (`Medium → Prepare → Bake → Live`), `dotwork compile` remixing, `.d.ts` codegen, and the typed `@dotwork/player` React / Web Component / Swift consumer API.
> - [studio-host-and-swift-ffi.md](studio-host-and-swift-ffi.md) — Portable Rust `DotworkStudio` host (`dotwork serve` + in-process macOS FFI) and verified Swift 6.2 + Metal pressure-test results.
> - [skin-dsl-and-springs.md](skin-dsl-and-springs.md) — Canonical 6-primitive `dotwork.skin/v1` IR, compiler-generated `FrameUniforms` (`y_sign`) + `Params` + Naga binding map, executable multi-pass/feedback DAG, and analytic O(1) velocity-preserving springs.

---

## 1. Architectural Philosophy & Non-Negotiables

### 1.1 The Core Pattern: One Brain, Thin Native Shells
Both designer apps follow the **exact same architectural strategy**:

1. **Shared Editor Core (`libs/rust/`):** One Cargo workspace owns 100% of the domain logic — file formats, validation, dial math, state machines, natural spring transitions, shader assembly & WGSL transpilation, multi-page board/canvas authoring state, collaborative editing (`designer` vs `claude` origin, held-dial deferral, undo/redo, Activity log), unified Command Catalog, CLI/MCP, standalone export, and native Metal Brushwork compute shaders.
   - Compiled to **WASM** (`dotwork-wasm`) for **Dotwork Web Designer** and standalone web embeds.
   - Compiled to **native Apple Silicon C-ABI / XCFramework** (`dotwork-ffi`) for **LayerThing macOS**.
   - Compiled to a **native CLI + stdio MCP binary** (`dotwork-cli`) driving either designer over Unix socket (and running headless `check`, `render`, `export`).
2. **Thin, Platform-Native Designer Shells (`designers/`):**
   - **`designers/layerthing-macos/`**: Stays a **100% native macOS AppKit / Core Animation / Metal / `WKWebView` app** — honoring Tim's core principle that native GPU, Core ML / Vision on-device models, and local files remain first class. Keeps Tim's UI shell and 36 `App/Tests` suites intact; replaces `LayerThingEngine`'s Swift guts with a thin `BridgeKit/` Swift FFI adapter over `DotworkFFI`.
   - **`designers/dotwork-web/`**: Stays a **thin React + `@dotwork/ui` web shell** organized by pure domains, stateless containers, and single-responsibility engines over `@dotwork/render-host` (`dotwork-wasm`) and `@dotwork/particle-host` (**Brushwork** WebGL2).
3. **Brushwork (Painterly & Living-Canvas Engine):** Renamed cleanly from all legacy product-name references. Lives as a shared engine capability across `libs/particle-shapes`, `libs/particle-host`, and `libs/rust/dotwork-brushwork` (Kubelka-Munk pigment mixing, impasto relief, painted backplates, 3D `Thread`, Fluid Wind / River transitions, recursive node Enter/Change/Exit cascade).

### 1.2 Hard Invariants (NEVER Violate)
- **Active repo:** `/Users/crcn/Developer/fourthplaces/dotwork` (implementation branch `codex/unified-engine`, cut from `main` at user request; `dev` exists at `128a9e9`; `archive/legacy-dotwork` preserves legacy history at `730155e`).
- **Zero external repo coupling:** Build all Rust code natively in this repository. Never access another local source repository. Strip all legacy branding in Phase 0.
- **Personal files boundary:** NEVER stage or commit anything from `projects/`, `data/`, `.env`, or `__pycache__/`. Existing gitignored local packs under `projects/` stay untouched on disk and load dynamically.
- **Never touch the designer's running LayerThing app:**
  - Always set `AGENT_NAME=dotwork` for every macOS build/test (builds `cool.wizard.LayerThing.agent` with `LT_HANDLER_RANK=None`, claiming no documents and never replacing the designer's `CODEX` build).
  - Never talk to `~/Library/Application Support/LayerThing/control.sock` during tests. Always launch headless on a board copy in `/tmp/lt-dotwork/`:
    ```bash
    open -g -j -n -a <build>/LayerThing.app /tmp/lt-dotwork/board.layerthing --args \
      -LTHeadless YES -LTSocket /tmp/lt-dotwork/x.sock -ApplePersistenceIgnoreState YES
    LAYERTHING_SOCKET=/tmp/lt-dotwork/x.sock <cli> call app.status '{}'
    ```
    Then `kill` that PID and `rm -rf /tmp/lt-dotwork/`.
- **App never silently mutates look files:** Board files (`*.layerthing`) autosave; `look.json` and `graph.json` are read-only inputs to the designer (unless an explicit future "save defaults" action is triggered by the user).

### 1.3 Verified Local Toolchain Snapshot (This Mac)
| Tool | Status | Version / Action |
|---|---|---|
| `rustc` / `cargo` | Installed | `1.90.0` |
| `wasm-pack` / `wasm-bindgen` | Installed | `0.13.1` / `0.2.106` (exact match for existing `runtime_wasm.js`) |
| `swift` / `xcodebuild` | Installed | Apple Swift `6.2.4` (`swiftlang-6.2.4.1.4`), macOS 26 SDK |
| `node` / `pnpm` / `python3` | Installed | `v24.0.1` / `10.28.0` / `3.14.2` |
| `xcodegen` | Installed | `/opt/homebrew/bin/xcodegen` (`designers/layerthing-macos` already folded on `dev`) |
| `cbindgen` | Optional | `cargo install cbindgen` (or maintain audited `dotwork_ffi.h` verified by Rust FFI layout tests) |

### 1.4 Elegance Guardrails (4 Architectural Traps to Avoid)

To keep the implementation genuinely clean rather than an over-engineered bridge:
1. **Keep the FFI boundary tiny (~12 functions, never field-by-field):** Use JSON command/snapshot envelopes at the human-speed authoring boundary (clicks, menu actions, MCP commands, save/load — <1ms) and ONE zero-copy uniform-arena fill (`dotwork_canvas_eval_frame`) on the 60/120fps GPU hot path. Never mirror dozens of granular Rust structs across C-ABI.
2. **One canonical internal IR — edge codecs only:** Never branch `if layerthing { ... } else { ... }` inside `dotwork-core` or `dotwork-studio`. Decode `look.json`, `render-module/v2`, `*.layerthing`, and `render-document/v2` at the **edge** into one unified `dotwork.skin/v1` IR (preserving unknown keys for lossless round-tripping).
3. **Designer Renderer = Consumer Player (zero duplicated GPU hosts):** Apple has **one** `DotworkPlayer` Metal engine used by macOS LayerThing (`MetalCanvasHost` + `MetalResampler`), iOS `LayerThingPlayer`, and third-party SwiftUI apps. Web has **one** `@dotwork/player` engine used by `dotwork-web` Studio and third-party React/HTML embeds. What you see in the designer is byte-for-byte what ships in consumer apps.
4. **Keep the Rust workspace lean (4 crates + thin targets, not 11):** Separate only the one wall that matters — pure zero-I/O runtime (`dotwork-core`) vs. stateful authoring (`dotwork-studio`) + optional heavy GPU (`dotwork-brushwork`) + thin targets (`targets/{dotwork-ffi, dotwork-wasm, dotwork-cli}`).

---

## 2. Monorepo Organization & Architectural Walls

### 2.1 High-Level Architecture Diagram

```mermaid
flowchart TB
    subgraph Designers["designers/ — Platform-Specific UI Shells & App-Only Libraries"]
        direction LR
        Mac["designers/layerthing-macos/<br/>Native macOS App (AppKit + Swift 6)<br/>• BoardDocument, BoardWindowController (3-pane + tabs)<br/>• BoardView (Core Animation) + FreezePolicy<br/>• MetalCanvasHost + MetalResampler + WebCanvasHost<br/>• AppKit Dials Pane, Sidebar, GraphPane, Drawer<br/>• LookWatcher (FSEvents) + Core ML / Vision<br/>• BridgeKit/ (app-specific Swift FFI adapter)"]
        Web["designers/dotwork-web/<br/>Web Designer App (React + Vite)<br/>• app/ (@dotwork/studio — pure domains, engines, containers)<br/>• ui/ (@dotwork/ui — web-only primitives, views &amp; CSS)<br/>• WebGL2 / Brushwork / Embed canvas hosts"]
    end

    subgraph Shared["libs/ — Shared Libraries (Zero App-Specific UI)"]
        direction TB
        subgraph Rust["libs/rust/ — Unified Dotwork Rust Editor Core (Cargo Workspace)"]
            Schema["dotwork-schema<br/>look.json, *.layerthing, graph.json,<br/>render-module/v2, render-document/v2,<br/>BookDocument + Brushwork Theme,<br/>LookValidator + unknown-key retention"]
            Eval["dotwork-eval<br/>Dial clamp/step/sweet-spot/roll,<br/>StateMachine + StateRun (epoch+carry) +<br/>Natural Springs + Node Cascade,<br/>RenderPlan &amp; float4 uniform packing"]
            Shader["dotwork-shader<br/>LayerThing MetalSource (prelude/LTDials/#line)<br/>+ Write-Once WGSL → Metal MSL &amp; GLSL ES 300 (naga)<br/>+ Spice resolution &amp; texture slots"]
            Brushwork["dotwork-brushwork<br/>Native Apple Metal (wgpu/WGSL) Brushwork<br/>compute strokes, KM pigment &amp; impasto relief"]
            Studio["dotwork-studio<br/>BoardSession + CanvasSession, EditOrigin,<br/>held-dial deferral, Undo/Redo, Variants/Sweeps,<br/>Activity + Inverse, Unified CommandCatalog"]
            Export["dotwork-export<br/>Standalone Metal, Web &amp; render-bundle/v2"]
            FFI["dotwork-ffi<br/>C-ABI staticlib + dotwork_ffi.h + XCFramework"]
            WASM["dotwork-wasm<br/>wasm-bindgen (pkg-studio + pkg-reader)"]
            CLI["dotwork-cli<br/>CLI + Unix Socket + stdio MCP + Headless Render"]
        end

        Assets["libs/spices/ &amp; libs/bridge/<br/>Shared Spice Drawer (metal/glsl/wgsl/js)<br/>+ Web Bridge (layerthing.js + states.vectors.json)"]
        TS["Shared Web Engine Packages<br/>libs/stage-protocol • libs/machine<br/>libs/render-host • libs/particle-host<br/>libs/particle-shapes (WebGL2 Brushwork/KM/Impasto/Fluid Wind)"]
    end

    Mac -->|"Native C-ABI / Swift FFI"| FFI
    Mac -.->|"Bundled / Live Dev Resources"| Assets
    Web --> TS
    TS -->|"WASM"| WASM
    TS -.->|"Spices / Bridge"| Assets

    FFI --> Studio
    FFI --> Brushwork
    WASM --> Studio
    CLI --> Studio
    Studio --> Schema
    Studio --> Eval
    Studio --> Shader
    Studio --> Export
    Shader -.-> Assets
```

### 2.2 Directory Tree (`libs/` vs `designers/`)

```text
dotwork/
├── libs/                               # SHARED LIBRARIES (consumed by any designer, press, or CLI)
│   ├── rust/                           # Single Cargo workspace — Lean 4-Crate Dotwork Rust Core
│   │   ├── Cargo.toml                  # workspace members + shared dependency versions
│   │   ├── dotwork-core/               # Pure zero-I/O engine: Skin IR + edge codecs, Dials, StateMachine+Springs,
│   │   │                               # Naga WGSL->MSL/GLSL/SPIR-V compiler, .dotwork bundle & type codegen
│   │   ├── dotwork-studio/             # Stateful authoring: BoardSession/CanvasSession (plain JSON + single-file ZIP .layerthing),
│   │   │                               # WorkspaceHost, Undo, Activity, held-dial deferral, CommandCatalog, 4-stage compile orchestrator
│   │   ├── dotwork-brushwork/          # Optional native wgpu/Metal Brushwork painterly engine
│   │   └── targets/
│   │       ├── dotwork-ffi/            # Thin C-ABI + UniFFI shell (Apple XCFramework + Android .aar)
│   │       ├── dotwork-wasm/           # Thin wasm-bindgen shell -> libs/render-host/wasm/{pkg-studio,pkg-reader}
│   │       └── dotwork-cli/            # Single binary: serve, compile, export, render, check, call, mcp
│   │
│   ├── spices/                         # Single shared Spice Drawer (metal/, glsl/, wgsl/, js/)
│   ├── bridge/                         # Shared Web Canvas Bridge (layerthing.js, states.test.js, states.vectors.json)
│   ├── stage-protocol/                 # @dotwork/stage-protocol (zero-dep TS wire contract)
│   ├── machine/                        # @dotwork/machine (ONLY TS package allowed to import immer)
│   ├── particle-shapes/                # @dotwork/particle-shapes (standalone WebGL2 Brushwork engine)
│   ├── particle-host/                  # @dotwork/particle-host (StageHost adapter over particle-shapes)
│   └── render-host/                    # @dotwork/render-host (StageHost over dotwork-wasm + WebGL2 + embed)
│
├── designers/                          # DESIGNER APPS (each owns its platform chrome & app-specific libs)
│   ├── layerthing-macos/               # Native macOS App (folded from fourthplaces/layerthing)
│   │   ├── App/                        # Native AppKit/SwiftUI UI, Metal/WebKit hosts, Resources, App/Tests (36 suites)
│   │   ├── BridgeKit/                  # App-specific thin Swift package wrapping DotworkFFI.xcframework
│   │   ├── project.yml                 # XcodeGen spec (links BridgeKit + DotworkFFI + ../../libs/{spices,bridge})
│   │   ├── Makefile                    # build, cli, run, test, agent-verify (respects AGENT_NAME)
│   │   ├── scripts/                    # xcbuild.sh, run_app_macos.sh, resolve_agent_name.sh, etc.
│   │   └── .mcp.json                   # Points at ../../libs/rust/target/release/layerthing mcp
│   │
│   └── dotwork-web/                    # Web Designer App
│       ├── app/                        # @dotwork/studio (moved from apps/dotwork)
│       └── ui/                         # @dotwork/ui (web-only React UI primitives, views & CSS, moved from packages/dotwork-ui)
│
├── examples/                           # Shared example looks & boards (pop, specks, tide, screen, poster, examples.layerthing)
├── server/                             # Local zero-dep Python dev server (API, Core ML vision-analyze, project store)
├── scripts/                            # check-walls.mjs (Walls 1–14), build-rust-wasm.sh, build-rust-ffi.sh
├── docs/                               # Architecture, transitions, unified contract
└── projects/                           # GITIGNORED personal design files (never committed)
```

### 2.3 Mechanical Boundary Walls (`scripts/check-walls.mjs`)
Keep all 12 existing architectural walls (remapped to `libs/*` and `designers/dotwork-web/{app,ui}`, removing legacy package-scope strings) and enforce two new monorepo walls:
- **Wall 1–3:** `libs/particle-shapes` standalone; `immer` ONLY in `libs/machine`; `libs/stage-protocol` zero-dep; `libs/particle-host` and `libs/render-host` production-pure (no React/UI/machine), `render-host` independent of `particle-host`.
- **Wall 4–5:** `designers/dotwork-web/ui` pure & dumb (no `fetch`, storage, clock, `Math.random`, or `@dotwork/machine`); all CSS lives in `designers/dotwork-web/ui`; `designers/dotwork-web/app` imports UI only through `@dotwork/ui`.
- **Wall 6–12:** No cross-domain sideways imports in `designers/dotwork-web/app/src/domains/*`; pure domain/app core files; one writer per top-level state key in reducers; stateless containers (`useEffect`/`fetch`/engine imports forbidden); one `createMachine` in `main.tsx`; every declared event has both a dispatcher and a reader; engines dispatch only their own domain namespace (`window` may also dispatch `ui/*`).
- **Wall 13 (Shared vs App isolation):** No file under `libs/` may import from `designers/`.
- **Wall 14 (No cross-designer imports):** No file under `designers/<appA>/` may import from `designers/<appB>/`.

---

## 3. LayerThing Homework — Complete Subsystem Reference & Invariants

Before touching a line of Swift or Rust, Astra MUST understand every subtle behavior in Tim's LayerThing so the gut-swap preserves **100% functional parity**.

### 3.1 Window, Chrome & Responder Chain (`App/Sources/App/`, `Panel/`, `Sidebar/`, `Drawer/`)
- **Three-column `NSSplitViewController` (`BoardWindowController.swift`):**
  1. **Left Sidebar** (`CanvasSidebar`, 180–320pt): Pages list over Canvases list (with ~96px thumbnails, status indicators, and a "New" badge for canvases spawned by Claude that the designer hasn't selected yet).
  2. **Center Column** (`DrawerController` wrapping `BoardAreaController`, min 320pt):
     - Top area: **Board** (`BoardViewController`) OR **Node Graph** (`GraphPane`, toggled in place via `⌥⌘G` — never inside the bottom drawer!).
     - Bottom collapsible **Drawer** (`⇧⌘Y`): Two tabs only — **Activity** (`⌥⌘A`) and **Log** (`⌥⌘L`). Pressing the active tab's shortcut closes the drawer.
  3. **Right Inspector** (`DialsViewController`, AppKit, 280–420pt):
     - Rebuilt in pure AppKit for silky 60fps scrolling (`PanelControls`, `DialRowView`, `CommitField`, `PanelNumber`).
     - Supports horizontal scrubbing on number dial names, sweet-spot range ticks, lock buttons, Roll / Reset, colour pickers, seed rolls, States section (buttons for triggers, sliders for numbers, pickers for choices, switches for bools, live layer state badges, driven-dial badges, deferred-by-Claude indicators), and validation warning banners.
- **Native Document Tabbing (`BoardDocument.swift`, `BoardWindowController.swift`):**
  - UTI `cool.wizard.layerthing.board`, extension `.layerthing`, `autosavesInPlace = true`.
  - Window tabbing identifier `cool.wizard.LayerThing.board`; boards open as tabs in one window (`AppSettings.boardsAsTabs()`).
  - **Autosave vs Quiet Viewport Save:** Edits write the `.layerthing` file after a **1-second settle pause** (`savePause = 1s`). Panning/zooming writes the file quietly once settled WITHOUT marking the document dirty, and skips the quiet write if the file changed externally on disk.
  - **Headless Mode (`-LTHeadless YES`):** `NSApp.setActivationPolicy(.accessory)`, `ApplePersistenceIgnoreState = true`, toolbar autosave disabled, windows parked offscreen at `(-30000, -30000)`, `alphaValue = 0`, `ignoresMouseEvents = true`, `hasShadow = false`, `.transient | .ignoresCycle` — still ordered in so Metal and WebKit render real frames for `canvas.screenshot`!
- **Exact UI Strings, Symbols & Shortcuts (Tested by `App/Tests/`):**
  - Removing a canvas is ALWAYS `"Close Canvas"` (with `Edit ▸ Delete` and Delete key as aliases).
  - Claude undo names are ALWAYS `"<Action> by Claude"` (e.g., `"Add Canvas by Claude"`, never `"Claude: ..."`).
  - Problem symbols: error = `xmark.octagon.fill` (red); warning = `exclamationmark.triangle.fill` (multicolor).
  - Zoom steps for `⌘+` / `⌘-`: exact array `[2, 5, 10, 25, 33, 50, 67, 100, 150, 200, 300, 400, 600, 800]` percent (step to next strictly above/below).
  - Observation glue (`Board/Track.swift`): views subscribe reactively via Swift `Observation` (`withObservationTracking`); models never push directly into views.

### 3.2 Infinite Board & `FreezePolicy` (`App/Sources/Board/`)
- **Zero-Redraw Pan & Zoom (`BoardView.swift`, `CanvasItem.swift`):** Each canvas is a Core Animation layer placed at `position` (top-left in board units, 1 unit = 1 canvas pixel at zoom 1) and `size` (canvas pixels). Panning and zooming transform the world view without redrawing canvases.
- **5-Tier Pure `FreezePolicy` (`FreezePolicy.swift`):**
  - Constants: `smallSide = 64pt`, `webCap = 12` (~600 MB WebContent cap), `wakeBudget = 3` simultaneous loading pages, `linger = 5s`.
  - Metal canvases are cheap and take **0 web slots**.
  - Priority order for live slots:
    1. Wanted canvases (visible & long side ≥ 64pt, OR selected, OR requested for screenshot) that `needsPicture` (never rendered or changed while frozen).
    2. Wanted canvases already live (prevents thrashing during pan/zoom).
    3. Other wanted canvases.
    4. Off-screen canvases that `needsPicture` (**1 web slot reserved** while any wait, so every canvas loads once and reports real status!).
    5. Recently unwanted canvases within `linger` (`5s`), most recent first.
  - Frozen `WebCanvasHost` tears down its `WKWebView` (freeing its WebContent process) and shows a `640px`-long-side `CGImage` cover with `.trilinear` minification until thawed + first frame drawn.

### 3.3 Native Canvas Hosts & Live Reload (`App/Sources/Canvas/`)
- **`MetalCanvasHost` + `MetalResampler`:**
  - Single shared `MTLDevice` + `MTLCommandQueue` (`MetalContext.shared`).
  - Compiles shader source **off the main thread** (`@concurrent` `device.makeLibrary(source:)`).
  - On compile error: status becomes `.failed(readableError)` with `#line`-mapped filename & line, **keeping the last good `MTLRenderPipelineState` and frame visible**.
  - **Mipmapped Anti-Aliased Zoom (`MetalResampler`):** When shown ≥ 100%, draws straight into `CAMetalLayer` drawable. When zoomed smaller than full pixel size, renders full canvas pixels into a mipmapped `MTLTexture` (`full`) and downsamples via `MetalResampler` so `LTFrame.size` / `in.position` stay in true canvas pixels with zero shimmer, and zooming alone only resamples without re-running the look shader!
  - Draws strictly on demand (`CADisplayLink` paused immediately after drawing; unpaused only on dial change, resize, reload, or active state transition). Records GPU frame time from `MTLCommandBuffer.gpuEndTime - gpuStartTime`.
  - Target pixel format: `.bgra8Unorm` (display-ready sRGB output, no hardware sRGB conversion).
- **`WebCanvasHost` + `LookSchemeHandler` + `WebCanvasPolicy`:**
  - Serves look files over custom URL scheme `layerthing://<sanitized-canvas-id>/<path>`, with `/_spices/<lang>/<file>` resolving local `<look>/spices/` first, then shared `libs/spices/`.
  - Injects `libs/bridge/layerthing.js` at document start. Uses `.nonPersistent()` `WKWebsiteDataStore` for look canvases (zero state bleed between reloads/boards). Enforces same-origin policy and blocks external redirects/drops.
  - Tracks `dialsSent` / `framesSeenAtSend` / `frames` so `canvas.screenshot` awaits the exact frame reflecting the latest dial push. Auto-reloads once on WebContent crash; stops after a second crash until manual reload.
  - `LTFrame.time` / canvas clock starts on first `lt.ready()` (or `1s` fallback if page never calls `lt.ready()`). Live reload on file edit preserves the running clock; explicit `Canvas ▸ Reload` restarts it at `0`.
- **`LookWatcher` (`FSEvents`):**
  - One `FSEventStream` per canonicalized real folder path (`kFSEventStreamCreateFlagFileEvents | NoDefer | WatchRoot`), `60ms` quiet debounce, ignores dotfiles, `*~`, `*.swp`, and `*.layerthing` (so board autosaves never trigger canvas reloads!).

### 3.4 Exact Engine Semantics (`Engine/Sources/LayerThingEngine/` & `Model/`)
1. **Dial Clamping & Checking (`Dials.swift`):**
   - `clamp`: snap to `step` from `min` using **round-half-away-from-zero** (`(x).rounded()`), THEN clamp `[min, max]`, THEN round to `max(decimals(step), decimals(min), decimals(max))` (prevents `0.30000000000000004`).
   - `check` (used by `dials.set` and `canvas.spawn`): refuses wrong types AND refuses hex colors missing leading `#`; out-of-range numbers are **clamped, not refused**.
   - `overrides`: writes only dials where `clamp(val) != clamp(default)` (so `#FF0000` equals default `#ff0000` and is omitted from `.layerthing`).
   - `roll`: with `ids == nil`, skips `hidden == true`, `cost != "live"`, `locked`, `held`, and `driven` (reporting `skipped: { id: "locked" | "held" | "driven" }`). Unstepped number dials round to `4 - floor(log10(range))` decimals. Seed dials roll 6 chars from `"abcdefghjkmnpqrstuvwxyz23456789"`.
2. **O(1) State Evaluation (`StateMachine.swift` + `CanvasModel+States.swift`):**
   - `StateMachine.evaluate(look, inputs, events, time, base, carry)` is pure and verified against `libs/bridge/states.vectors.json`.
   - **`StateRun` epoch + carry:** After every evaluation consuming events `<= time`, advance `epoch = time`, store `carry`, and drop consumed events — keeping frame evaluation **O(1)** even across hours of infinite looping or dense scroll scrubbing!
   - Driven dials: at rest, dials named by the layer's current state; mid-transition, all dials named by that layer's states.
3. **Activity Log & Safe Revert (`Activity.swift`):**
   - Capped at `500` entries; rapid designer repeats with identical `coalesceKey` within `0.5s` merge into one entry (keeping the *original* before-values for Revert, updating timestamp).
   - Skips recording when `isUndoing || isRedoing`.
   - Every reversible entry stores an `ActivityInverse` (`.dials`, `.position`, `.size`, `.remove`, `.putBack`) bound to a **weak canvas identity** (never reverts a different canvas that happened to get the same ID).
4. **Collaborative Human + AI Rules (`CanvasModel.swift`, `AppCommandHandler.swift`):**
   - `beginHold(dial)` / `endHold(dial)`: while designer drags a slider, Claude's `dials.set` queues into `deferredSets`, returns `{ deferred: [id] }`, and lands cleanly on release.
   - `canvas.spawn`: only selects the new canvas if `select: true` OR (nothing selected AND on showing page); otherwise marks `isNewFromClaude = true` without stealing designer focus or switching pages!
   - `dials.reset` by Claude leaves locked dials alone unless Claude explicitly names them.
5. **Control Socket & MCP (`ControlServer.swift`, `MCPServer.swift`, `Commands.swift`):**
   - Newline-delimited JSON over Unix socket (`~/Library/Application Support/LayerThing/control.sock` or `LAYERTHING_SOCKET`).
   - Request: `{"id": 1, "command": "dials.set", "params": {...}}`
   - Response: `{"id": 1, "ok": true, "result": {..., "board": "<name>"}}` or `{"id": 1, "ok": false, "error": "..."}`
   - CLI exit codes: `0` ok, `1` app error / `check` problems, `2` usage, `3` app not running & couldn't start, `4` timeout, `5` socket broken/refused.
   - MCP server exposes every command from `CommandCatalog` with dots replaced by underscores (`dials.set` → `dials_set`), plus `readOnlyHint` and `destructiveHint`.

---

## 4. Shared Rust Core — Crate-by-Crate Coding Spec (`libs/rust/`)

### 4.1 End-to-End Runtime Data Flow

```mermaid
sequenceDiagram
    autonumber
    actor Designer
    actor Claude as Claude (MCP)
    participant CLI as dotwork-cli (MCP/Socket)
    participant Shell as Designer Shell (macOS BridgeKit OR Web RenderBoardHost)
    participant Core as Shared Rust Core (dotwork-studio + dotwork-eval)
    participant GPU as Native MetalCanvasHost OR WebGL2 Engine

    par Human Edit
        Designer->>Shell: Drag slider ("wake") → beginHold + setParam
        Shell->>Core: execute(origin=Designer, begin_hold / set_param)
        Core-->>Shell: Applied + Undo step + Activity entry + Dirty flags
    and AI Edit (Concurrent)
        Claude->>CLI: dials_set { canvas: "c1", values: { wake: 0.22, lines: 140 } }
        CLI->>Shell: Unix Socket JSON / Local API
        Shell->>Core: execute(origin=Claude, dials.set)
        Note over Core: "wake" is held → queued in deferred_sets!<br/>"lines" applied immediately + Undo "Set Lines by Claude"
        Core-->>Shell: { values: { lines: 140 }, deferred: ["wake"] }
        Shell-->>CLI: JSON response
        CLI-->>Claude: MCP tool result
    end

    Shell->>Core: tick(canvas_time) + pack_dials_f32x4(MTLBuffer / Float32Array)
    Core-->>GPU: Zero-copy packed uniform floats + active transition blend
    GPU-->>Designer: 60fps / on-demand frame rendered
```

### 4.2 Crate Dependency Graph (Strict Acyclic DAG)
```text
dotwork-schema   (zero internal deps; serde, serde_json, thiserror)
      │
      ├──► dotwork-eval       (depends on: dotwork-schema)
      ├──► dotwork-shader     (depends on: dotwork-schema, naga)
      └──► dotwork-brushwork  (depends on: dotwork-schema, wgpu, bytemuck)
                  │
                  ▼
           dotwork-studio     (depends on: schema, eval, shader)
                  │
                  ├──► dotwork-export  (depends on: schema, eval, shader, studio)
                  ├──► dotwork-wasm    (depends on: schema, eval, shader, studio, export, wasm-bindgen)
                  ├──► dotwork-ffi     (depends on: schema, eval, shader, studio, export, brushwork)
                  └──► dotwork-cli     (depends on: schema, eval, shader, studio, export, brushwork, wgpu)
```

### 4.3 Exact Module Blueprint per Crate

#### Crate 1: `libs/rust/dotwork-schema`
- `src/look.rs`: `Look`, `LookOutput`, `OutputKind`, `DialSpec`, `DialType`, `InputSpec`, `InputKind`, `StateSpec`, `TransitionSpec`, `LayerSpec`, `BlendSpec`, `SizePreset` (all 13 presets).
- `src/board.rs`: `Board`, `PageSpec`, `CanvasSpec`, `Viewport`, unknown-key `BTreeMap<String, Value>` retention, and `format_board_json(&Board) -> String` (deterministic byte-identical writer matching `CONTRACT.md`).
- `src/graph.rs`: `GraphSpec`, `GraphNode`, `GraphWire`, `GraphSpec::fallback(&Look)`.
- `src/module.rs`: Dotwork `ModuleManifest` (`render-module/v2`), `RenderDocument` (`render-document/v2`), `StudioDocument`, `PublishedBundle` (`render-bundle/v2`), `RenderProject`, `BookDocument` + Brushwork `NodeTransitionConfig` (`enter`/`change`/`exit`).
- `src/upgrade.rs`: `upgrade_legacy_module_json(&str) -> Result<String>` (seamlessly converts LayerThing `look.json` OR legacy modules into `render-module/v2`) and `upgrade_project_json(&str) -> Result<String>`.
- `src/validate.rs`: `LookValidator::problems(&Look, Option<&GraphSpec>) -> Vec<String>` + `detect_unknown_keys(raw_json, file_name)` (exact parity with `LookCheck` in `Commands.swift`!).

#### Crate 2: `libs/rust/dotwork-eval`
- `src/dials.rs`: `clamp`, `check`, `resolved`, `overrides`, `HexColor::{parse, canonical, to_hex}`, `seed_to_vec4` (FNV-1a 64-bit), `roll` (seeded xoshiro/splitmix64 RNG, `sweet_only` / `explore15` / `full_range`, `skipped` map, base31 6-char seeds).
- `src/curves.rs`: `linear`, `easeIn`, `easeOut`, `easeInOut`, `cubic(x1,y1,x2,y2)` (Newton-Raphson solver), AND Dotwork natural springs `spring` / `spring(bounce)` (`Smooth = spring(0)`, `Snappy`, `Bouncy` — analytical critically/under-damped spring with velocity carry on interruption!).
- `src/state_machine.rs`: Pure `evaluate(look, inputs, events, time, base, carry) -> Evaluation` + `StateRun` O(1) epoch+carry manager. **Must pass 100% of `libs/bridge/states.vectors.json`.**
- `src/pack.rs`: `pack_lt_dials` (LayerThing `LTDials` 1 `float4` per dial) AND `pack_wgsl_params` (std140/WGSL `Params` uniform layout with alignment padding matching `packages/render-host/assets/compiled/*/shader.metal`).
- `src/plan.rs`: `evaluate_render_plan(...) -> RenderPlan` (evaluates scenes, active transitions with `from_passes`/`to_passes`, cues, continuous drivers, `dice_ledger`, and `schedule: Idle | Animate`).
- `src/timeline.rs`: `evaluate_project_timeline(&[SequenceItem], t_secs) -> SequenceFrame` (backing `WasmStudioProject` & `evaluateProjectTimelineJson`).

#### Crate 3: `libs/rust/dotwork-shader`
- `src/metal_source.rs`: `MetalSource::build(look, output, look_dir, spices_dir) -> Result<String>` — exact prelude (`LTVertexOut`, `LTFrame`, `lt_vertex`), generated `struct LTDials`, Spice drawer resolution (`<look>/spices/metal/` → `libs/spices/metal/`, `..` & `/` rejected, deduped), `#line` marks, look source.
- `src/wgsl_compiler.rs`: Resolves `libs: ["lt::hash", "lt::noise", ...]` from `libs/spices/wgsl/` (or local `<look>/spices/wgsl/`), parses WGSL with `naga::front::wgsl`, validates with `naga::valid::Validator`, and emits:
  - **Metal MSL** (`naga::back::msl`) for `MetalCanvasHost` on macOS/iOS & `dotwork-cli render`.
  - **GLSL ES 300** (`naga::back::glsl`) for WebGL2 in `designers/dotwork-web` & standalone embed.
  - Preserves image/mask `texture_2d<f32>` + `sampler` bindings so Metal looks can take photos/cutouts/masks!

#### Crate 4: `libs/rust/dotwork-studio`
- `src/origin.rs`: `EditOrigin::{Designer, Claude}`, `undo_name(&self, action: &str) -> String` (`"<Action> by Claude"`).
- `src/activity.rs`: `ActivityLog` (500 cap, `0.5s` designer coalescing, cursor-based `list(since)`, `ActivityInverse` bound to opaque `CanvasInstanceId` UUID so closed/reused IDs never mis-revert, `refresh_revertability`, `dial_list` formatter `"Ink 1, Ink 2 and 4 more"`).
- `src/canvas.rs`: `CanvasSession` — owns `Look` / `ModuleManifest`, `StudioDocument`, base values, `StateRun`, rendered values, `dial_drivers`, `locked`, `held_dials`, `deferred_sets`, `declared_dials`, `logs` (100-line ring buffer + load stretch tracking), variants/takes, candidate sweeps (`begin_hold` / `end_hold` leases), compiled shaders, bundled assets, undo/redo checkpoints.
- `src/board.rs`: `BoardSession` — owns pages (`PageSpec` list, `used_page_ids`, `page_id`, per-page viewport stash), canvases (`CanvasSession` map, `used_canvas_ids`, `selected_id`), `ActivityLog`, board-level undo/redo stack, stable `.layerthing` serialization.
- `src/catalog.rs` + `src/commands.rs`:
  - **27 LayerThing commands:** `app.status`, `app.commands`, `board.open`, `board.save`, `board.list`, `page.list`, `page.add`, `page.show`, `page.rename`, `canvas.spawn`, `canvas.close`, `canvas.move`, `canvas.resize`, `canvas.select`, `canvas.screenshot`, `canvas.reload`, `canvas.logs`, `dials.get`, `dials.set`, `dials.roll`, `dials.reset`, `dials.lock`, `graph.get`, `states.get`, `inputs.set`, `inputs.trigger`, `activity.list`, `look.check`.
  - **11 Dotwork Web Studio commands:** `set_input`, `preview_scene`, `begin_hold`, `end_hold`, `apply_mutations` (`set_param`, `set_node_preset`, `toggle_param_lock`, `apply_candidate`), `roll`, `preview_cue`, `preview_driver`, `reset_sim`, `generate_candidate_sweep`, `preview_candidate`.
  - Returns structured `CommandEffect`s for platform-only operations (e.g., `OpenDocumentFile`, `CaptureCanvasScreenshot`, `ReloadCanvasHost`) so the Rust core never needs AppKit or DOM imports!

#### Crate 5: `libs/rust/dotwork-export`
- Implements the closed-algebra `.dotwork` bundle format (`skin` + `config` + `baked`, JSON/ZIP container) and 4-stage dependency-hashed pipeline (`Medium → Prepare → Bake → Live`) specified in [export-and-player-api.md](export-and-player-api.md), plus `.d.ts` TypeScript codegen from `PublicInterface`.
- `export_metal(look_dir, out_dir, spices_dir, opts)` → writes `look.metal` (spices inlined, `#line` marks stripped for clean standalone line numbers), `dials.json`, `states.json`, `README.md` (with `LTDials` slot table + packed defaults), plus `reference.png` (if rendered). Refuses non-empty `--to` folder.
- `export_web(look_dir, out_dir, spices_dir, bridge_path)` → copies web entry folder (excluding `*.layerthing`), `look.json`, referenced `spices/`, `bridge/layerthing.js` (injecting `<script src>` before first script), `assets/`, `bakes/`, `README.md`.
- `export_bundle(&CanvasSession) -> PublishedBundle` (`.dotwork` / `render-bundle/v2` consumed by `WasmRenderPlayer`, `@dotwork/player`, and `DotworkPlayer`).

#### Crate 6: `libs/rust/dotwork-wasm`
Exposes the **exact** `wasm-bindgen` TypeScript ABI already expected by `libs/render-host`:
- `WasmRenderStudio`, `WasmRenderPlayer`, `WasmStudioProject`
- `seedToVec4`, `upgradeLegacyModuleJson`, `upgradeProjectJson`, `evaluateProjectTimelineJson`
- Built by `scripts/build-rust-wasm.sh` into `libs/render-host/wasm/pkg-studio/` and `libs/render-host/wasm/pkg-reader/`.

#### Crate 7: `libs/rust/dotwork-ffi`
Clean, minimal C-ABI (`dotwork_ffi.h`) compiled via `scripts/build-rust-ffi.sh` into `DotworkFFI.xcframework` (`aarch64-apple-darwin` staticlib):
```c
typedef struct DotworkBoardHandle DotworkBoardHandle;
typedef struct DotworkCanvasHandle DotworkCanvasHandle;

void dotwork_string_free(char* ptr);

// Formats & validation (stateless)
char* dotwork_look_check_json(const char* folder_path);
char* dotwork_metal_source_build_json(const char* look_json, const char* output_kind,
                                      const char* look_dir, const char* spices_dir);
char* dotwork_wgsl_compile_json(const char* wgsl_source, const char* libs_json,
                                const char* look_dir, const char* spices_dir);

// Stateful Board & Canvas sessions
DotworkBoardHandle* dotwork_board_create(const char* board_json_or_null, const char* file_path_or_null);
void dotwork_board_destroy(DotworkBoardHandle* board);
char* dotwork_board_serialize_json(const DotworkBoardHandle* board, const char* target_folder_or_null);
char* dotwork_board_dispatch_json(DotworkBoardHandle* board, const char* origin,
                                  const char* command_name, const char* params_json);
char* dotwork_board_snapshot_json(const DotworkBoardHandle* board);

// Hot-path 60fps tick & zero-copy GPU uniform fill (zero JSON allocations per frame!)
bool dotwork_canvas_tick(DotworkBoardHandle* board, const char* canvas_id,
                         double host_time_secs, uint8_t* out_dials_changed);
size_t dotwork_canvas_pack_dials_f32x4(const DotworkBoardHandle* board, const char* canvas_id,
                                       float* out_floats, size_t max_floats);
```
> **Performance guarantee:** During interactive 60fps scrubbing or state-machine transitions on macOS, `dotwork_canvas_tick` + `dotwork_canvas_pack_dials_f32x4` write directly into `MTLBuffer.contents()` with **zero JSON serialization and zero heap allocations per frame**.

#### Crate 8: `libs/rust/dotwork-cli`
- Single native Rust binary `layerthing` (symlink/alias `dotwork`):
  - `call <command> ['<json>']`, `commands [--json]`, `check <folder>`, `render <folder> --out <png> [...]`, `export <folder> --output metal|web|bundle --to <dir>`, `mcp`.
  - Unix socket transport (`ControlServer` / `ControlClient`) + stdio JSON-RPC 2.0 MCP server.
  - Preserves exact exit codes `0..5` and background app auto-launch (`open -g`, skipped when `LAYERTHING_SOCKET` is set).

#### Crate 9: `libs/rust/dotwork-brushwork`
- Migrated & renamed from `crates/dotwork-painterly/`.
- Native Apple Metal (`wgpu` + WGSL) compute stroke, Kubelka-Munk pigment mixing, and impasto relief renderer.
- Exposes a library API (`lib.rs`) alongside its standalone sandbox binary (`bin/brushwork-sandbox.rs`) so `dotwork-ffi` and `dotwork-cli render` can compile/drive Brushwork painterly looks natively on Metal!

---

## 5. How Both Designers Tie Into the Shared Editor Core

### 5.1 Native macOS LayerThing (`designers/layerthing-macos/`)
1. **`BridgeKit/` (App-specific Swift Package):**
   - Links `DotworkFFI.xcframework` (module `CDotworkFFI`).
   - Owns `DotworkBoardBridge` wrapping `DotworkBoardHandle*` with RAII `deinit { dotwork_board_destroy(handle) }`.
   - Exposes `@MainActor @Observable` view-model projections (`BoardModel`, `CanvasModel`) so every existing AppKit & SwiftUI view (`BoardView`, `DialsViewController`, `CanvasSidebar`, `GraphPane`, `DrawerController`, `BoardWindowController`) keeps observing exact Swift properties via `track(...)` without rewriting the UI!
   - Bridges `UndoManager`: when `dotwork_board_dispatch_json` reports an undoable mutation with `undoLabel` (e.g., `"Set Wake"` or `"Add Canvas by Claude"`), `BridgeKit` registers an undo step on `BoardDocument.undoManager` that invokes `dotwork_board_dispatch_json("board.undo")` / `"board.redo"` and reveals the affected canvas!
   - Bridges platform-only `CommandEffect`s:
     - `board.open` → `NSDocumentController.shared.openDocument(withContentsOf:)`
     - `board.save` → `BoardDocument.save(to:ofType:for:)`
     - `canvas.screenshot` → `MetalCanvasHost.snapshot()` / `WebCanvasHost.snapshot()` PNG write
     - `canvas.reload` → triggers `MetalCanvasHost.reload` / `WebCanvasHost.reload`
2. **Upgraded `MetalCanvasHost` (3 Native GPU Modes, One Host):**
   - **Mode 1 — LayerThing `.metal`:** Calls `BridgeKit.buildMetalSource(...)` → `MTLDevice.makeLibrary(source:)` → binds `LTFrame` (`buffer(0)`) + zero-copy `LTDials` (`buffer(1)`).
   - **Mode 2 — Dotwork Write-Once `.wgsl`:** Calls `BridgeKit.compileWgslToMetal(...)` (`naga` MSL) → `MTLDevice.makeLibrary(source:)` → binds `FrameUniforms`, `Params`, AND `MTLTexture` slots for `image` / `mask` inputs!
   - **Mode 3 — Native Metal Brushwork:** Runs `dotwork-brushwork` compute/render pipelines for Brushwork looks directly on `MTLDevice`.
3. **Brushwork on macOS Board (Immediate + Native):**
   - Any Dotwork Brushwork book (built-in neutral `Twin Orbs` starter or local gitignored packs under `projects/`) can be added to a LayerThing board as a live canvas via a lightweight `BrushworkCanvas` HTML bundle running `libs/particle-host` + `libs/particle-shapes` + `libs/bridge/layerthing.js` inside `WebCanvasHost` (giving immediate 100% WebGL2 parity for KM pigment, impasto, backplates, 3D `Thread`, Fluid Wind / River transitions, Dials, States, and MCP), alongside the native Metal `dotwork-brushwork` path in `MetalCanvasHost`.

### 5.2 Dotwork Web Designer (`designers/dotwork-web/`)
1. **Structure (`designers/dotwork-web/app/` + `designers/dotwork-web/ui/`):**
   - Keeps the exact Immer state-machine domain architecture (`workspace`, `stage`, `canvas`, `selection`, `notes`, `sources`, `designer`, `store`, `modals`, `pipeline`, `window`, `log`) and strict architectural walls.
2. **Unified Engine Connection (`libs/render-host/` → `libs/rust/dotwork-wasm`):**
   - Replaces the opaque external `.wasm` binary with our in-repo `libs/rust/dotwork-wasm` build (`scripts/build-rust-wasm.sh`).
   - Adds a `LayerThingLookLoader` in `libs/render-host` (using `upgradeLegacyModuleJson` from `dotwork-wasm`) so `examples/` LayerThing looks (`pop`, `specks`, `tide`, `screen`, `poster`) and `.layerthing` boards open directly in the Web Designer, with `graph.json` node inspection and Activity/Log surfaces exposed cleanly through `@dotwork/stage-protocol`.
   - `libs/particle-host` + `libs/particle-shapes` continue powering Brushwork books identically through `StageHost` + `AuthoringHost`.

---

## 6. Coding Standards & Testing Discipline (For Astra)

- **Rust (`libs/rust/`):**
  - `#![forbid(unsafe_code)]` in ALL crates except `dotwork-ffi` (where every `unsafe` FFI boundary is isolated to `lib.rs`, checks null pointers, catches panics with `std::panic::catch_unwind`, and has unit tests).
  - Pure functional core (`dotwork-schema`, `dotwork-eval`, `dotwork-shader`) with zero global mutable state and deterministic RNG seeds so every test is 100% reproducible.
  - Run `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.
- **Swift (`designers/layerthing-macos/`):**
  - Swift 6 strict concurrency (`SWIFT_DEFAULT_ACTOR_ISOLATION = MainActor`, `SWIFT_APPROACHABLE_CONCURRENCY = YES`).
  - New tests use Swift Testing (`import Testing`, `@Test`, `#expect`).
  - Keep all 36 existing `App/Tests/*.swift` passing at every single commit.
  - Edit `project.yml`, NEVER `LayerThing.xcodeproj` directly.
- **TypeScript (`libs/` & `designers/dotwork-web/`):**
  - Strict TypeScript (`tsconfig.dotwork.json`), zero wall violations (`node scripts/check-walls.mjs`), rebuild `libs/render-host/assets/embed/embed.bundle.js` whenever `libs/render-host/src/runtime/*` or `embed/*` changes.
- **Cross-Language Golden Parity:**
  - `libs/bridge/states.vectors.json` MUST pass identically in **both** `node libs/bridge/states.test.js` AND `cargo test -p dotwork-eval`!

---

## 7. Phased Execution Plan & Hard Verification Gates

> **Workflow for Astra:** Execute sequentially (Phase 0 → Phase 5). Do not start Phase $N+1$ until Phase $N$'s Verification Gate is 100% green and committed cleanly (never staging `projects/`, `data/`, `.env`, or `__pycache__/`).

### Phase 0 — Monorepo Restructure, Brushwork Rename & LayerThing Fold-In
1. **Prerequisite:** Install `xcodegen` (`brew install xcodegen`).
2. **Strip all 5 tracked legacy product-name references** & rename to **Brushwork**:
   - `packages/particle-shapes/README.md` → `# @dotwork/particle-shapes`
   - `packages/render-host/assets/embed/embed.html` → neutral Dotwork title
   - `packages/render-host/assets/modules/riso-print/module.json` → headline default `"BRUSHWORK"`
   - `scripts/check-walls.mjs` → remove legacy package-scope checks
   - `server/designer_backend.py` → neutral Dotwork / Brushwork `SYSTEM_PROMPT`
3. **Reorganize Dotwork into `libs/` + `designers/dotwork-web/`:**
   - Move `packages/{stage-protocol,machine,particle-shapes,particle-host,render-host}` → `libs/`.
   - Move `apps/dotwork` → `designers/dotwork-web/app/` and `packages/dotwork-ui` → `designers/dotwork-web/ui/`.
   - Move & rename `crates/dotwork-painterly` → `libs/rust/dotwork-brushwork/`.
4. **Fold in `git@github.com:fourthplaces/layerthing.git`:**
   - Place `App/`, `Engine/` (kept temporarily as Phase 0 baseline), `project.yml`, `Makefile`, `scripts/`, `docs/`, `.mcp.json` into `designers/layerthing-macos/`.
   - Place `Spices/` → `libs/spices/`, `Bridge/` → `libs/bridge/`, `examples/` → `examples/`.
   - Update `designers/layerthing-macos/project.yml` & `Makefile` to point resources at `../../libs/spices` and `../../libs/bridge`.
5. **Update workspace configs:** `pnpm-workspace.yaml`, `package.json`, `tsconfig.dotwork.json`, `server/serve.py` (`LENT`), and `scripts/check-walls.mjs` (Walls 1–14).
6. **Phase 0 Verification Gate:**
   - Tracked-source legacy-branding scan → **0 matches**.
   - `pnpm install && pnpm check:dotwork` → **PASS** (Walls 1–14, `tsc`, embed, all TS/JS tests, web build).
   - `node libs/bridge/states.test.js` → **PASS**.
   - `AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify` → **PASS** (unmodified macOS LayerThing baseline: 36 App test suites + Engine tests green!).

### Phase 1 — Build the Shared Rust Editor Core (`libs/rust/`)
1. Create `libs/rust/Cargo.toml` workspace with all 9 crates.
2. Build `dotwork-schema` (LayerThing + Dotwork formats, deterministic `.layerthing` formatter, unknown-key preservation, `LookValidator`, `upgrade_legacy_module_json`, `upgrade_project_json`) + port all schema & validator tests (`LookFileTests`, `BoardFileTests`, `GraphTests`, `LookValidatorTests`, `ExampleTests`).
3. Build `dotwork-eval` (exact `Dials` clamp/check/roll/FNV-1a seed, `StateMachine` + `StateRun` epoch+carry + natural springs `Smooth`/`Snappy`/`Bouncy`, `RenderPlan`, `LTDials` + WGSL uniform packing) + automated test verifying **100% of `libs/bridge/states.vectors.json`**.
4. Build `dotwork-shader` (`MetalSource::build` + `naga` WGSL → MSL & GLSL ES 300 compiler with `libs/spices/` & texture slots) + tests compiling every Metal look in `examples/` and every WGSL module in `libs/render-host/assets/modules/`.
5. Build `dotwork-studio` (`BoardSession`, `CanvasSession`, `EditOrigin`, held-dial deferral, undo/redo with `"<Action> by Claude"`, `ActivityLog` + `ActivityInverse`, variants/sweeps, unified 27+11 Command Catalog) + `dotwork-export` (Metal, Web, `render-bundle/v2`).
6. **Phase 1 Verification Gate:**
   - `cargo test --manifest-path libs/rust/Cargo.toml --workspace` → **PASS** (100% of `states.vectors.json`, all 5 `examples/` looks, all WGSL module compilations, all studio/activity/held-dial/undo tests).
   - `cargo clippy --manifest-path libs/rust/Cargo.toml --workspace --all-targets -- -D warnings` → **PASS**.

### Phase 2 — Wire Web Designer to `libs/rust/dotwork-wasm` & Reach LayerThing Parity
1. **Golden contract lock first:** Add parity tests in `libs/render-host/test/` exercising all 8 starter render modules (`currents-wgsl`, `tide-wgsl`, `screen-wgsl`, `layerthing-poster`, `omono-icon-wgsl`, `specks-wgsl`, `riso-print`, `layerthing-pop`), `WasmRenderStudio`, `WasmRenderPlayer`, and `WasmStudioProject`.
2. Implement `libs/rust/dotwork-wasm` + `scripts/build-rust-wasm.sh` (`wasm-pack build --target web` → `libs/render-host/wasm/pkg-studio/` and `pkg-reader/`).
3. Run `scripts/build-rust-wasm.sh` to replace the external prebuilt `.wasm` binaries with our in-repo Rust build.
4. **Web Designer LayerThing Feature Parity (via `libs/render-host` + `designers/dotwork-web/{app,ui}` + `server/`):**
   - Load/save `*.layerthing` multi-page boards, `look.json`, and `graph.json` directly through `dotwork-wasm` + `server/` local file watch.
   - Surface **Pages** above Canvases in the Left Sidebar (with thumbnails, status badges, and "New by Claude" markers).
   - Add **Node Graph view (`⌥⌘G`)** replacing the board in place (wired `graph.json` node cards with inline dials).
   - Add collapsible **Activity & Log Drawer (`⇧⌘Y`, `⌥⌘A`, `⌥⌘L`)** with `You` vs `Claude` attribution, `Revert` via `ActivityInverse`, and live `lt.log`/shader error stream.
   - Expose local control bridge (`server/` → WebSocket/HTTP) so `dotwork-cli` / MCP commands can also target a live Web Designer session identically to macOS LayerThing!
5. **Phase 2 Verification Gate:**
   - `scripts/build-rust-wasm.sh && pnpm check:dotwork` → **PASS**.
   - Live browser QA on `http://localhost:5185/` across `Currents`, `Tide`, `Omono`, `Riso`, `Pop`, `examples/examples.layerthing` (Pages, Graph view, Activity/Log drawer), and Brushwork (`Twin Orbs` + local packs if present): **0 console/page/HTTP errors**.

### Phase 3 — Build `dotwork-ffi`, `dotwork-cli` & `BridgeKit`
1. Implement `libs/rust/dotwork-ffi` (`dotwork_ffi.h`, panic-safe C-ABI, zero-copy `dotwork_canvas_pack_dials_f32x4`) + `scripts/build-rust-ffi.sh` generating `DotworkFFI.xcframework`.
2. Implement `libs/rust/dotwork-cli` (`call`, `commands`, `check`, `render`, `export`, `mcp`) with tests covering `CLITests`, `ControlServerTests`, `MCPServerTests`, `ExportTests`, and `RenderTests`.
3. Create `designers/layerthing-macos/BridgeKit/` wrapping `DotworkFFI.xcframework` into clean Swift 6 types and link it in `designers/layerthing-macos/project.yml`.
4. **Phase 3 Verification Gate:**
   - `scripts/build-rust-ffi.sh && cargo test --manifest-path libs/rust/Cargo.toml -p dotwork-ffi -p dotwork-cli` → **PASS**.
   - `BridgeKit` builds and passes Swift ↔ Rust FFI round-trip + zero-copy float4 packing tests.

### Phase 4 — Hollow Out `LayerThingEngine` & Wire Native macOS App to Dotwork Core
Execute one seam at a time; run `AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify` after EVERY sub-step:
1. **Step 4a (Formats & Validator):** Swap `Look`, `Board`, `Graph`, `LookValidator` to call `BridgeKit` → `dotwork-schema`.
2. **Step 4b (Dials, StateMachine & Shaders):** Swap `Dials`, `StateMachine`, `StateRun`, `MetalSource`, and `LTDials` uniform packing to `BridgeKit` → `dotwork-eval` + `dotwork-shader`. Upgrade `MetalCanvasHost` to support `.metal`, write-once `.wgsl` → MSL, and `MTLTexture` image/mask slots.
3. **Step 4c (Authoring State, Activity, Undo & Commands):** Swap `BoardModel`, `CanvasModel`, `Activity`, `UndoSteps`, and `AppCommandHandler` guts to `BridgeKit` → `dotwork-studio` (keeping Tim's AppKit/SwiftUI views, `FreezePolicy`, `MetalResampler`, `LookWatcher`, and `NSUndoManager` integration intact).
4. **Step 4d (CLI, Socket, MCP & Export):** Point `designers/layerthing-macos/.mcp.json`, `ControlServer`, and `Export` at `libs/rust/target/release/layerthing` (`dotwork-cli`) + `dotwork-export`. Remove the obsolete duplicated Swift files from `designers/layerthing-macos/Engine/`.
5. **Step 4e (Brushwork on macOS):**
   - Wire WebGL2 `BrushworkCanvas` bundle (`libs/particle-host` + `libs/particle-shapes` + `libs/bridge/layerthing.js`) for instant Brushwork book hosting in `WebCanvasHost`.
   - Wire native Apple Metal `dotwork-brushwork` via `dotwork-ffi` into `MetalCanvasHost`.
6. **Phase 4 Verification Gate:**
   - `AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify` → **PASS** (all 36 `App/Tests` suites green!).
   - Headless E2E smoke test on a temp copy of `examples/examples.layerthing` (`-LTHeadless YES -LTSocket /tmp/lt-dotwork/x.sock`): run `app.status`, `board.list`, `dials.set`, `dials.roll`, `states.get`, `inputs.trigger`, `canvas.screenshot`, and `look.check` via `dotwork-cli`; verify valid PNG output; kill PID & delete `/tmp/lt-dotwork/`.

### Phase 5 — Cross-Designer Parity & Unified CI Gate
1. Verify opening the **exact same assets** in BOTH **LayerThing macOS** and **Dotwork Web Designer**:
   - `examples/examples.layerthing` (`Pop`, `Specks`, `Tide`, `Screen`, `Poster`)
   - Dotwork WGSL Render Modules (`Currents`, `Tide`, `Screen`, `Omono`, `Specks`, `Riso`)
   - Brushwork books (`Twin Orbs` neutral starter + any local gitignored packs in `projects/`)
2. Add root `pnpm check:all` script chaining:
   1. `cargo test --manifest-path libs/rust/Cargo.toml --workspace`
   2. `pnpm check:dotwork` (Walls 1–14, `tsc`, embed build, all TS/JS tests, Web Designer build)
   3. `AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify` (macOS Xcode build + all 36 App tests)
3. Update root `README.md` with the new `libs/` + `designers/` map, Brushwork overview, toolchain setup, and `pnpm check:all`.

---

## 8. Feature Parity Matrix (Sign-Off Checklist for Astra)

Every row below MUST work identically on **both** designers through the shared Rust core (`libs/rust/`), differing only in native OS capabilities explicitly noted:

| Capability | Shared Rust Core (`libs/rust/`) | `designers/layerthing-macos/` | `designers/dotwork-web/` |
|---|---|---|---|
| **Multi-page Boards (`*.layerthing`)** | `dotwork-schema` + `dotwork-studio` (pages, per-page viewport, deterministic writer, unknown-key retention) | Native `NSDocument` + window tabs + 1s autosave + quiet viewport write | Local server file load/save + Pages switcher in Left Sidebar |
| **Infinite Multi-Canvas Board** | Canvas coordinates, `SizePreset` (all 13), move/resize/close/spawn | Core Animation `BoardView` + `FreezePolicy` (12 web cap / 3 wake / 5s linger) + 14 zoom steps (`2%..800%`) | `CanvasBoardLayer` infinite pan/zoom + WebGL2 shared context pool + 14 zoom steps |
| **Native Metal `.metal` Looks** | `dotwork-shader::metal_source` (`LTVertexOut`, `LTFrame`, `LTDials`, Spices, `#line`) | Native `MetalCanvasHost` + `MetalResampler` mipmap downsampling + GPU frame timer | Opens manifest/dials; renders WGSL/WebGL2/Web output (flags Metal-only output cleanly) |
| **Write-Once `.wgsl` Looks + Image/Mask Slots** | `dotwork-shader::wgsl_compiler` (`naga` → MSL + GLSL ES 300) | Native `MetalCanvasHost` (MSL + `MTLTexture` bindings + Core ML Vision cutout) | `libs/render-host` WebGL2 engine (GLSL ES 300 + `WebGLTexture` + `/api/render/cutout`) |
| **Web / HTML / React / URL Canvases** | `dotwork-schema` + `libs/bridge/layerthing.js` + `libs/spices/` | `WebCanvasHost` + `layerthing://` custom URL scheme + 640px CGImage freeze cover | Sandboxed Web canvas host serving `/_spices/` + `layerthing.js` |
| **Brushwork (Painterly & Living-Canvas Books)** | `dotwork-schema` (`BookDocument`) + `dotwork-eval` (cascade) + `dotwork-brushwork` (Metal) | WebGL2 `BrushworkCanvas` bundle in `WebCanvasHost` + native Metal `dotwork-brushwork` in `MetalCanvasHost` | `libs/particle-host` + `libs/particle-shapes` (Main & Worker hosts, KM pigment, impasto, backplates, 3D Thread, Fluid Wind/River) |
| **Dials, Sweet Spots, Locks, Roll & Sweeps** | `dotwork-eval::dials` (snap-before-clamp, base31 seeds, `sweet_only`/`explore15`/`full_range`) + `dotwork-studio` | AppKit `DialsViewController` (label scrub, sweet ticks, lock, roll, reset, variants/sweeps) | Right `Design` panel + floating `Explore` popover (same controls, roll modes, locks, variants/sweeps) |
| **States, Blends & Natural Spring Transitions** | `dotwork-eval::state_machine` (O(1) `StateRun`, `states.vectors.json` 100% parity) + `Smooth`/`Snappy`/`Bouncy` springs | States section in Dials pane + Transition controls + `CADisplayLink` ticks | `StatesSection` + floating `Transition` popover + 60fps `resolveBlendedPass` + RAF ticks |
| **Node Graph View (`⌥⌘G`)** | `dotwork-schema::graph` (`graph.json` + group fallback) + `graph.get` | `GraphPane` replacing board in place, inline editable dials + hover highlight | Web `GraphPane` replacing board in place, inline editable dials + hover highlight |
| **Activity & Log Drawer (`⇧⌘Y`, `⌥⌘A`, `⌥⌘L`)** | `dotwork-studio::activity` (500 cap, `0.5s` coalescing, `ActivityInverse` safe Revert) + 100-line canvas logs | `DrawerController` (`ActivityTable` + `BoardLogTable`) | Collapsible bottom `Activity` + `Log` drawer with one-click `Revert` |
| **Collaborative Human + AI Rules** | `EditOrigin::{Designer, Claude}`, held-dial deferral, `"<Action> by Claude"` undo, non-intrusive spawn | Wired to `NSUndoManager` + deferred indicator on held dial rows + "New" badge in sidebar | Wired to Studio undo stack + deferred indicator + "New" badge in sidebar |
| **Unified 27+11 Commands, CLI & MCP** | `dotwork-studio::catalog` + `dotwork-cli` (`call`, `commands`, `check`, `render`, `export`, `mcp`) | Native Unix socket (`control.sock` / `-LTSocket`) + `-LTHeadless YES` | Local `server/` command bridge so `dotwork-cli` / MCP drives Web Designer identically |
| **Live File Watching** | Hot-reload state preservation (clock kept on edit, restarted on explicit reload) | `LookWatcher` (`FSEvents`, 60ms debounce, ignores dotfiles & `*.layerthing`) | `server/` file watcher pushing SSE/WS reload events to Web Designer |
| **Validation (`look.check`)** | `dotwork-schema::validate` (all `CONTRACT.md` checks + unknown keys) | Warning banners in Dials pane (`exclamationmark.triangle.fill` / `xmark.octagon.fill`) + CLI | Warning banners in Design panel + CLI |
| **Export & Capture** | `dotwork-export` (Metal folder, Web folder, `render-bundle/v2`) + `dotwork-cli render` | Lossless `canvas.screenshot` PNG + `File ▸ Print…` + CLI export | Lossless PNG capture + standalone Embed / Web / Metal export download |

