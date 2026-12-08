# Multi-Target Live Preview & Warm Compiler Architecture (Draft v1)

> **North Star:** Paperclip (`.pc`) represents the pure declarative visual UI/scene with **zero logic attached** (100% selectable, inspectable, and editable in Design mode). When you enter **Preview**, you interact with **actual compiled, running target code** kept warm in the background — never a fake JS emulator pretending to be another platform.

---

## 1. Problem & Non-Goals

### The Real User Job
A designer, engineer, or AI collaborator authors pure visual interfaces, shaders, scenes, or games in `.pc` alongside real controller/app logic (`script(...)`, Swift/Kotlin view models, React controllers, game loops) and wants a **two-mode loop**:
1. **Design Mode:** Instant, calm, logic-free visual editing (click, hover, select, drag, resize, inspect, multiplayer comments/doodles) — guaranteed never to crash, steal keyboard shortcuts, or mutate app state.
2. **Preview Mode (`⌘P`):** Instant transition into **real running code** for the active canvas/component (or full app), keeping the compiler/runner warm in the background so switching to Preview feels immediate, and exiting (`Esc`) tears down runtime state cleanly back to Design.

### Explicit Non-Goals
- **No fake platform emulators:** Never write a JS re-implementation of SwiftUI, Jetpack Compose, GPUI, or Godot just to fake a Preview button.
- **No running user controllers inside Studio's own React/DOM tree:** Studio's chrome, hotkeys, React version, and CSS must never collide with user app code.
- **No compiler storms during drag/scrub:** 60fps canvas drags or slider scrubs must never spawn 60 background `swiftc`/`gradle`/`cargo` compiles.

---

## 2. Complete Platform Target × Emulator × Physical Device Matrix

