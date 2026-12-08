# Dotwork — Outstanding Engineering Tickets

Captured at commit `8756286` (T1–T7; T8–T13 added later for embedding, responsive mobile viewing, and native gRPC UI streaming of the live Studio in other hosts) (after shipping bidirectional AST ↔ Virtual DOM provenance, hardened single-parse live streaming, 22-op cross-file `graph_mutate` + `doc_diff` + 8-invariant fuzz suite, and unified gRPC / WebSocket / MCP / `dispatch_command` transport).

---

## T1 — Studio UI Wiring for Cross-File Refactoring & `RefactorSuggestion` Toasts *(Landed — Core)*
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

## T2 — Wire `pc-lsp` & VS Code Extension to gRPC `StreamPc` and `RefactorPc` *(Landed)*
**Priority:** P0  
**Scope:** `libs/rust/paperclip-lsp`, `editors/vscode-paperclip`, `libs/rust/dotwork-server`

### Goal
Close the loop between external code editors and the live Dotwork Studio canvas using the newly added gRPC RPCs in `libs/rust/dotwork-server/proto/dotwork_session.proto`.

### Requirements
- [x] Connected `pc-lsp` (`studio_grpc.rs`) and `editors/vscode-paperclip` (`paperclip.grpcEndpoint` / `paperclip.sessionId`) to `DotworkSessionService.StreamPc` (persistent bidirectional HTTP/2 gRPC stream) on `didChange` (`replace`), `didSave` (`commit` + `paperclip/refactorSuggestions` quick-fix toast), and `didClose` (`abort`).
- [x] Backed LSP `textDocument/rename`, `workspace/willRenameFiles`, and `paperclip/applyRefactor` with `DotworkSessionService.RefactorPc` (dry-run validation + atomic multi-file commit) so IDE and Studio share one AST engine, verified end-to-end in `libs/rust/dotwork-server/tests/lsp_grpc_bridge.rs`.

---

## T3 — Wire `watch.rs` Disk Watcher to `SessionStore::ingest_external_pc_change` *(Landed)*
**Priority:** P1  
**Scope:** `libs/rust/dotwork-server/src/watch.rs`, `libs/rust/dotwork-server/src/sessions.rs`, `libs/rust/dotwork-server/src/server.rs`, `libs/rust/dotwork-server/src/embedded.rs`

### Goal
Route external filesystem changes to `.pc` files (e.g. `git checkout`, external editors saving directly to disk) through `SessionStore::ingest_external_pc_change`.

### Requirements
- [x] Replace raw disk reload path for `.pc` files owned by active sessions in `watch.rs` with `SessionPcWatcher` / `ingest_external_pc_path` → `ingest_external_pc_change` (wired into both standalone `Server` and `EmbeddedSessionServer`), with SHA-256 self-echo suppression preventing feedback loops when Studio writes to disk.
- [x] Attach `refactorSuggestions` directly onto emitted `pc_updated` events over the session event stream (`SubscribeEvents` / WebSocket) when an external disk edit renames or removes a referenced symbol.

---

## T4 — 60fps Canvas Feel Pass (Design-Tool Architecture Takeaways) *(Landed)*
**Priority:** P1  
**Scope:** `libs/studio`, `libs/html-host`, `libs/stage-protocol`, `libs/ui`

### Goal
Adopt the highest-leverage interaction primitives identified from analyzing 17 open-source design tools (`webstudio`, `tldraw`, `utopia`, `onlook`, `penpot`, `grida`).

### Requirements
- [x] **Ephemeral CSS-var style scrubbing:** during continuous drags (spacing, radius, color, size, typography), `HtmlPatchSurface.previewControl` updates ephemeral `--dw-scrub-*` CSS custom properties at 60fps with zero mid-drag AST round-trips (`DotworkStudio.tsx` defers AST commit until `pointerup`), committing a single undoable `pc.mutate` on release.
- [x] **Empty-box inflation on drag:** `HtmlPatchSurface.setDragInflation(active)` toggles `data-pc-drag-active="true"` + Shadow DOM minimum drop-zone padding/dashed-outline styling on empty containers and slots while dragging a component or layer onto the canvas.
- [x] **Declarative `StateNode` tool statechart:** consolidated canvas pointer interaction modes (`idle`, `selecting`, `dragging`, `resizing`, `marquee`, `panning`, `textEditing`, `drawing`, `dropHover`) into `CanvasToolStatechart` (`libs/stage-protocol/src/toolStatechart.ts`, wired through `Stage.tsx` → `ToolsLayer.tsx`) so gesture transitions never conflict.

---

