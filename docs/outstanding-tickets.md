# Dotwork — Outstanding Engineering Tickets

Captured at commit `8756286` (T1–T7; T8–T13 added later for embedding, responsive mobile viewing, and native gRPC UI streaming of the live Studio in other hosts) (after shipping bidirectional AST ↔ Virtual DOM provenance, hardened single-parse live streaming, 22-op cross-file `graph_mutate` + `doc_diff` + 8-invariant fuzz suite, and unified gRPC / WebSocket / MCP / `dispatch_command` transport).

---

## T1 — Studio UI Wiring for Cross-File Refactoring & `RefactorSuggestion` Toasts
**Priority:** P0  
**Scope:** `libs/studio`, `libs/ui`

### Goal
Connect the already-shipped `SessionClient.refactorPc` (`pc.refactor`) and `refactorSuggestions` responses to Studio UI flows so designers get safe, impact-previewed cross-file refactors without touching raw `.pc` code.

### Requirements
- **Pages panel (`renameFile` / `deleteFile`):**
  - Inline rename triggers dry-run `refactorPc({ op: 'renameFile', ... }, { dryRun: true })`, shows affected import count, and commits atomically on confirm.
  - Delete opens a compact policy picker (`RefuseIfUsed`, `DetachAndInline`, `LeaveBrokenRef`, `CascadeDelete`) populated from dry-run `impact.sites`.
- **Components / Tokens / Props / Slots rename & delete:**
  - Trigger `renameComponent`, `deleteComponent`, `renameToken`, `deleteToken`, `renameProp`, `renameSlot`, `renameVariant`, `renameMixin` through `SessionClient.refactorPc` with dry-run impact counts and 1-step `Cmd+Z` (`undo.actor`) rollback.
- **Raw-edit / AI `RefactorSuggestion` quick-fix toast:**
  - Whenever a raw `.pc` save or AI stream commit returns non-empty `refactorSuggestions`, display a non-blocking Studio toast (e.g., *"Renamed `Badge` → `Pill` — update 3 references across 2 files?"*) with a 1-click **Apply Refactor** button.

---

## T2 — Wire `pc-lsp` & VS Code Extension to gRPC `StreamPc` and `RefactorPc`
**Priority:** P0  
**Scope:** `libs/rust/paperclip-lsp` (or `pc-lsp`), VS Code extension, `libs/rust/dotwork-server`

### Goal
Close the loop between external code editors and the live Dotwork Studio canvas using the newly added gRPC RPCs in `libs/rust/dotwork-server/proto/dotwork_session.proto`.

### Requirements
- Connect the editor extension to `DotworkSessionService.StreamPc` (bidirectional HTTP/2 gRPC stream) on `didChange` for `.pc` buffers so keystrokes patch the live Shadow DOM canvas sub-millisecond with zero disk churn, committing on save and auto-aborting on buffer close.
- Back LSP `textDocument/rename` and `workspace/willRenameFiles` with `DotworkSessionService.RefactorPc` (dry-run validation + atomic multi-file commit) so IDE refactors and Studio refactors share one AST engine.

---

## T3 — Wire `watch.rs` Disk Watcher to `SessionStore::ingest_external_pc_change`
**Priority:** P1  
**Scope:** `libs/rust/dotwork-server/src/watch.rs`, `libs/rust/dotwork-server/src/sessions.rs`

### Goal
Route external filesystem changes to `.pc` files (e.g. `git checkout`, external editors saving directly to disk) through `SessionStore::ingest_external_pc_change`.

### Requirements
- Replace any raw disk reload path for `.pc` files in `watch.rs` with `ingest_external_pc_change` so SHA-256 self-echo suppression prevents feedback loops when Studio writes to disk.
- Emit `refactorSuggestions` over the session event stream (`SubscribeEvents` / WebSocket) when an external disk edit renames or removes a referenced symbol.

---

## T4 — 60fps Canvas Feel Pass (Design-Tool Architecture Takeaways)
**Priority:** P1  
**Scope:** `libs/studio`, `libs/html-host`, `libs/stage-protocol`

### Goal
Adopt the highest-leverage interaction primitives identified from analyzing 17 open-source design tools (`webstudio`, `tldraw`, `utopia`, `onlook`, `penpot`, `grida`).

### Requirements
- **Ephemeral CSS-var style scrubbing:** during continuous drags (spacing, radius, color, size), update ephemeral CSS custom properties / inline overrides at 60fps with zero AST round-trips, committing a single `pc.mutate` on `pointerup`.
- **Empty-box inflation on drag:** temporarily give empty container elements a visible minimum drop-zone padding/outline while dragging a component or layer into the canvas.
- **Declarative `StateNode` tool statechart:** consolidate pointer interaction modes (`idle`, `selecting`, `dragging`, `resizing`, `marquee`, `panning`, `textEditing`) into a single typed state machine so gesture transitions never conflict.

