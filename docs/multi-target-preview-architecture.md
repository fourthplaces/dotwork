# Unified Compiled-Canvas & Multi-Target Architecture (v2)

> **Core Thesis:** Paperclip (`.pc`) defines a **typed visual interface** tagged with canonical `sourceId`s. Rather than maintaining two diverging renderers (a Design renderer and a separate Preview renderer), **the real compiled output *IS* the canvas** — running inside one isolated, warm target surface.
>
> **Edit vs. Interact** is simply toggling Studio's transparent `ToolsLayer` glass pane (and optional simulation clock pause) on top of that single live surface — with **Pure `.pc` Safe Mode** as the zero-trust and crash-recovery fallback.

---

## 1. The 3 Core Primitives (Occam's Razor)

> **`.pc` defines a typed Interface. A `Story` or `App` consumes it. A `Runner` turns a revision into a live Surface.**

### 1.1 Typed Interface (`.pc` Authoring Truth)
- `.pc` declares pure visual hierarchy, styles, tokens, props (with defaults), slots (with fallbacks), variants, and cross-target `<Mount>`s — **zero app/business controller logic inside `.pc`**.
- Every target compiler (`paperclip-html`, `paperclip-native`, `dotwork-paperclip`, `defineWebEngine`, `defineGpuEngine`) emits:
  1. A **typed interface** (props, events, slots, variants) enforced by the target's own compiler (`tsc`, `swiftc`, `kotlinc`, `rustc`).
  2. **`sourceId` provenance tags** on rendered elements (`data-pc-id` in HTML/React, `getNodeBounds` in `defineWebEngine`, debug geometry modifier in SwiftUI/Compose) so clicking any pixel on the live compiled surface resolves directly back to the exact `.pc` AST node.
- **Rename & Stale Semantics:**
  - Renaming a prop, slot, or variant inside Studio executes as **one atomic transaction** across `.pc`, the generated interface, and known Story callers.
  - External text edits that break an interface mark dependent Stories **`stale`** with the exact target compiler diagnostic (never silently passing `undefined` or silently overwriting user code; AI may propose a diff on request).

### 1.2 Entry (`Story` | `App`) — One-Way Consumption (`Entry → .pc`)
Entries are **normal, visible, committed source files** checked by the target compiler — never hidden rotting glue caches:
- **`Story(component, fixtures, providers)`** — Renders a single component or page in isolation:
  - *Zero-file default:* Any `.pc` file with no Story file renders its own exported components automatically using `.pc` defaults and slot fallbacks.
  - *Stateful Story / AI-authored harness:* When a component needs stateful callbacks (`onDismiss`), mock data, theme/router providers, live third-party leaves (`<GoogleMap />`), or prototype behavior (e.g., game physics), a human or AI writes a real Story/controller file conforming to the `.pc` interface.
- **`App(command, route)`** — Runs the project's full live application (configured in `dotwork.toml`, activated only after explicit folder trust bound to the command hash).

### 1.3 Runner & Two Surface Primitives (`Surface::Web` | `Surface::Native`)
A `Runner` implements four operations:
- `prepare(key)` — Warm/reuse the target's own incremental cache (never reinventing Nix/Bazel; delegates to `oxc`/`naga`, `.vite/`, `DerivedData`, Gradle daemon, Cargo `target/`).
- `start(entry)` — Boot the isolated runtime surface.
- `update(revision) → hot | restarted | failed` — Apply the latest `.pc` / code revision honestly reporting whether live state survived (`hot`), restarted (`restarted`), or failed (`failed`, keeping the last good frame labelled with its revision).
- `stop()` — **Kills the runtime surface cleanly while keeping compiler caches warm** (runtime lifetime and compiler-cache lifetime are strictly separate!).

Every platform target collapses into **2 Execution Classes** and **2 Surface Primitives**:
- **Execution Classes:**
  - **Dotwork-Owned (`html`, `dotwork/skin`, `dotwork/brushwork`, `custom/*` web):** `dotwork-serve` (`oxc`/`naga`/`DotworkPlayer`) owns compilation and runtime — guaranteed 5–25ms hot updates and 60fps parameter scrubbing.
  - **Host-Owned (Vite/Next/Webpack, Xcode/SwiftUI, Gradle/Compose, Cargo, Godot):** User's project toolchain owns dependencies, providers, assets, and incremental caches; Dotwork integrates through a thin adapter/plugin.
- **Surface Primitives:**
  - **`Surface::Web { originUrl, wsBridge }`:** Covers inline Studio canvas/preview (`<iframe>` on a distinct origin `<id>.localhost:<port>` for true cookie/storage/DOM isolation), browser pop-out tab, phone QR/HTTPS link, and PTY (`xterm.js`). *(QR is access to a URL, not a separate transport.)*
  - **`Surface::Native { handle, streamUrl? }`:** Covers local macOS/Desktop windows (`dotwork-metal-preview`, SwiftUI macOS), Xcode Simulator / Android Emulator, `devicectl` / `adb pair` physical device deploy, and remote streamed surfaces.