| # | Platform Target | Repo Status | Pure Visual (`.pc`) | Controller / Logic | Inline Studio Preview | Emulators / Simulators Needed | Real Device / Companion Path |
|---|---|---|---|---|---|---|---|
| **Group A — Web & Hybrid UI** | | | | | | | |
| 1 | **`html` + Vanilla / Web Components** | Built (`paperclip-html`, `html-host`) | HTML + CSS + tokens + variants + slots | `script(target: "web")`, Web Components | Sandboxed `<iframe>` (server-bundled) | Browser responsive/touch/DPR emulation (no VM) | **QR / LAN / Tunnel Link** → real mobile Safari / Chrome (live WS reload) |
| 2 | **`html` + React / Next.js / Vite** | Built (`pc-react`, T37 packages) | Generated `Base<Comp>` + `.pc.css` | `script(target: "react")` HOC, npm deps, stores | Sandboxed `<iframe>` (Vite/Next/Webpack dev server or server shim) | Browser responsive/touch emulation | **QR / LAN / Tunnel Link** → real phone/tablet browser |
| 3 | **`html` + Vue / Svelte / Solid / Astro** | Planned emitters | Framework SFC + CSS | Framework `<script>` controller | Sandboxed `<iframe>` (framework dev server) | Browser responsive/touch emulation | **QR / LAN / Tunnel Link** → real phone/tablet browser |
| 4 | **Desktop Webview (Tauri / Electron)** | Built (`dotwork-desktop`) | Same as Web UI | Web controller + native IPC commands | Sandboxed `<iframe>` (IPC bridge/mock) or native pop-out | Real Tauri/Electron child process for native IPC | Real macOS / Windows / Linux binary |
| **Group B — Apple Native Ecosystem** | | | | | | | |
| 5 | **iOS / iPadOS (SwiftUI / UIKit)** | Built codegen (`paperclip-native`) | Swift 6 `View` + `#Preview` | Swift `@Observable` / ViewModel / SwiftData | Streamed Simulator or native preview surface | **Xcode iOS / iPadOS Simulator (`xcrun simctl`)** — local on macOS, or remote macOS host when Studio runs on Web/Linux | **1) "Dotwork Go" iOS Companion App (Expo Go style):** QR code loads live `.pc` layout + tokens + `DotworkPlayer` Metal + `JavaScriptCore` logic at 120Hz + haptics<br>**2) `xcrun devicectl` (USB/Wi-Fi):** deploys full custom Swift code to a real iPhone/iPad |
| 6 | **macOS Native (SwiftUI / AppKit)** | Built codegen (`paperclip-native`) | Swift 6 `View` + `#Preview` | Swift ViewModel + native macOS APIs | Streamed local macOS host surface (IOSurface / ScreenCaptureKit) or Tauri child `NSView` | **Local macOS Companion Runner** (or remote macOS host) | Pop-out real native macOS window on 2nd monitor |
| 7 | **visionOS / watchOS / tvOS (SwiftUI / RealityKit)** | Extension of `paperclip-native` | SwiftUI + RealityKit spatial nodes | Swift ViewModel / spatial controllers | Streamed Simulator surface | **Xcode visionOS / watchOS / tvOS Simulators (`xcrun simctl`)** | Companion App / `devicectl` deploy |
| **Group C — Android & Cross-Platform Mobile** | | | | | | | |
| 8 | **Android (Jetpack Compose)** | Built codegen (`paperclip-native`) | `@Composable` + `@Preview` | Kotlin ViewModel / StateFlow / Coroutines | Streamed Compose Desktop JVM (fast!) or Android Emulator (`scrcpy`/WebRTC) | **1) Compose Multiplatform Desktop JVM** (~150ms local preview, zero emulator boot)<br>**2) Android Emulator (`emulator` + `adb` + AVD)** | **1) "Dotwork Go" Android Companion App (Expo Go style):** QR code loads live `.pc` Compose layout + QuickJS + Vulkan/GLES3<br>**2) `adb install` (USB/Wi-Fi):** full custom Kotlin code |
| 9 | **React Native / Expo** | Future target | RN `<View>/<Text>` + StyleSheet/tokens | JS/TS hooks & native modules | `<iframe>` via **Expo Web** OR streamed iOS/Android Simulator via **Metro** | **iOS Simulator + Android Emulator** | **Expo Go / Dev Client** via QR code |
| 10 | **Flutter** | Future target | Dart `Widget` tree + ThemeData | Dart Riverpod/Bloc controllers | `<iframe>` via **Flutter Web** OR streamed macOS/iOS/Android runner | **Flutter Desktop / iOS Simulator / Android Emulator** | Flutter wireless hot-reload to physical device |
| **Group D — Native Desktop & Terminal** | | | | | | | |
| 11 | **Native Rust UI (GPUI, Slint, Iced, egui)** | Explored | Generated Rust view/style code | Rust entity/model + handlers | Streamed local native binary surface or pop-out window | **Local native runner binary** (or isolated Linux VM) | Native OS window on host machine |
| 12 | **Terminal UI (Ratatui, Ink, Bubble Tea)** | Future target | Box/flex/ANSI layout primitives | Rust/TS/Go terminal state machine | **Embedded PTY (`xterm.js` over WS)** | None — runs real compiled binary in a real PTY | SSH / local terminal pop-out |
| **Group E — GPU, Shaders, Custom & Game Engines** | | | | | | | |
| 13 | **`dotwork/skin` & `portable-gpu`** | Built (`naga`, `render-host`, `DotworkPlayer` Metal) | `.pc` params/variants + WGSL passes | Uniforms, springs, cues, drivers, `update()` | In-process WebGPU/WebGL2 OR `@dotwork/player` `<iframe>` + native Metal (`--diff`) | **macOS `dotwork-metal-preview`** (real Apple Metal) + mobile Simulators | **1) Mobile Web QR link** (WebGL2/WebGPU)<br>**2) "Dotwork Go" iOS/Android Companion** (real Metal/Vulkan + `JavaScriptCore`/QuickJS) |
| 14 | **`dotwork/brushwork`** | Built (`particle-shapes`, `particle-host`) | Entities, holds, painted backplates | `behavior.js` (`onTick`/`onEvent`) | In-process WebGL2 OR `@dotwork/player` `<iframe>` | `DotworkPlayer` Simulator | Mobile Web QR link OR "Dotwork Go" Companion |
| 15 | **Custom Web Engines (`custom/*`)** (2D games, Three.js 3D, Lottie/Rive `T36`, Maps, Audio) | Built (`defineWebEngine`, `pixel-platformer`) | Declarative scene graph (`Level`, `Mesh`, `Timeline`) | Separate scene controller (`script(...)`) | **Sandboxed `<iframe>`** running real engine + controller | Browser responsive/touch/gamepad emulation | **QR / LAN / Tunnel Link** → real phone browser |
| 16 | **External Game Engines (Godot, Bevy, Unity, Unreal)** | Future target | HUD/UI prefabs, scene placement, tuning tokens | GDScript / Bevy ECS / C# / Blueprints | Streamed external engine viewport (WebRTC/frame pipe) or pop-out native window | **Local engine runtime process** (or cloud GPU VM) | Engine's native mobile remote preview |
| 17 | **Static / Document / Email / Video** (Email HTML, PDF, OG PNG, MP4) | Partial (`dotwork-headless-render`) | Layout/frames/timeline | Fixture data | Rendered artifact frame (`<iframe>` email preview, PDF viewer, video player) | Email client CSS/dark-mode presets | Send test email / open PDF on phone |