---

## T5 — Complete Studio UI Self-Hosting & Collapsible Panel Consistency
**Priority:** P1  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/`, `libs/ui/src/views/`, `libs/studio`

### Goal
Ensure every Studio sidebar and inspector panel uses one consistent, Paperclip-authored collapsible panel shell.

### Requirements
- Move the `Pages` panel component into Paperclip (`.pc`) alongside `Layers` and `Components` so all left-sidebar sections share identical collapsible headers, spacing tokens, and hover/active states.
- Audit right-sidebar inspector sections (`PcPropertiesPanel`, layout, tokens, variants, `Used by`) so every section uses the same collapsible panel header primitive.

---

## T6 — Graph Refactoring Edge-Case & Deep-Hierarchy Hardening
**Priority:** P2  
**Scope:** `libs/rust/paperclip/src/graph_mutate.rs`, `libs/rust/paperclip/tests/graph_fuzz.rs`

### Goal
Expand fuzzing and static guarantees for complex multi-hop component hierarchies.

### Requirements
- Add fuzz generators for 3+ hop nested component wrapper chains with chained `override a.b.c` paths and cross-file `MoveComponent` + `DeleteComponent(DetachAndInline)` sequences.
- Add an invariant test verifying that `MoveComponent` automatically prunes now-unused imports in the source file and preserves visibility (`public`) when callers remain in the source file.
- Add `pc-react` / codegen impact warnings when `external_api_impacts` flags a renamed `public` component or prop consumed by generated TypeScript files.

---

## T7 — `.dotproj` Fixture Runtime-State Hygiene
**Priority:** P2  
**Scope:** `.gitignore`, `designers/dotwork-desktop`, `libs/rust/dotwork-server/src/dotproj.rs`

### Goal
Prevent opening repo fixture projects (like `libs/ui/src/studio-ui.dotproj`) in Dotwork Desktop from leaving noisy untracked runtime files in `git status`.

### Requirements
- Either add `.dotproj` runtime subdirectories (`conversations/`, `room/`, `preview.png`) to `.gitignore` or store ephemeral session state for repo fixtures outside the `.dotproj` source folder, and avoid mutating `project.json` `active` flags on read-only preview switches unless explicitly saved.

---

## T8 — Open a Live Session Studio in a Plain Browser Page
**Priority:** P0  
**Scope:** `designers/dotwork-desktop` (or a new thin host under `designers/`), `libs/studio`

### Goal
Let any host that shows a local web page (a browser tab, a native web view in another app) open the session-backed Studio, so an agent driving `dotwork-server` over MCP and a person editing in the page work on the same live session.

### Background
`<DotworkStudio sessionId endpoint />` is only mounted by the Tauri desktop shell (`designers/dotwork-desktop/src/App.tsx`), which opens sessions through Tauri `invoke` calls. Outside Tauri the gallery is inert, and the Web Designer (`designers/dotwork-web`) mounts the older board App, not the session Studio. So there is no URL that shows a given project's live session.

### Requirements
- A page served by the existing dev/build setup that reads its target from the query string:
  - `?open=<absolute path to .dotproj / .dotwork / skin folder>` → `POST /api/dotwork/sessions { sourcePath }` (or reuse the session already open for that path), then mounts the Studio on it.
  - `?session=<id>` → mounts the Studio on an already-open session.
  - `&layout=slim|full` (default `slim`) and `&server=<http base>` (default `http://127.0.0.1:8651`).
- No gallery, tabs or native menus on this page: one session, one Studio.
- The page keeps its Studio WebSocket attached while hidden or small, so `session_observe` / `session_snapshot` captures keep working.
- Host-agnostic: nothing in the page names or special-cases a particular embedding host (Wall 16 spirit).

### Done when
With `dotwork-serve --port 8651` running, opening `…/?open=/path/to/project.dotproj&layout=slim` shows the Studio; an MCP client calling `session_mutate` on that session changes the page live, and `session_observe` returns an image matching the page.

---

## T9 — One Stable Server Address for Agents and Views
**Priority:** P1  
**Scope:** `libs/rust/dotwork-server/src/embedded.rs`, `designers/dotwork-desktop/src-tauri`, `libs/rust/dotwork-cli`

### Goal
An MCP client configured once (`dotwork mcp --url http://127.0.0.1:8651/mcp`) should reach the same session store the person is looking at, whether that is `dotwork-serve` or the desktop app.

### Background
`EmbeddedSessionServer::spawn_loopback` binds `127.0.0.1:0`, so the desktop app's HTTP/MCP address changes on every launch and is only visible in a Gallery tooltip. `dotwork-serve` and the desktop app are separate session stores, so an agent pointed at one cannot see sessions opened in the other.