---

## 2. The 3-Speed Snappy Editing Ladder (Real-Time Feel Across Every Target)

To keep visual editing 60–120fps snappy even when editing real compiled output, edits route through **3 incremental speeds** based on what changed:

| Speed | Trigger | Target Latency | Mechanism |
| :--- | :--- | :--- | :--- |
| **L0 — Live Param / Token / Drag Scrub** | Dragging a slider, scrubbing a color token, moving/resizing a node on stage, toggling a variant | **0–2 ms (60fps)** | Stream `patchVars` / `patchArgs` / `patchTransform` directly over `CanvasBridge` into the running surface (CSS custom properties, GPU uniforms, in-memory node positions) with **zero recompilation during the gesture**. Commit canonical `PcMutationOp` on gesture end. |
| **L1 — Structural `.pc` Leaf Patch** | Adding/deleting/reordering elements on stage, editing text, changing layout/style rules | **5–25 ms** | Structural diff (`HtmlPatch[]`, `applyPayload` scene delta, or single-leaf HMR) hot-swaps **only the `.pc` leaf module** inside the live Story/App without restarting runtime state. |
| **L2 — Interface / Controller Rebuild** | Changing prop/slot/variant signatures or editing controller/Story code | **50 ms (Web `oxc`/Vite) · 0.5–3s (Native)** | Debounced, single-flight background compile (latest revision wins; in-flight stale builds cancelled immediately). Last good frame remains visible with its revision badge until the new build swaps in. |

**Why AI-generated Stories & Controllers stay snappy across every target:**
Every Story/controller follows one uniform shape:
1. Imports the compiled `.pc` view leaf (never duplicates/inlines `.pc` visual markup).
2. Holds ephemeral runtime state (modal open, game physics, form inputs) cleanly outside `.pc`.
3. Mounts inside the target's thin dev shim so L0 live token/param patches and L1 structural `.pc` edits apply immediately while state stays alive.

---

## 3. Unified Canvas Interaction (`Edit` vs. `Interact`) & Nested Renderers

- **Edit Mode (`ToolsLayer` ON):**
  - Transparent `ToolsLayer` overlays the live compiled surface, intercepting pointer/keyboard for hover outlines, click-to-select, resize/move handles, comments, and doodles.
  - Simulation clocks (`pixel-platformer`, animated timelines) pause by default (`setPaused(true)`, audio muted) while visual CSS/layout and optional ambient shaders remain live and inspectable.
  - **Live third-party visual components** (e.g., `<GoogleMap />`, charts, 3D viewers, `<Mount>` shaders) render genuinely on the canvas while `ToolsLayer` keeps clicking/dragging safe.
- **Interact Mode (`ToolsLayer` OFF):**
  - `ToolsLayer` lifts; pointer & keyboard flow directly to the real compiled app/game and simulation clocks unpause.
  - Because Edit and Interact share the **same** live surface, navigating 4 clicks deep into a checkout modal → flipping `Edit ON` → tweaking padding in `.pc` → flipping `Edit OFF` **preserves your exact live state**.
  - Studio also supports **docked side-by-side Interact view** and explicit **`Pause` / `Play` / `Reset ↺`** controls.
- **Nested Renderers (`<Mount>`):**
  - Single-click selects the `<Mount>` box in the outer layout; double-click drills into the nested scope breadcrumb (`GameScreen / World1_1`) handing `StageInteractionHost` + `selectionManipulator` to the inner engine.
  - In Interact mode, outer and inner targets compose as **one real target runtime tree** (e.g., HTML HUD over `<dotwork-canvas>` WebGL/2D canvas, or SwiftUI over `DotworkView` Apple Metal) — never brittle iframes-inside-iframes.

---

## 4. Hard Guardrails & Security Invariants

1. **Zero-Trust Folder Open:** Opening an untrusted repo executes **zero** external commands (`command = ...`, Vite config, Gradle, `build.rs`). It boots in **Pure `.pc` Safe Mode** until the user explicitly grants trust bound to the command hash.
2. **Pure `.pc` Safe Mode Crash Recovery:** If a Story, controller, or app fails to compile or crashes at runtime, Studio keeps the last good frame visible with diagnostics (`file:line` + *"Fix with AI"*) and offers a 1-click **Pure `.pc` Safe Mode** switch so a broken controller can **never** lock you out of designing.
3. **True Origin & Process Isolation:** Web surfaces serve from distinct origins (`<surfaceId>.localhost:<port>`, NOT shared `127.0.0.1:<port>` where cookies collide) with explicit `allow="..."` permissions; apps setting `X-Frame-Options` / OAuth fall back cleanly to pop-out rather than stripping security headers.
4. **Studio-Owned Exit & Bidirectional `CanvasBridge`:**
   - Never rely solely on `Esc` (which focused cross-origin iframes, games, modals, and terminals legitimately consume). Always provide a **Studio-owned Stop/Edit toggle + desktop native menu accelerator**.
   - Full bidirectional bridge messages (handshake + `sessionId` + `revision`):
     - Studio → Surface: `mount`, `patchVars` (L0), `patchModule` (L1), `setState` (variants/theme/viewport), `setPaused`, `reset`, `hitTest` / `getRects`
     - Surface → Studio: `ready`, `rectsUpdated`, `navigated`, `stateChanged`, `log(level, text)`, `error(diagnostic)`, `requestExit`