## T5 — Complete Studio UI Self-Hosting & Collapsible Panel Consistency *(Landed)*
**Priority:** P1  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/`, `libs/ui/src/views/`, `libs/studio`

### Status
Unified onto shadow-free `Panel` + `SidebarSectionPanel` primitives across Pages, Layers, Components, and Right Panel (`e590f4a`, `1032bb3`, `2c31a8d`).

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

## T7 — `.dotproj` Fixture Runtime-State Hygiene *(Landed)*
**Priority:** P2  
**Scope:** `.gitignore`, `designers/dotwork-desktop`, `libs/rust/dotwork-server/src/dotproj.rs`

### Goal
Prevent opening repo fixture projects (like `libs/ui/src/studio-ui.dotproj`) in Dotwork Desktop from leaving noisy untracked runtime files in `git status`.

### Requirements
- [x] Ignore exploded `.dotproj` runtime subdirectories/artifacts (`**/*.dotproj/conversations/`, `**/*.dotproj/room/`, `**/*.dotproj/preview.png`) in `.gitignore`.
- [x] Preserve existing `project.json` `active` flags (`pcEntries[].active`, `activeDesignId`) on implicit exploded-directory autosaves (`write_dir_with_options`), updating them only on explicit user saves (`explicit: true`).

---

## T8 — Open a Live Session Studio in a Plain Browser Page *(Landed — `47b090d`)*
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

## T9 — One Stable Server Address for Agents and Views *(Landed — `47b090d`)*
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

## T10 — `session_open` MCP Tool *(Landed — `47b090d`)*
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

## T11 — Streamable-HTTP MCP Compliance for Notifications *(Landed — `47b090d`)*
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

## T12 — Responsive & Mobile-Ready Embedded Studio (Touch Canvas + Bottom-Sheet Inspector) *(Landed)*
**Priority:** P1  
**Scope:** `libs/studio`, `libs/ui`, `designers/dotwork-desktop` (single-session embed page from T8)

### Goal
Make the live session Studio automatically adapt to mobile viewports (iOS/iPadOS `WKWebView` over remote Tailscale/proxy connections) and narrow embedded panes on desktop, so designers and engineers can inspect, select elements, scrub dials, and co-edit live alongside an AI agent from a phone or compact split pane with zero forked mobile codebase.

### Requirements
- [x] **Automatic responsive mode + `&viewport=mobile|desktop` override:** Added `viewport` parsing in `embedTarget.ts` (`data-dw-viewport` on `embed.tsx`) alongside `@media (max-width: 768px)` and `@media (pointer: coarse)` responsive rules in `stage.css`.
- [x] **Full-bleed touch canvas:** Added `touch-action: none` + multi-touch 1-finger pan (with 6px tap deadzone), 2-finger pinch-to-zoom + pan, and double-tap zoom-to-fit in `StageShell.tsx` → `Stage.tsx`, plus iOS `env(safe-area-inset-*)` padding.
- [x] **Bottom-sheet Inspector / Layers on mobile/compact widths:** Sidebars automatically dock as rounded `52vh` bottom sheets on narrow/mobile viewports without crowding the live canvas.
- [x] **Proxy-safe relative URLs & iOS foreground reconnect:** `embedTarget.ts` preserves reverse-proxy prefixes before `/studio` (e.g. Tailscale HTTPS proxies), and `DotworkSessionClient.connectLiveBridge` listens to `visibilitychange` + `online` to auto-reconnect immediately on `WKWebView` resume.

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

## T14 — Paperclip Gaps Found Converting Real HTML Designs (Fonts, Pseudo-Elements, SVG `text`, CSS Values) *(Landed)*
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
- [x] A way to write the SVG `text` element (`text(...) { ... }`, `text { ... }`, or backtick-escaped `` `text` `` with lossless serializer round-tripping), without changing what `text "..."` means.
- [x] Parse `/` in CSS values (`font`, `aspect-ratio`, `grid-area`, `rgb(... / ...)`) and `.5`-style leading-dot decimals as CSS does, preserving tokens and emitting valid CSS.
- [x] Verified `/studio/` embed page renders artboards cleanly for both `studio-ui.dotproj` and `mothership.dotproj` (resolved by shared-WS LiveViews `17c686b` + auto-fit framing `080e569`; also fixed `embed.tsx` fallback engine inference when `engine` is omitted and fixed `studio-workspace.pc` `room.PresenceAvatar` import).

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

## T16 — Unified Right-Panel "Lego-Block" Inspector & Paperclip Control Kit *(Landed — `368d65f`..`179e2c3`)*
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

## T18 — Unified Paperclip Designer Evaluator (`InspectorTree`) & Direct Slot Selection *(Landed)*
**Priority:** P1 · **Size:** L  
**Scope:** `libs/rust/paperclip/src/{expand,tree,inspect,mutate}.rs`, `libs/rust/paperclip-html`, `libs/html-host`, `libs/rust/dotwork-server`, `libs/studio/src/session/`, `libs/ui/src/views/panels/`  
**Design Doc & Pressure Test:** [docs/designer-evaluator-architecture.md](./designer-evaluator-architecture.md)

### Goal
Replace the 3 disconnected projections (`tree.rs`, `paperclip-html`, `pcInspector.ts`) with a unified Two-Tier Rust Designer Evaluator (`DesignerTree` + on-demand `inspect_node(virt_id)`) keyed by one universal `virt_id`, so slots show what is actually rendered inside them (filled vs. fallback vs. empty), phantom slots never leak from fallbacks, slots are directly selectable on canvas & in Layers, and Styles/Props/Diagnostics stay 100% in sync with the AST.

### Done when
- [x] **Slice 1:** Shared `paperclip::expand`, DOM Comment anchors (`SlotStart`/`SlotEnd`), unified DOM `Range` slot rects, 4-tier canvas `hitTest` with strict `virtId`, zero phantom slots, fallback preview children, and 1:1 Rust conformance test across `studio-ui.dotproj`.
- [x] **Slice 2:** On-demand `paperclip::inspect_node(virt_id, variants)` (with per-instance variants, merged instance root styles, slot text inspection, read-only boundaries, and slot warnings), `GET /pc/inspect` + `POST /pc/override-slot` (Copy-on-Write `MutationOp::OverrideSlot`), `idRemap` selection tracking on mutations, and `RightPanel` / `PcPropertiesPanel` wired directly to `PcInspectedNode`.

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

## T21 — Visual CSS Styles Representation in the Right Panel *(Landed)*
**Priority:** P1 · **Size:** XL *(Builds on T16)*  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`, `libs/ui/src/views/panels/InspectorView.tsx`, `libs/html-host/src/htmlStyleSchema.ts`, `libs/stage-protocol/src/protocol.ts`

### Goal
Represent ~99% of CSS / Paperclip styles visually in the Right Panel rather than as raw property/value text boxes — including visual Flex/Grid direction & alignment grids, interactive Box Model (padding/margin quad), visual Typography controls, Fill/Gradient/Border/Shadow editors, and token pickers.

### Done when
- [x] Inspecting any styled `.pc` element presents cohesive visual Lego sections: Layout (with 3×3 visual Flex Alignment Matrix, Direction, Wrap, Gap, Grid columns/rows, Overflow), Position, Size (2-up W/H + min/max), Spacing (visual Box-Model split quad for Padding & Margin), Typography (T35 reusable Text Styles + live `Aa` preview + Max Lines), Fill (color + gradient picker + opacity + radius), Border (progressive optional section), and Effects (Elevation shadow presets + custom shadow + backdrop filter + angle dial + cursor) with bidirectional AST & token sync.

---

## T22 — Right Panel Information Architecture Audit (Motion Feel Presets / Output / Triggers) *(Landed)*
**Priority:** P2 · **Size:** M  
**Scope:** `libs/studio/src/containers/RightPanel.tsx`, `libs/ui/src/views/panels/RightDesignerPanel.tsx`, `libs/ui/src/views/panels/TriggersPlaybackSection.tsx`, `libs/html-host/src/patcher.ts`

### Goal
Audit and declutter what lives in the Right Panel. Sections like *Motion Feel Presets*, *Output*, and *Triggers & Playback* currently feel slopped together and show up even when irrelevant (e.g. on static HTML/Paperclip pages).

### Done when
- [x] Removed duplicate `html-variants` `role: 'state'` section from `html-host` so static HTML/Paperclip pages never surface a spurious *Triggers & Playback* section.
- [x] Upgraded *Triggers & Playback* onto a unified collapsible `SidebarSectionPanel` (`TriggersPlaybackSection`) matching `TransitionSection` and `PcPropertiesPanel`, strictly scoped to active drivers/cues/state controls.

---

## T23 — Webflow-Style Inline Errors & Diagnostics in the Styles / Inspector Panel *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/stage-protocol/src/protocol.ts`, `libs/studio/src/session/pcDiagnostics.ts`, `libs/studio/src/containers/SessionOverlays.tsx`, `libs/studio/src/containers/RightPanel.tsx`, `libs/ui/src/views/panels/InspectorDiagnosticsBar.tsx`, `libs/ui/src/views/panels/InspectorView.tsx`, `libs/ui/src/views/panels/PcPropertiesPanel.tsx`, `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`

### Goal
Move Paperclip errors/warnings closer to where fixes happen: surface a clean diagnostic banner/badge at the top of the Styles/Inspector panel, highlight the exact offending property fields in red with inline hints, and let designers step through and knock out errors one by one (Webflow style).

### Done when
- [x] Added self-hosted `.pc` primitives (`InspectorDiagnosticsBanner`, `InspectorInlineDiagnostic`, `InspectorDiagStepBtn`, `InspectorDiagItemRow`, and `InspectorRow` `error`/`warning` variants) in `inspector-controls.pc`.
- [x] Surfaced `InspectorDiagnosticsBar` at the top of Design/Properties tabs with live counts, `‹ 1/N ›` step-through, click-to-jump across files/tabs, and auto-clearing on fix.
- [x] Attached node-scoped diagnostics directly onto offending structured Inspector controls and raw Style/Attribute rows (`pcDiagnostics.ts`) with red/amber highlights, auto-expanded error sections, and inline error/hint callouts.

---

## T24 — Redesign Left Sidebar: Unified Tree for Pages & Layers *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/left-sidebar.pc`, `libs/ui/src/views/panels/LeftFilesNavigator.tsx`, `libs/ui/src/views/panels/LeftEntitiesPanel.tsx`

### Goal
Completely redo the Pages panel UI using the exact same collapsible nested tree component as Layers (supporting real folder/page hierarchy), and clean up the Layers tree & left sidebar visual framing so the whole left rail feels crisp and unified.

### Done when
- [x] `LeftFilesNavigator` renders nested folders and `.pc` files with collapsible headers, search, and inline rename/delete impact previews; `FileNavRow` and `LayerRow` share the unified `treeRowBase` Paperclip style primitive (`left-sidebar.pc`) with identical row rhythm, indentation, hover, and Light/Dark selection.

---

## T25 — Webflow-Style Top Title Bar Redesign *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/stage-chrome.pc`, `libs/ui/src/studio-ui.dotproj/pc/studio-workspace.pc`, `libs/studio/src/containers/SessionOverlays.tsx`

### Goal
Completely redesign the top title bar into a cohesive, docked Webflow-caliber header — cleanly unifying project/page breadcrumb, `Design` / `Preview` switcher, responsive/theme controls, diagnostics indicator, presence avatars, and export/share actions instead of overlapping floating pills.

### Done when
- [x] Unified `StageTopBar` seated inside `StudioWorkspace`'s centered `topBar` slot (`StageToolbarPill`) combining project/page breadcrumb, `Design | Preview` mode switcher, presence avatar cluster, and live diagnostics popover with `maxWidth: calc(100vw - 24px)` and Light/Dark parity.

---

## T26 — Rich Collapsible Chat UI (Structured Tool, Code & Diff Cards)
**Priority:** P2 · **Size:** M  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/chat-room.pc`, `libs/ui/src/views/panels/ChatPanel.tsx`, `libs/studio/src/containers/ChatPane.tsx`

### Goal
Upgrade Studio Chat beyond raw markdown dumps: render agent tool steps, Paperclip/CSS code blocks with syntax highlighting, and file/AST diffs as clean, collapsible structured cards so conversations stay scannable and pleasant to read.

### Done when
Chat messages render syntax-colored code blocks, collapsible tool-call/edit summaries (collapsed by default or compact one-liners with click-to-expand), and crisp message typography without raw markdown noise.

---

## T27 — Design System Consistency Pass: Tokens, Spacing Components & Empty States *(Landed)*
**Priority:** P2 · **Size:** M *(Empty states are a Quick Win)*  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/tokens.pc`, `libs/ui/src/studio-ui.dotproj/pc/primitives.pc`, `libs/ui/src/studio-ui.dotproj/pc/inspector-controls.pc`, `libs/ui/src/views/`

### Goal
Audit and unify Studio's design tokens (fixing lingering undefined tokens like `theme.inkDim`), standardize spacing components/primitives, and replace bare-text empty states (e.g. `"No controls exposed for this selection."`) with intentional icon + concise guidance + helpful action empty states.

### Done when
- [x] All Studio `.pc` files compile cleanly with 0 undefined token errors (`pc:check` green), spacing uses canonical `tokens.pc` primitives, and Inspector (Design & Properties), Components, and Chat empty states render cohesive icon + styled title + guidance.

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

---

## T30 — Vibe-Coded Native Mobile App Experience in Mothership (SwiftUI Interpreter + General Metal Graph) `[home-run]`
**Priority:** P3 · **Size:** XL · **Label:** `home-run` *(Synthesizes & extends T13 + T15)*  
**Scope:** `libs/swift` (`DotworkPlayer`, `DotworkMetalRenderer`, `DotworkBehaviorRuntime`, new SwiftUI Portal runtime), `libs/rust/paperclip`, `libs/rust/paperclip-engine`, `libs/rust/dotwork-player-ffi`, `libs/rust/dotwork-server`

### TL;DR (User Experience)
Someone can vibe-code whole multi-screen UIs and animations in the Designer (or by voice) and hit **Preview** on an iPhone to get an experience **~95% indistinguishable from a hand-coded Xcode SwiftUI app**:
- **Literally native under the hood:** real SwiftUI views (`NavigationStack`, sheets, native scroll inertia, system keyboard, SF Symbols, haptics, glass materials), real 120 Hz interruptible spring animations, and real Metal GPU shaders running directly on the phone — not a `WKWebView` and not a video stream.
- **Instant hot-preview, zero Xcode:** edits stream live to the phone in milliseconds, while touching, dragging, and playing with animations run locally at 120 Hz.
- **Only ~5% ceiling:** exotic Apple SDKs not yet explicitly bridged into the Mothership iOS host (e.g. ARKit, HealthKit, custom CoreAudio DSP, Lock Screen widgets) — and anything that hits that ceiling can eject to real Swift/Xcode source.

### Goal
Turn Dotwork + Mothership into a voice-driven, vibe-coded **native iOS app runtime**: speak into your iPhone (or desktop app) connected to your Mothership computer, and immediately run, touch, and play with live native SwiftUI screens, interruptible 120 Hz spring animations, and unconstrained runtime-compiled Metal shaders/compute graphics—with zero Xcode rebuilds and seamless desktop ↔ phone live sync.

### Background & Rationale
Dotwork already ships the core native primitives needed to make this real:
- **Runtime MSL compilation on iOS:** `DotworkMetalRenderer` compiles MSL 2.4 strings at runtime via `MTLDevice.makeLibrary(source:options:)` with `MTLBinaryArchive` caching.
- **Zero-alloc native animation kernel:** `dotwork-player-ffi` evaluates clocks, velocity-preserving springs, and uniform buffers straight into `MTLBuffer` at 60/120 Hz.
- **On-device scripted interactivity:** `DotworkBehaviorRuntime` executes sandboxed ES2020 `behavior.js` via Apple's built-in `JavaScriptCore` (`JSContext`) for 0 ms gesture/state responsiveness.
- **Authoritative live patch loop:** `dotwork-server` already streams incremental AST/session diffs across WebSocket, gRPC, and MCP so desktop Studio and iPhone stay live-synced to the same app.

Rather than choosing between a pure-Metal canvas (which loses native iOS ergonomics) or a rigid JSON UI renderer (which caps visual creativity), this ticket targets the **Hybrid SwiftUI + Unconstrained Metal** architecture:
1. **Interpreted Native SwiftUI Shell (`target swiftui`):** Real SwiftUI stacks, lists, `NavigationStack`, sheets, SF Symbols, haptics, gestures, system materials, interruptible springs, and SwiftUI Metal shader modifiers (`.layerEffect` / `.distortionEffect` / `.colorEffect`).
2. **Unconstrained Metal Render & Compute Graph (`DotworkMetalRenderer` v2):** Expands beyond fullscreen fragment passes to arbitrary runtime-compiled compute shaders, storage buffers, instanced/custom vertex geometry, and dynamic texture inputs (camera, audio FFT, glyph atlases) so bespoke motion, fluid/particle physics, and 3D surfaces have no artificial ceiling.
3. **Local 120 Hz Logic + Remote Mothership Brain:** Voice prompts go to Mothership (which edits `.pc` + WGSL/MSL + `behavior.js` and streams deltas over LAN/Tailscale), while springs, drag scrubbing, and `JavaScriptCore` behaviors run locally on-device at 120 Hz.
4. **One-Way Eject to Real Swift:** Because Mothership owns canonical `.pc` + shader + behavior source, any vibe-coded experience can compile down to standalone `.swift` / Xcode code when graduating to an App Store binary.

### Requirements
- **Identity-preserving SwiftUI Interpreter (`DotworkPortal`):**
  - Typed `@ViewBuilder` `enum` renderer keyed by stable Paperclip `source_id` / `instance_id` and per-node `@Observable` state stores (no `AnyView` erasure, preserving `withAnimation(.spring)` and `matchedGeometryEffect`).
  - Live structural patch ingestion from `dotwork-server` (WebSocket/gRPC) over LAN or Tailscale.
- **General Metal Render + Compute Graph:**
  - Extend `DotworkMetalRenderer` + `dotwork-player-ffi` to support declarative Metal compute passes (`MTLComputeCommandEncoder`), GPU storage buffers, and arbitrary/instanced vertex draw passes alongside existing fullscreen fragment DAGs and ping-pong feedback.
  - Expose runtime-compiled MSL functions to SwiftUI views via `.colorEffect` / `.distortionEffect` / `.layerEffect`.
- **On-Device Interactivity & Mobile Capability Bridge:**
  - Connect SwiftUI gestures and live controls directly to `DotworkBehaviorRuntime` (`JavaScriptCore`) + `dotwork-eval` springs so animations are interactive at 120 Hz offline or over WAN.
  - Expose a clean, host-agnostic capability bridge (Wall 16) for haptics, CoreMotion (gyro/accel), mic/audio FFT, camera texture feed, local storage, and Mothership RPC.
- **Voice-to-Live-App Loop & Desktop Parity:**
  - Speaking an edit on iPhone updates the authoritative session on Mothership and hot-patches both the phone and any connected desktop Studio view in `<200 ms` (plus off-main-thread MSL compile).
  - Keep App Store Guideline 2.5.2 / 4.7 boundaries respected (companion/personal Mothership runtime using `JavaScriptCore`, declarative IR, and runtime Metal—no dynamic native binary loading).

### Done when
Connecting an iPhone running Mothership to a remote/local Mothership computer lets you speak a multi-screen interactive app with custom springs, gestures, and a live compute/fragment Metal visual into existence, play with its animations natively at 120 Hz on the phone while seeing live sync on desktop, and hot-edit both UI and Metal shaders by voice with zero Xcode rebuilds.

---

## T31 — Global Workspace AST Component Library & Target Compatibility Filtering *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/rust/paperclip`, `libs/rust/dotwork-server`, `libs/studio/src/session/`, `libs/studio/src/containers/LeftPanel.tsx`, `libs/ui/src/views/panels/LeftEntitiesPanel.tsx`

### Goal
Ensure Studio's Component Library scans **every** component across the entire project's `.pc` AST (not just the active file and its already-declared `import`s), returns them authoritatively from `dotwork-server` / Paperclip's semantic workspace graph, and filters global components by **target compatibility** so incompatible components (e.g. `dotwork/brushwork` components while editing an `html` page, or vice versa) are never offered for insertion into the wrong target.

### Background (Current Gap)
- `paperclip::infer_graph_interface` (`libs/rust/paperclip/src/infer.rs:332-356`) currently only walks `entry_doc.components` and `entry_doc.imports` (directly imported files). Any `public component` living in another `.pc` file in the workspace that hasn't been imported into the active file yet is invisible in the Component Library.
- Neither `infer_graph_interface` nor `splitPcLayerTree` (`libs/studio/src/session/pcLayerTree.ts:489-513`) filters global components by `target` compatibility against the active document's target (`html`, `dotwork/brushwork`, `dotwork/skin`, `any`).
- Inserting an unimported global component from the Component Library should also automatically add the corresponding `import "./path.pc" as alias` statement in the active `.pc` file via AST mutation.

### Requirements
- **Full-workspace AST scan on the server:** Scan all `.pc` files in the session workspace (leveraging the cached parsed ASTs) to build the authoritative global Component Library catalog (`name`, `file`, `sourceId`, `target`, `isPublic`, `props`, `slots`, `docText`, `usedIn`), streamed via LiveView or returned alongside the session PC index/interface.
- **Target compatibility filtering:** Filter global components against the active document's `effective_target()` (allowing exact target matches + `target any` / target-agnostic components, and hiding incompatible targets unless explicitly inspecting all targets).
- **Auto-import on insertion:** Dropping or inserting a global component from another `.pc` file automatically inserts the required `import` declaration (if missing) and instantiates it with the right namespace prefix in one atomic undoable mutation.

### Done when
Opening any `.pc` file in a multi-file project (like `studio-ui.dotproj` or mixed HTML + Brushwork projects) lists every compatible `public component` across the entire workspace in the Component Library with live previews, excludes incompatible-target components, and dragging/inserting an unimported global component auto-adds its `import` cleanly.

---

## T32 — Dogfood & Polish Studio Live Multi-Target `Code` Modal *(Landed)*
**Priority:** P2 · **Size:** S  
**Scope:** `libs/ui/src/views/modals/PcCodeModal.tsx`, `libs/studio/src/containers/SessionOverlays.tsx`, `libs/studio/src/containers/App.tsx`, `libs/studio/src/DotworkStudio.tsx`

### Goal
Visually dogfood and polish the newly shipped Multi-Target `Code` modal (`React TSX`, `SwiftUI (Swift 6)`, `Jetpack Compose`, `Tokens (JSON)`, `Tokens (Swift)`) backed by `GET /api/dotwork/sessions/{id}/pc/compile`.

### Requirements
- [x] Wired `Code` trigger into `StageTopBar` backed live by `DotworkSessionClient.compilePcTarget`.
- [x] Added zero-dependency, theme-aware syntax highlighting for TSX, CSS, Swift, Kotlin, and JSON in `PcCodeModal.tsx`.
- [x] Added inline Kotlin `package` input when `Jetpack Compose` is active (`packageName` forwarded through `compilePcTarget`).
- [x] Added live compiler diagnostic counts badge and Refresh button (highlighted when session rev advances while open).

### Done when
Opening `Code` on any `.pc` page in Studio renders syntax-highlighted, theme-clean multi-target output across all 5 targets, supports customizing the Compose package name, and visually passes a live browser verification sweep.

---

## T33 — `dotwork build --watch` Incremental Multi-Target File Watcher *(Landed)*
**Priority:** P2 · **Size:** M  
**Scope:** `libs/rust/dotwork-cli/src/build_cmd.rs`, `libs/rust/dotwork-cli/tests/cli_subcommands.rs`

### Goal
Add a `--watch` mode to `dotwork build` so editing any `.pc` file (from Studio, VS Code, Cursor, or an AI agent) incrementally rebuilds all configured `[[paperclip.targets]]` (React TSX/CSS/d.ts, SwiftUI `.swift`, Jetpack Compose `.kt`, and Design Tokens) in milliseconds.

### Requirements
- [x] Added `--watch` / `-w` (plus `--watch-interval-ms` and `--max-builds`) in `build_cmd.rs` watching configured `.pc` inputs + `dotwork.toml` with a persistent `ParsedDocCache` across rebuilds.
- [x] Preserves unchanged artifact mtimes via `record_artifact` content diffing so Vite, Xcode, and Gradle only recompile affected outputs.
- [x] Emits crisp single-line summaries (or NDJSON lines per pass under `--json`) and recovers cleanly after validation/syntax errors without exiting the watch loop.

---

## T34 — Runnable SwiftUI Showcase Package Harness (`examples/swiftui-showcase`) & `pc-swift --typecheck` *(Landed)*
**Priority:** P2 · **Size:** M  
**Scope:** `libs/rust/paperclip-native/src/bin/pc-swift.rs`, `examples/swiftui-showcase/`

### Goal
Make native Swift 6 + SwiftUI verification first-class in both the CLI and a standalone SwiftPM example package compiled directly from Paperclip `.pc` sources via `dotwork build`.

### Requirements
- [x] Added `--typecheck` to `pc-swift` invoking `swiftc -typecheck -swift-version 6` against the active Xcode/CLT macOS SDK (with a clean error message on non-macOS hosts).
- [x] Added standalone SwiftPM harness `examples/swiftui-showcase/` (`dotwork.toml` + `Package.swift` + `pc/tokens.pc` + `pc/showcase.pc` + `ShowcaseRootView.swift`) compiled via `dotwork build --target ios` and verified with `swift build`.

---

## T35 — Framer-Style Reusable Cross-Platform Typography Inspector (Text Selection + Style Presets) *(Landed)*
**Priority:** P2 · **Size:** M  
**Scope:** `libs/rust/paperclip/src/{mutate,infer}.rs`, `libs/rust/paperclip-html/src/css.rs`, `libs/rust/paperclip-native/src/{typography,swift,compose}.rs`, `libs/stage-protocol/src/paperclip.ts`, `libs/html-host/src/htmlStyleSchema.ts`, `libs/studio/src/containers/RightPanel.tsx`

### Goal
Wire up a single, reusable Framer-inspired **Typography** inspector component in the Right Sidebar that works natively when selecting `text` nodes as well as text-bearing containers, backed by a platform-agnostic Typography model portable across Web (HTML/CSS), Apple (SwiftUI), and Android (Jetpack Compose).

### Design Reference
- 4-artboard Paperclip mockup: `examples/paperclip/typography-panel-mockup.pc` (`TextSelectedPanel`, `TextStylePickerPopover`, `TypographyExpandedMore`, `CrossPlatformTargetMap`).

### Requirements
- [x] **Enable `text` node styling in the Right Sidebar:** Removed the `node.kind === 'text'` early return in `buildHtmlStyleSections` and extended `paperclip::mutate` (`find_styled_node_styles_mut`) so style declarations and `SetStyleExtends` mutate `ChildNode::Text` nodes with algebraic undo. Selecting a `text` node renders focused `Content` + `Typography` controls (suppressing the duplicate legacy text input in `RightPanel.tsx`).
- [x] **Reusable Text Styles & Max Lines (`line-clamp`):** Added `InferredStyleMixin` (`styleMixins`) on `GraphInterface`, `MutationOp::SetStyleExtends` (`setStyleExtends`) for applying/switching/detaching typography `style` mixins (`style extends <mixin>`), and `line-clamp` (`Max Lines`) with `-webkit-box` CSS expansion in `paperclip-html` + 0ms live DOM preview in `htmlStyleSchema.ts`.
- [x] **Cross-platform native emission (`paperclip-native`):** Added shared `typography.rs` mixin-aware extractor and emitted portable typography declarations (`font` family/size/weight/lineHeight/letterSpacing, `color`, `textAlign`, `fontStyle`, `textDecoration`, `textTransform`, `lineClamp`) to SwiftUI (`.font`, `.fontWeight`, `.foregroundStyle`, `.kerning`, `.lineSpacing`, `.multilineTextAlignment`, `.italic`, `.underline`, `.strikethrough`, `.textCase`, `.lineLimit` — verified with Swift 6 `swiftc -typecheck`) and Jetpack Compose (`TextStyle`, `maxLines`, `TextOverflow.Ellipsis`, conditional imports).

### Done when
Selecting any `text` node in Studio opens the Framer-style `Content` + `Typography` right-sidebar view, reusable Text Styles apply/create/detach cleanly via Paperclip `style` mixins with live provenance, and the exact same typography declarations emit cleanly across Web, SwiftUI, and Jetpack Compose.

---

## T36 — Lottie Custom Rendering Engine Plugin (`engines/lottie/`)
**Priority:** P4 (Low) · **Size:** M  
**Scope:** `engines/lottie/` (zero changes to Rust or Studio core)

### Goal
Author a drop-in Lottie custom rendering engine using Dotwork's custom engine architecture (`docs/ENGINE_SPEC.md`) so designers can import `.json` / `.lottie` assets, compose them inline inside `target html` Paperclip layouts via `<Mount target="lottie" ... />`, and inspect/scrub/recolor them in Studio without modifying Rust or Studio core.

### Requirements
- [ ] Scaffold `engines/lottie/` with `schema.json` + `engine.ts` (`defineWebEngine()`) exposing standard playback (`playing`, `progress`, `speed`, `loop`, `direction`), segment/marker selection, and dynamic layer color overrides wired to `--dw-*` Paperclip tokens.
- [ ] Support live `<Mount target="lottie" component="..." />` composition inside `target html` `.pc` layouts (with poster capture, hit-testing, and Inspector controls auto-synthesized from `schema.json`).
- [ ] Bundle `.lottie` / Lottie JSON assets cleanly into `.dotwork` exports with a static poster fallback.
- [ ] *(Optional follow-up)* Evaluate a native Apple `DotworkPlayer` Lottie adapter (e.g. `lottie-ios` or `portable-gpu` vector pass) so iOS/macOS playback requires zero `WebKit`.

### Done when
A Paperclip `target html` page can `<Mount>` a Lottie animation from `engines/lottie/`, scrub playback and recolor layers live in Dotwork Studio, and export a working bundle with zero changes to Rust core or `@dotwork/studio`.

---

## T37 — First-Class Paperclip Packages & Module Loading (Monorepo + `node_modules` + Multi-Target) *(Landed)*
**Priority:** P1 · **Size:** L  
**Scope:** `libs/rust/paperclip`, `libs/rust/paperclip-html`, `libs/rust/paperclip-native`, `libs/rust/paperclip-lsp`, `libs/rust/dotwork-compiler`, `libs/rust/dotwork-cli`, `libs/rust/dotwork-server`, `scripts/vite-paperclip-hmr.mjs`, `libs/stage-protocol`, `libs/studio`, `libs/ui`

### Goal
Enable authoring, consuming, designing, hot-reloading, and publishing reusable Paperclip (`.pc`) UI kit packages (such as Mothership's `@mothership/kit`) with zero ceremony in monorepos and drop-in ergonomics for published packages — across `pc-react`, `dotwork build`, Vite, `tsc`, Studio, `pc-lsp`, SwiftUI, and Jetpack Compose.

### Requirements
- **Wave 1 — Pure Core Resolver, Deterministic Identity & Clean Multi-File Codegen:**
  - [x] Canonical logical `ModuleId` (`pkg:<name>@<band>/<rel_path>` for package files, local path preserved for non-package `.dotproj` files) so `source_id`s and CSS class hashes are 100% deterministic across machines, CI, and `pnpm` symlinks (zero `.dotproj` `source_id` churn).
  - [x] Owner-scoped `token_prefix`: each package owns its own optional `tokenPrefix` (never overwritten by the consumer's `token_prefix`), supporting both shared-theme kits (unprefixed `--surface` for live theme engines) and isolated third-party kits (`--acme-surface`) with zero silent renaming across package boundaries.
  - [x] Unified `PackageFileLoader` in pure `paperclip` (Wall 3 clean) supporting `[paperclip.packages]` in `dotwork.toml`/`.dotproj`, zero-config `package.json#paperclip` + importer-relative `node_modules` walk (`@scope/pkg`, extensionless subpaths, symlink canonicalization, diamond version disambiguation, O(direct deps) discovery), replacing direct `resolve_relative_path` bypasses across `paperclip`, `paperclip-html`, `paperclip-lsp`, `dotwork-cli`, and `dotwork-server`.
  - [x] Single-owner multi-file CSS (`emit_imported_component_css: false` in `pc-react`/`dotwork build`) + boosted instance-scope specificity (`.scope.scope.scope`) so consumer `override`s always win regardless of bundler CSS chunk order while keeping base rules unlayered (never clobbered by unlayered host `button { ... }` resets), plus `package.json#exports` validation for plain Vite/`tsc` compatibility.
  - [x] `PackageAccess::ReadOnly` vs `WorkspaceLink` guards in `graph_mutate` (never mutating `node_modules`, preserving bare package specifiers on `RenameFile`/`MoveComponent`), plus bare package `.pc` resolution & transitive watching in `scripts/vite-paperclip-hmr.mjs`.
- **Wave 2 — Studio, LSP & Server Ergonomics:**
  - [x] `SessionPcLoader` in `dotwork-server` (root-bounded via `allowed_roots`) resolving bare package imports in live Studio sessions and indexing direct Paperclip packages in `pc_interface`.
  - [x] Grouped Component Library in Studio (*Project* vs. per-package sections with `read-only` badge) with bare package `suggested_import_path` for drag/click auto-import.
  - [x] `paperclip-lsp` bare package import path autocomplete (`@scope/pkg/module` with `(workspace)` / `(read-only)` detail), cross-package `F12` jump-to-definition, hover, and zero-error diagnostics.
- **Wave 3 — Published Package Builds & Native Modules:**
  - [x] `dotwork build --package` emitting ready-to-publish `.pc.js` (in-process `oxc` classic JSX ESM), `.pc.d.ts` (ESM `.pc.js` type imports), `.pc.css`, assets, `--check` drift gate, and `package.json#exports` validation.
  - [x] `paperclip-native` `swift_module` (`import <Module>`, qualified `<Module>.<Tokens>.*`, no duplicated external kit decls) and `kotlin_package` (`import <pkg>.*`, no duplicated external kit decls) cross-package import emission.

### Done when
A consumer app (like Mothership `apps/desktop`) imports `@mothership/kit/buttons` and `@mothership/kit/theme` directly in `.pc` with zero duplicated kit files, compiles cleanly with plain Vite + `tsc` and `dotwork build`, preserves `override` precedence regardless of CSS order, hot-reloads live on kit edits, surfaces kit components in Studio & `pc-lsp`, and passes `pnpm check:all`.