### Requirements
- `DOTWORK_SERVER_PORT` (and a desktop setting) makes the embedded server bind that port; when the port is already served by a healthy `dotwork-serve`, the desktop app uses it as its backend instead of starting a second store.
- `GET /api/dotwork/health` reports the address and whether it is the desktop's embedded store or standalone, so a launcher can check before starting another.

### Done when
With the port set, the desktop app and an MCP client list the same sessions in `sessions_list`, across a desktop restart.

---

## T10 — `session_open` MCP Tool
**Priority:** P2  
**Scope:** `libs/rust/dotwork-server/src/mcp.rs`

### Goal
Let an agent open a project by path itself, instead of only selecting sessions someone else opened.

### Background
MCP has `sessions_list`, `session_select` and `project_create_from_attachments`, but opening an existing `.dotproj` / `.dotwork` / skin folder is only possible over HTTP (`POST /api/dotwork/sessions { sourcePath }`).

### Requirements
- `session_open { path, title? }` → opens through the same store and access roots as the HTTP route (refused outside the roots), returns `{ sessionId, endpoint, studioUrl }` where `studioUrl` is T8's page for that session.
- Reopening an already-open path returns the existing session instead of a second one.

### Done when
An MCP client can go from a project path to a live session and its Studio URL in one call.

---

## T11 — Streamable-HTTP MCP Compliance for Notifications
**Priority:** P2  
**Scope:** `libs/rust/dotwork-server/src/session_routes.rs` (`mcp_rpc`), `libs/rust/dotwork-server/src/mcp.rs`

### Goal
Let MCP clients that connect straight to `POST /mcp` (not through `dotwork mcp` stdio) work without quirks.

### Background
`mcp_rpc` answers every request with a JSON-RPC body, including `notifications/initialized`, which gets `{ id: null, result: {} }`. The streamable-HTTP transport expects `202 Accepted` with no body for notifications and responses. Some clients reject the extra body.

### Requirements
- Requests without an `id` (notifications) get `202` and no body.
- Optional client identity: take the presence name from the MCP `initialize` `clientInfo.name` instead of a per-call `clientName` argument, so agents show up by name in presence and activity.

### Done when
A client configured with `{ "type": "http", "url": "http://127.0.0.1:8651/mcp" }` lists and calls tools with no errors in its log.

---

## T12 — Responsive & Mobile-Ready Embedded Studio (Touch Canvas + Bottom-Sheet Inspector)
**Priority:** P1  
**Scope:** `libs/studio`, `libs/ui`, `designers/dotwork-desktop` (single-session embed page from T8)

### Goal
Make the live session Studio automatically adapt to mobile viewports (iOS/iPadOS `WKWebView` over remote Tailscale/proxy connections) and narrow embedded panes on desktop, so designers and engineers can inspect, select elements, scrub dials, and co-edit live alongside an AI agent from a phone or compact split pane with zero forked mobile codebase.