5. **Memory & Thermal Budget:** Never speculatively boot heavy native simulators (iOS Sim / Android AVD) on folder open. Warm lazily on activation, cap heavy runners (LRU eviction), and cancel superseded builds immediately.
6. **Honest Platform Claims:**
   - Companion phone apps ("Dotwork Go") run natively **only where `DotworkPlayer` is the real runtime** (`dotwork/skin`, `portable-gpu`, `dotwork/brushwork` + `behavior.js`).
   - Web targets preview on phones via mobile browser QR (using HTTPS/tunnel when WebGPU/secure-context APIs are needed).
   - Native SwiftUI / Jetpack Compose physical devices use Apple `xcrun devicectl` / Android `adb pair`.
   - Design-mode approximations of native targets (when no native runner is attached) are explicitly labelled as approximations with real-target snapshot comparison.

---

## 5. Build Order & 5 Hard Release Gates

### Phased Build Order
1. **Step 1 — Live Compiler Warmth & Typed Interface Hygiene:**
   - Extend `dotwork-server` `watch.rs` to watch `code/*` and `engines/*` alongside `*.pc` so `CodeBundlerReactor` & `CustomEngineReactor` stay genuinely warm on disk edits.
   - Unify `setMode` across `html-host`, `defineWebEngine`, and `defineGpuEngine`; surface typed interface rename/stale diagnostics.
2. **Step 2 — Unified Web `Story` & `App` Runner (`Surface::Web`):**
   - Distinct-origin `iframe` surface + bidirectional `CanvasBridge` (`rectsUpdated`, `patchVars`, `log`, `error`, `hot | restarted | failed`) + Studio-owned Stop/Edit/Pause/Reset controls + Pure `.pc` Safe Mode fallback.
   - Split `pixel-platformer` cleanly into pure visual `scene.pc`/`engine.ts` + separate controller; prove `interactive-map.pc` and `StatusToast.pc` end to end.
3. **Step 3 — Existing `DotworkPlayer` GPU/Brushwork Runner:**
   - 60fps `patchVars`/uniform scrubbing + mobile QR / `DotworkPlayer` parity.
4. **Step 4 — First Native Spike (macOS SwiftUI):**
   - Explicit-trust SwiftPM/Xcode runner with honest `restarted` updates first; measure before attempting leaf hot-swap.

### 5 Hard Gates (Must Pass Before Adding a 5th Target)
1. Renaming a prop/slot/variant never leaves a stale preview looking current.
2. Opening an untrusted folder executes **nothing**.
3. Switching back to Edit / Stop works reliably even with a hostile focused iframe or pointer lock.
4. A slow old build never overwrites a newer revision.
5. A 60-second continuous slider/canvas scrub keeps background builds bounded (no compile storms).

---

## Appendix — Platform Target Roadmap Reference

| Family | Targets | Surface | Warm Strategy | Phone / Device Path |
|---|---|---|---|---|
| **Web UI** | `html` (Vanilla, Web Components, React/Vite/Next, Vue/Svelte/Solid) | `Surface::Web` | `oxc` (`dotwork-serve`) or host Vite/Next HMR | Mobile browser QR (HTTPS/tunnel for WebGPU) |
| **GPU & Painterly** | `dotwork/skin`, `portable-gpu`, `dotwork/brushwork` | `Surface::Web` / `Surface::Native` (`dotwork-metal-preview`) | `naga` + `DotworkPlayer` (L0 60fps uniforms) | Mobile browser QR + `DotworkPlayer` native companion |
| **Custom Web Engines** | `custom/*` (2D/3D Canvas, Three.js, Lottie/Rive, Maps, Audio) | `Surface::Web` | `oxc` + `defineWebEngine` L0/L1 scene patches | Mobile browser QR |
| **Apple Native** | SwiftUI (macOS, iOS, iPadOS, visionOS) | `Surface::Native` | Persistent `DerivedData` + restart-on-change (measure hot-swap) | `xcrun simctl` / `xcrun devicectl` |
| **Android Native** | Jetpack Compose (Android; Compose Multiplatform Desktop as distinct target) | `Surface::Native` | Persistent Gradle daemon + AVD/`adb` | `adb pair` wireless device deploy |
| **Native Desktop / Game / TUI** | GPUI/Slint, Godot/Bevy, Ratatui/Ink | `Surface::Native` / `Surface::Web` (PTY) | Target's native incremental build cache | Host native window / PTY |