---

## 3. All 7 Preview Delivery Modalities

1. **M1 — Inline Studio Preview (`⌘P`):** Single Preview viewport (`Fill | 16:9 | Desktop | Mobile | Runner Picker | ↺ Reset | Esc Edit`) backed by `iframe`, `in-process`, `stream`, `pty`, or honest `none`.
2. **M2 — Pop-Out / Second-Monitor Window (`Pop Out ↗`):** Live browser tab or real native OS window (macOS SwiftUI, `dotwork-metal-preview`, Compose Desktop, Godot) updating live alongside Studio.
3. **M3 — Zero-Install Phone Browser QR Code:** LAN or tunnel URL for mobile Safari/Chrome with WebSocket live reload.
4. **M4 — "Dotwork Go" Native Companion App (Expo Go Model — iOS & Android):** App Store Guideline 2.5.2 compliant shell combining `DotworkPlayer` (native 120Hz Metal / Vulkan + `JavaScriptCore` / QuickJS) + data-driven native SwiftUI / Jetpack Compose view interpreter. Custom compiled Swift/Kotlin native modules graduate cleanly to M5/M6 (just like Expo Dev Builds).
5. **M5 — Direct Native Device Deploy (`devicectl` / `adb`):** USB or Wi-Fi deploy of full custom Swift/Kotlin builds to physical hardware.
6. **M6 — Cloud / Remote Emulator or Isolated VM Stream:** Local microVM (`libkrun` / Lima) or remote Mac/Linux host streaming real surfaces over WebRTC/HTTP/WS into Studio.
7. **M7 — Shareable Live Review Link:** Read-only interactive URL/QR for teammates or stakeholders.

---

## 4. All 6 Warm-Compiler Tiers