### Background & Rationale
With T8–T11 shipped, Dotwork Studio runs as a single-session web page inside embedding hosts (e.g., an orchestration host on macOS or a companion app on iPhone/iPad connecting remotely to a home Mac mini's `dotwork-server` over Tailscale). Today Studio assumes a wide desktop viewport with fixed sidebars and mouse/trackpad hover interactions:
- On an iPhone screen (or a narrow side-pane tile on desktop), fixed left/right sidebars crowd out the canvas completely.
- Touch devices need direct 1-finger pan, 2-finger pinch-zoom, and tap-to-select (so tapping a component on iPhone immediately pushes selection context to the host chat for voice-dictated edits like *"tighten this card's spacing"*).
- Driving this purely from standard responsive breakpoints + pointer capability (`max-width` / container queries + `pointer: coarse`), with an optional explicit `&viewport=mobile|compact` override, keeps Studio 100% host-agnostic (Wall 16) and fixes narrow desktop tiles and mobile phones with one shared layout.

### Requirements
- **Automatic responsive mode (plus optional query override):**
  - Detect compact/mobile layout via viewport width (`<= 768px`, or container width) and touch input (`pointer: coarse`), with optional `&viewport=mobile|desktop` override on the T8 Studio URL.
  - Keep chat hidden when embedded (`?embed=...` / `layout=slim`) so the host app owns chat and voice input.
- **Full-bleed touch canvas:**
  - Dedicate 100% of the viewport to the live canvas by default on mobile/compact widths.
  - Support native-feeling touch gestures inside the canvas statechart (T4): 1-finger pan (or drag on selected element), 2-finger pinch-to-zoom, tap-to-select element (syncing live selection to `SessionStore` and any host context bridge), and double-tap to zoom-to-fit.
  - Keep safe-area insets (`env(safe-area-inset-*)`) respected on iOS notched/Dynamic Island screens.
- **Collapsible bottom-sheet Inspector / Dials & Layers:**
  - Replace the fixed left/right desktop sidebars in mobile/compact mode with a sleek draggable bottom sheet (peek / half / expanded) toggled by a compact floating pill (or when inspecting a selected element).
  - Touch-friendly hit targets (`>= 44px`) for dials, token swatches, lock toggles, and staging proposal Accept/Reject buttons so co-editing works comfortably with a thumb.
- **Remote / proxy compatibility:**
  - Resolve API and WebSocket URLs cleanly from relative paths (or `&server=` base) so the Studio works identically whether loaded from `http://127.0.0.1:8651` locally or through an authenticated HTTPS reverse proxy over Tailscale (e.g., `https://mac-mini.tailnet/proxy/surfaces/{id}/...`), without hardcoding `127.0.0.1` or `ws://`.
  - Keep the WebSocket attached and `session_observe` frame capture working cleanly under iOS `WKWebView` background/foreground transitions (auto-reconnect on resume).

### Done when
Opening the T8 single-session Studio URL on an iOS Simulator / physical iPhone (over Tailscale HTTPS proxy) and in a narrow `390px` desktop pane both render a full-bleed touch canvas with a collapsible bottom-sheet Inspector; tapping an element selects it and lets an MCP agent mutate it live on screen at 60fps; and desktop wide viewports remain unchanged.

---

## T13 — Explore Embeddable Native SwiftUI/Metal Studio Surface Over gRPC (No WebView / No Video) `[experiment]`
**Priority:** P2 (Experiment)  
**Scope:** `libs/swift`, `libs/rust/dotwork-player-ffi`, `libs/rust/dotwork-server` (`proto/dotwork_session.proto`)

### Goal
Explore packaging Dotwork's live session renderer and gRPC client (`DotworkSessionService`) as a clean, host-agnostic Swift Package so macOS and iOS apps can embed a live, directly-editable Dotwork surface natively in SwiftUI/Metal over Tailscale — piping structured UI state over the wire instead of a video stream or `WKWebView`.

### Background & Rationale
`dotwork-server` already streams live session state, AST diffs, and commands over HTTP/2 gRPC (`DotworkSessionService`), and Dotwork already maintains `libs/swift` and `dotwork-player-ffi`. While T8 + T12 deliver a responsive web Studio inside `WKWebView` right away, a native SwiftUI/Metal embed unlocks:
- Vector-crisp rendering and true 120 Hz ProMotion touch gestures on iPhone/iPad with lower memory overhead than mounting multiple `WKWebView` instances.
- Tiny WAN/cellular bandwidth (kilobytes of protobuf session/AST deltas instead of megabits of compressed video or VNC).
- Clean host-agnostic embedding (Wall 16): any SwiftUI host simply instantiates `DotworkSessionView(endpoint:sessionId:token:)` with zero Dotwork domain code in the host.

### Requirements (Exploratory Spike)
- Evaluate exposing a minimal `DotworkEmbedKit` Swift Package wrapping the gRPC `DotworkSessionService` client + `dotwork-player-ffi` renderer for both macOS and iOS targets.
- Verify bidirectional live co-editing over Tailscale: native touch selection + dial scrubbing sending commands over gRPC while an MCP agent mutates the same session on the host `dotwork-server`.
- Compare latency, memory footprint, Paperclip HTML/DOM fidelity (deciding what stays Web-rendered vs. Metal/native-rendered), and cellular bandwidth against the T8/T12 `WKWebView` baseline before committing to full parity.

### Done when
A prototype SwiftUI iOS/macOS view connects to a remote `dotwork-server` over Tailscale via gRPC, renders a live Dotwork session natively with zero VNC/video, syncs live selection & agent mutations in real time, and produces a clear go/no-go memo comparing native gRPC vs. T12 `WKWebView`.

---

## T14 — Paperclip Gaps Found Converting Real HTML Designs (Fonts, Pseudo-Elements, SVG `text`, CSS Values)
**Priority:** P1  
**Scope:** `libs/rust/paperclip` (parser, `pc-spec`), `libs/rust/paperclip-html`, `designers/dotwork-desktop` (embed Studio)

### Goal
Let a designer's static HTML/CSS mockup round-trip through Paperclip (`.pc` → `paperclip-html` → browser) with nothing lost and no workarounds in the converter.

### Background
The 23 Mothership macOS app mockups were converted from HTML to `.pc` (`fourthplaces/mothership` `design/mothership.dotproj`, converter and `compare.sh` in `design/tools/`) and compiled back with `paperclip-html` (`cargo run -p paperclip-html --example pc_preview`). After the preview-emitter fixes in `48071ab` (no stray whitespace, void elements written once), 16 boards are pixel-identical and the rest are within 0.13% of pixels. What remains are gaps in the language itself, worked around in the converter today:

1. **Web fonts can't be declared.** *(Done)* `public font Name { src|url, weight, style, display }`, `dotwork.toml`/`.dotproj` `fonts` + `assets` + `targets`, `AssetResolver`, and Shadow DOM `document.head` font mounting are now implemented in `paperclip`, `paperclip-html`, `dotwork-server`, and `@dotwork/html-host`.
2. **No element-level pseudo-elements.** *(Done)* Element-local `style "::placeholder"` / `style ":hover"` (strict zero-cascade allowlist) and element-bound trigger pseudo-elements are now implemented in `paperclip` and `paperclip-html`.
3. **SVG `<text>` is unreachable.** `text` is a keyword, so `text(x: "4", y: "8") { ... }` fails to parse ("unexpected character `(`"). Chart labels become absolutely positioned HTML spans over the SVG instead.
4. **Ordinary CSS values are rejected:** `/` inside a value (`font: 600 12.5px/1.4 Manrope`, `aspect-ratio: 860 / 230`, `grid-area: 1 / 3`), and leading-dot decimals (`rgba(0,0,0,.25)`, `letter-spacing: .06em`). The converter expands the font shorthand, computes aspect ratios and adds the zeros.
5. **The embed Studio shows an empty canvas for HTML-target projects.** In headless Chromium, `/studio/?session=<id>` on the opened `mothership.dotproj`, and on `libs/ui/src/studio-ui.dotproj` (which reports "5 err · 1 warn"), loads the workspace (all docs listed by `dotwork_workspace_docs`) but draws no artboards. Not checked in a headed browser.

### Requirements
- [x] A portable font declaration (e.g. `public font manrope { src: "https://fonts.googleapis.com/css2?family=Manrope:wght@400;600;700" }`, or `@font-face` fields) that `paperclip-html` emits as a `<link>`/`@font-face` in previews and React output, and that the native targets can map to bundled fonts.
- [x] Element-scoped state and pseudo-element styles, e.g. `style "::placeholder" { color: ... }` or `style variant hovered` on any named descendant, lowered to `.el::placeholder` / `.el:hover`.
- [ ] A way to write the SVG `text` element (an escape such as `` `text`(x: ...) `` or `svg.text`), without changing what `text "..."` means.
- [ ] Parse `/` in CSS values and `.5`-style numbers as CSS does; keep them verbatim in the lowered CSS.
- [ ] Find why the embed Studio draws nothing for these sessions, and fix it or document what a project needs to show its artboards.

### Done when
The Mothership converter drops its workarounds for items 1–4, `design/tools/compare.sh` still reports every board within 0.15% with fonts loaded by the `.pc` files themselves, and `mothership.dotproj` shows its 23 artboards in the embed Studio.

---

## T15 — Explore Paperclip Native iOS/SwiftUI App Portal & `JavaScriptCore` Runtime `[experiment]`
**Priority:** P3 (Experiment)  
**Scope:** `libs/rust/paperclip`, `libs/rust/paperclip-engine`, `libs/swift`

### Goal
Explore a native SwiftUI target for Paperclip (`paperclip-swiftui` / `target apple/ui`) paired with a lightweight iOS/macOS Swift "Portal" renderer — letting you prototype and run personal, quasi-native iOS apps directly on your phone (and preview them natively inside a macOS host), backed by your own JS/TS logic and data on your machine or on-device via `JavaScriptCore`.

### Background & Rationale
Paperclip's `.pc` AST (`libs/rust/paperclip`) is already target-agnostic, `paperclip-engine` already streams incremental UI diffs over WebSocket/gRPC, and `libs/swift` already ships an iOS/macOS Metal runtime (`DotworkPlayerFFI.xcframework`). Extending that pipeline to a native SwiftUI UI target creates a "portal into a remote environment" for personal software:
- **Zero Xcode rebuilds to prototype native iOS apps:** an agent or designer edits `.pc` screens + a pure JS/TS state machine (e.g. `@fourthplaces/machine`) and sees real SwiftUI/UIKit views (native scroll inertia, keyboard, haptics, SF Symbols, sheets, NavigationStack, and embedded 120 Hz `DotworkView` Metal canvases) update live on an iPhone in `<50 ms`.
- **Two seamless execution modes over one IR:**
  1. **Remote Portal Mode:** JS/TS backend and personal data stay on your Mac/home server; the iPhone is a pure native glass client connected over LAN/Tailscale.
  2. **On-Device Mode (`JavaScriptCore`):** uses Apple's built-in `JSContext` (0 MB binary overhead) to execute the JS state machine locally for 0 ms gestures, offline use, and local SQLite with optional sync back to your server.
- **Graduation path:** the same target compiler can later emit clean `.swift` SwiftUI source files (`pc-swift`, mirroring `pc-react`) if a prototype ever becomes a standalone binary.

### Requirements (Exploratory Spike — Defer Until Core Experience Is Solid)
- Define a clean, non-CSS native UI vocabulary (`VStack`, `HStack`, `ZStack`, `ScrollView`, `List`, `Text`, `TextField`, `Button`, `Toggle`, `Image`, `Symbol`, `Sheet`, `NavStack`, `TabBar`, `DotworkMetal`) sharing `tokens.pc`, `font`, `variant`, and `transition`.
- Build a concrete `@ViewBuilder` `enum` SwiftUI renderer keyed by Paperclip's deterministic `virtId` / `source_id` (no `AnyView` wrappers so SwiftUI identity, focus, scroll state, and spring animations stay native).
- Expose a minimal native capability bridge to JS (`haptic`, `storage`, `notify`, `share`, `rpc`) while keeping the Portal 100% host-agnostic.
- Keep Designer authoring chrome in Studio web (T8/T12) and limit native SwiftUI to the rendered app stage/portal to avoid maintaining two full Designer UIs.

### Done when
A small vertical slice (~12 native primitives + `tokens.pc`) compiles a `.pc` screen to native IR, renders live as real SwiftUI on both macOS and a physical iPhone connected to a local/Tailscale `dotwork-server` session, handles tap/input events via JS (remote or `JavaScriptCore`), and documents whether it merits graduating from experiment to roadmap.

---

## T16 — Unified Right-Panel "Lego-Block" Inspector & Paperclip Control Kit
**Priority:** P1  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/`, `libs/ui/src/views/panels/`, `libs/stage-protocol`, `libs/rust/paperclip/src/infer.rs`, `libs/studio/src/session/pcInspector.ts`, `libs/particle-host`, `libs/html-host`  
**Design Doc:** [docs/right-panel-lego-inspector-plan.md](./right-panel-lego-inspector-plan.md)

### Goal
Dress up and unify Dotwork Studio's right-hand Design Inspector across all engines (Brushwork/Particle, Render-Module/Shaders, and HTML/Paperclip) using self-hosted Paperclip Lego-block controls (`inspector-controls.pc`), expanded platform-agnostic control primitives (`number`, `vec2`, `quad`, `angle`, `declList`), and Paperclip docco annotations (`@control`, `@section`, `@row`).

### Done when
All 4 slices in [docs/right-panel-lego-inspector-plan.md](./right-panel-lego-inspector-plan.md) land: legacy `.dw-insp-*` CSS is replaced by `inspector-controls.pc` (Dark/Light/Compact parity), `.pc` props honor `@control`/`@section`/`@row` + `range`, Brushwork/Render-Module use paired Lego rows (`vec2`/`angle`), and HTML elements render editable typed Layout/Spacing/Typography/Fill/Props sections instead of raw text boxes.

---

## T17 — Drag & Move Artboard Frames on the Canvas *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/ui/src/views/stage/ToolsLayer.tsx`, `libs/studio/src/containers/Stage.tsx`, `libs/studio/src/DotworkStudio.tsx`, `libs/rust/paperclip/src/mutate.rs`

### Goal
Let designers drag artboard frames freely around the infinite canvas (by their frame header or frame body) and persist updated `@frame(x, y, width, height)` doc-comment coordinates cleanly back into the `.pc` source with undo support.

### Done when
- [x] Dragging any artboard frame header smoothly repositions the frame with a live ghost outline & `(x, y)` readout at 60 fps and commits updated `@frame(...)` coordinates on mouse-up via a single undoable `setFrameBounds` AST mutation.

---

## T18 — Unified Paperclip Designer Evaluator (`InspectorTree`) & Direct Slot Selection
**Priority:** P1 · **Size:** L  
**Scope:** `libs/rust/paperclip/src/designer.rs`, `libs/rust/paperclip-html`, `libs/html-host`, `libs/rust/dotwork-server`, `libs/studio/src/session/`  
**Design Doc & Pressure Test:** [docs/designer-evaluator-architecture.md](./designer-evaluator-architecture.md)

### Goal
Replace the 3 disconnected projections (`tree.rs`, `paperclip-html`, `pcInspector.ts`) with a unified Two-Tier Rust Designer Evaluator (`DesignerTree` + on-demand `inspect_node(virt_id)`) keyed by one universal `virt_id`, so slots show what is actually rendered inside them (filled vs. fallback vs. empty), phantom slots never leak from fallbacks, slots are directly selectable on canvas & in Layers, and Styles/Props/Diagnostics stay 100% in sync with the AST.

### Done when
Both slices in [docs/designer-evaluator-architecture.md](./designer-evaluator-architecture.md) land: zero phantom slots, fallback slot contents visible & read-only with 1-click override, slot union rects working safely across normal HTML + `<select>`/`<svg>`, direct slot selection on canvas & in Layers with zero ID collisions, and on-demand `inspect_node(virt_id)` powering the Right Panel.

---

## T19 — Delete Selected Canvas Item (`Delete` / `Backspace`) *(Landed)*
**Priority:** P1 · **Size:** S *(Quick Win)*  
**Scope:** `libs/studio/src/domains/window/engine.ts`, `libs/studio/src/DotworkStudio.tsx`, `libs/rust/paperclip/src/mutate.rs`

### Goal
Select any element, component instance, or artboard frame on the canvas and press `Delete` or `Backspace` (when not typing in an input) to remove it immediately via an undoable AST mutation.

### Done when
- [x] Fixed `windowEngine` prematurely clearing `selection.entityId` via Brushwork's `ui/entityDeleted` before `bindStudioKeymap` ran `deleteSelectedPcNode()`, so `Delete`/`Backspace` on any selected Paperclip element or frame removes it immediately with full `⌘Z` undo.

---

## T20 — Direct-Manipulation Canvas Controls for Moving & Reordering Elements
**Priority:** P3 · **Size:** XL  
**Scope:** `libs/html-host`, `libs/ui/src/views/stage/ToolsLayer.tsx`, `libs/studio/src/containers/Stage.tsx`, `libs/rust/paperclip/src/mutate.rs`

### Goal
Provide rock-solid on-canvas handles and drag-to-reorder / drag-to-reparent guides for moving elements inside HTML flex, grid, and absolute layouts without breaking layout flow or corrupting `.pc` AST structure.

### Background
Chewy, high-bar interaction problem: flex/grid insertion lines, margin/padding handles, absolute vs. flow positioning, and nested component boundaries must feel completely rock-solid before shipping. Lower priority until core selection, deletion, and inspector flows are buttoned up.

### Done when
Dragging any element shows accurate insertion indicators across flex/grid/block containers, commits clean AST move/reparent ops on drop, and handles edge cases (nested instances, slots, scrolled frames, zoomed canvas) without flicker or mis-drops.

---

## T21 — Visual CSS Styles Representation in the Right Panel
**Priority:** P1 · **Size:** XL *(Builds on T16)*  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`, `libs/ui/src/views/panels/`, `libs/studio/src/session/pcInspector.ts`, `libs/rust/paperclip`

### Goal
Represent ~99% of CSS / Paperclip styles visually in the Right Panel rather than as raw property/value text boxes — including visual Flex/Grid direction & alignment grids, interactive Box Model (padding/margin quad), visual Typography controls, Fill/Gradient/Border/Shadow editors, and token pickers.

### Done when
Inspecting any styled `.pc` element presents cohesive visual Lego sections (Layout, Spacing, Size, Typography, Background, Borders, Effects) that read and write real `.pc` `style` declarations + tokens with bidirectional sync.

---

## T22 — Right Panel Information Architecture Audit (Motion Feel Presets / Output / Triggers)
**Priority:** P2 · **Size:** M  
**Scope:** `libs/studio/src/containers/RightPanel.tsx`, `libs/ui/src/views/panels/RightDesignerPanel.tsx`

### Goal
Audit and declutter what lives in the Right Panel. Sections like *Motion Feel Presets*, *Output*, and *Triggers & Playback* currently feel slopped together and show up even when irrelevant (e.g. on static HTML/Paperclip pages).

### Done when
Every Right Panel section is strictly scoped to the active engine & selection context, non-design export/output actions move to the proper chrome/menu location, and remaining sections follow one cohesive visual hierarchy.

---

## T23 — Webflow-Style Inline Errors & Diagnostics in the Styles / Inspector Panel
**Priority:** P1 · **Size:** M  
**Scope:** `libs/studio/src/containers/SessionOverlays.tsx`, `libs/studio/src/containers/RightPanel.tsx`, `libs/ui/src/views/panels/InspectorView.tsx`, `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`

### Goal
Move Paperclip errors/warnings closer to where fixes happen: surface a clean diagnostic banner/badge at the top of the Styles/Inspector panel, highlight the exact offending property fields in red with inline hints, and let designers step through and knock out errors one by one (Webflow style).

### Done when
Diagnostics affecting the active file/selection appear at the top of the Inspector panel with click-to-jump navigation, offending style/prop rows highlight in red with inline error text and quick-fix hints, and resolving them clears the badge live.

---

## T24 — Redesign Left Sidebar: Unified Tree for Pages & Layers
**Priority:** P1 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/left-sidebar.pc`, `libs/ui/src/views/panels/LeftSidebar.tsx`, `libs/studio/src/containers/LeftPanel.tsx`

### Goal
Completely redo the Pages panel UI using the exact same collapsible nested tree component as Layers (supporting real folder/page hierarchy), and clean up the Layers tree & left sidebar visual framing so the whole left rail feels crisp and unified.

### Done when
Pages renders nested folders and `.pc` files with the shared tree component, Layers has clean indentation/guides/icons without awkward sidebar chrome, and both share identical selection, hover, and collapse styling in `.pc`.

---

## T25 — Webflow-Style Top Title Bar Redesign
**Priority:** P1 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/stage-chrome.pc`, `libs/ui/src/studio-ui.dotproj/pc/desktop-chrome.pc`, `libs/studio/src/containers/SessionOverlays.tsx`, `libs/ui/src/styles/stage.css`

### Goal
Completely redesign the top title bar into a cohesive, docked Webflow-caliber header — cleanly unifying project/page breadcrumb, `Design` / `Preview` switcher, responsive/theme controls, diagnostics indicator, presence avatars, and export/share actions instead of overlapping floating pills.

### Done when
The top bar is a single structured horizontal chrome bar designed in `.pc` with zero overlapping controls across narrow and wide viewports, clear visual hierarchy, and crisp Dark/Light parity.

---

## T26 — Rich Collapsible Chat UI (Structured Tool, Code & Diff Cards)
**Priority:** P2 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/chat-room.pc`, `libs/ui/src/views/panels/ChatPanel.tsx`, `libs/studio/src/containers/ChatPane.tsx`

### Goal
Upgrade Studio Chat beyond raw markdown dumps: render agent tool steps, Paperclip/CSS code blocks with syntax highlighting, and file/AST diffs as clean, collapsible structured cards so conversations stay scannable and pleasant to read.

### Done when
Chat messages render syntax-colored code blocks, collapsible tool-call/edit summaries (collapsed by default or compact one-liners with click-to-expand), and crisp message typography without raw markdown noise.

---

## T27 — Design System Consistency Pass: Tokens, Spacing Components & Empty States
**Priority:** P2 · **Size:** M *(Empty states are a Quick Win)*  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/tokens.pc`, `libs/ui/src/studio-ui.dotproj/pc/primitives.pc`, `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`, `libs/ui/src/views/`

### Goal
Audit and unify Studio's design tokens (fixing lingering undefined tokens like `theme.inkDim`), standardize spacing components/primitives, and replace bare-text empty states (e.g. `"No controls exposed for this selection."`) with intentional icon + concise guidance + helpful action empty states.

### Done when
All Studio `.pc` files report 0 token errors/lints, spacing uses canonical `tokens.pc` primitives consistently, and every panel empty state (Inspector, Layers, Pages, Components, Chat) has a cohesive icon + styled empty state component.

---

## T28 — Theme System (Light / Dark) & Project Settings Panel
**Priority:** P3 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/tokens.pc`, `libs/ui/src/styles/`, `libs/studio/src/`

### Goal
Formally define Studio's Light and Dark themes end-to-end (eliminating dark-only CSS leaks) and add a Project Settings surface where designers can switch theme/density mode and inspect/edit project-level config (`dotwork.toml` / `.dotproj` fonts, assets, targets).

### Done when
Light and Dark modes render cleanly across every Studio surface (chrome, sidebars, inspector, popovers, chat, canvas stage) and can be toggled from a dedicated Project Settings view persisted per workspace/user.

---

## T29 — Persistent Canvas Doodles & AST-Anchored Metadata Layer in Paperclip
**Priority:** P3 · **Size:** XL  
**Scope:** `libs/rust/paperclip` (doc-comment metadata / AST anchoring), `libs/ui/src/views/stage/ToolsLayer.tsx`, `libs/studio/src/DotworkStudio.tsx`, `libs/rust/dotwork-server`

### Goal
Let designers draw persistent freehand doodles directly onto the Tools Layer over any artboard or element, backed by a durable metadata layer (similar to comments) that stays attached to the right AST node even as nodes move or refactor across edits.

### Background & Design Considerations
Two persistence strategies to weigh during design:
1. **Inline Paperclip doc-comment metadata** (like `@frame(...)` / `@pin(...)` / `@doodle(...)`) directly on the target AST node — travels naturally when nodes move/refactor and stays versioned in `.pc` Git diffs.
2. **Sidecar `.dotproj` metadata** referencing stable Paperclip `source_id`s — keeps `.pc` source pristine and avoids large stroke arrays cluttering `.pc` files, while still resolving back to moved AST nodes via `source_id`.

Hybrid option: lightweight `@note(id: "...")` / `@doodle(id: "...")` anchor on the AST node pointing to stroke geometry stored in `.dotproj/annotations.json`. Substantial complexity — punt until core authoring is rock-solid.

### Done when
Drawing with the Doodle tool on the Tools Layer persists strokes across reloads, stays anchored to its target AST node when that node moves/renames, supports toggling visibility & clearing per doodle, and is readable by AI agents via `session_observe`.