1. **W1 — In-Process Incremental Reactors (`dotwork-serve`, 1–15ms):** `PcGraph` + `paperclip-html` + `oxc` + `naga`, fed by a unified file watcher observing `*.pc`, `code/*`, `engines/*`, and workspace packages (`T37`).
2. **W2 — Persistent External Dev-Server Graph (15–60ms HMR):** App-owned Vite / Webpack / Next / Metro / Astro server kept warm; `.pc` updates trigger native HMR preserving UI state.
3. **W3 — Pre-Warmed Native Host Shell + Leaf Hot-Swap (150–600ms):** Pre-linked SwiftPM / Gradle / Cargo preview host; edits recompile only the single leaf file (`swiftc -emit-library` dylib thunk, Compose Live Edit / JVM hot-swap, Rust dylib).
4. **W4 — Lazy Pre-Booted Warm Runner Pool (0ms on `⌘P`):** Pre-boot heavy runners/simulators lazily in the background when a project opens, with idle auto-sleep governance.
5. **W5 — Content-Addressed Persistent Artifact Cache (`ArtifactKey`):** Hash inputs (`.pc` + tokens + schema + controller + packages) so unchanged dependencies never recompile across restarts.
6. **W6 — Async Shadow Verification:** Background typecheck (`tsc` / `swiftc -typecheck` / `cargo check`) surfacing broken `.pc` ↔ controller bindings in Design mode without blocking edits.

---

## 5. Minimal Occam's-Razor Architecture (3 Orthogonals)

### Orthogonal 1 — Pure Visual Design Surface (`StageHost`)
- Already in `@dotwork/stage-protocol` (`StageHost` + `StageInteractionHost` + `EngineSelectionManipulator`).
- Zero user logic, zero keyboard hijack, universal selection/dragging/resizing → canonical `PcMutationOp[]`.

### Orthogonal 2 — Persistent Cached Preview Harness + Pluggable `PreviewRunner`
Every previewable canvas/component can have a persistent, cached preview workspace stored locally (`.dotwork/previews/<target>/<id>/` or committed in `.dotproj/previews/`):
- **Hot-swappable `.pc` leaf module:** Always compiled deterministically from `.pc` — never copied or rewritten by AI.
- **Thin Preview Harness:** Wraps the real compiled `.pc` component/page with stateful props, fixtures, providers, or prototype behavior:
  - *Automatic (0 AI)* when `.pc` defaults + attached `script(...)` or custom engine suffice.
  - *AI-Synthesized Once (cached as real editable code)* when stateful wiring, fixtures, providers, or prototype behavior is needed — then kept warm forever so `.pc` edits hot-swap instantly with zero AI latency!
- **Bundler- & Platform-Agnostic `[preview.<id>]` in `dotwork.toml`** (with zero-config defaults built into each target engine):
  ```toml
  [preview.app]
  label = "App Dev Server"
  command = "pnpm dev --port {port}"
  ready_url = "http://localhost:{port}"
  entry_url = "http://localhost:{port}/__dotwork-preview?entry={entry}&component={component}"
  transport = "iframe"     # iframe | in-process | stream | pty | qr | none
  qr = true
  ```
- **Default scope:** Preview renders **what is currently on the canvas** (single component in isolation, active page, or full app via the scope/runner switcher).
- **Safe untrusted execution:** Heavy/AI-generated toolchains (Linux/Android/Rust/Godot/TUI/Web) can run inside an isolated microVM (`libkrun`/Lima two-disk layout: resettable toolchain `system.img` + persistent cached preview `data.img`) exposed through a locked per-surface loopback `SurfaceRelay` (`127.0.0.1:0` + `HttpOnly` cookie), while Apple-only targets (`xcodebuild` / SwiftUI / iOS Simulator / Metal) run via explicit `Local Host` companion or Remote Mac.

### Orthogonal 3 — Warm Supervisor & 4-Message Control Bridge
- **Lifecycle:** `idle → warming → ready → error → sleeping` (debounced single-flight builds; never thrashes during 60fps drag).
- **Messages (`postMessage` / WS / direct):**
  - Studio → Runner: `preview:navigate`, `preview:reload`, `preview:reset`
  - Runner → Studio: `preview:ready`, `preview:error` (`file:line` + *"Fix with AI"*), `preview:exit`
- **Hard Invariants:**
  1. Design mode executes zero user controller logic.
  2. Preview always runs real compiled target code (or honestly disables with `none`).
  3. Exiting Preview guarantees 100% teardown of timers, audio, listeners, and runtime state without mutating `.pc`.
  4. Studio UI remains 100% target-agnostic (Wall 20).
