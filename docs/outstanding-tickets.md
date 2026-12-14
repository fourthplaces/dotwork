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

## T13 — Explore Embeddable Native SwiftUI/Metal Studio Surface Over gRPC (No WebView / No Video) `[experiment]` `[area: designer]`
**Priority:** Medium (P2 — Experiment) · **Tags:** `area: designer`  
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

## T20 — Direct-Manipulation Canvas Controls for Moving & Reordering Elements `[area: designer]`
**Priority:** Medium (P2) · **Size:** XL · **Tags:** `area: designer`  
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

## T26 — Rich Collapsible Chat UI (Structured Tool, Code & Diff Cards) `[area: designer]`
**Priority:** Medium (P2) · **Size:** M · **Tags:** `area: designer`  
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

## T28 — Theme System (Light / Dark) & Project Settings Panel `[area: designer]`
**Priority:** Medium (P2) · **Size:** M · **Tags:** `area: designer`  
**Scope:** `libs/ui/src/studio-ui.dotproj/pc/tokens.pc`, `libs/ui/src/styles/`, `libs/studio/src/`

### Goal
Formally define Studio's Light and Dark themes end-to-end (eliminating dark-only CSS leaks) and add a Project Settings surface where designers can switch theme/density mode and inspect/edit project-level config (`dotwork.toml` / `.dotproj` fonts, assets, targets).

### Done when
Light and Dark modes render cleanly across every Studio surface (chrome, sidebars, inspector, popovers, chat, canvas stage) and can be toggled from a dedicated Project Settings view persisted per workspace/user.

---

## T29 — Persistent Canvas Doodles & AST-Anchored Metadata Layer in Paperclip `[area: designer]`
**Priority:** Medium (P2) · **Size:** XL · **Tags:** `area: designer`  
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

---

## T38 — Skia Support (CanvasKit Custom Engine + WGSL → SkSL/AGSL Shader Target)
**Priority:** P2 (Medium) · **Size:** L  
**Scope:** `engines/skia/`, `libs/rust/dotwork-compiler/src/shader/`, `libs/rust/paperclip-native/src/compose.rs` *(optional follow-up)*

### Goal
Add first-class Skia support to Dotwork across both **declarative 2D/shader authoring** (previewed live in Studio via CanvasKit WASM and exportable to React Native Skia / Skiko / CanvasKit) and **native fragment-shader compilation** (`WGSL → SkSL / AGSL`) so `dotwork/skin` effects run natively inside Android Jetpack Compose, React Native Skia, and Compose Multiplatform without bloating Dotwork's `< 1 MB` core WASM player.

### Requirements
- **Track A — `engines/skia/` Custom Engine Plugin (`defineWebEngine` + CanvasKit WASM):**
  - [ ] Scaffold `engines/skia/` (`schema.json` + `engine.ts`) following `docs/ENGINE_SPEC.md` with zero changes to Rust core or `@dotwork/studio`, keeping CanvasKit WASM strictly isolated outside `@dotwork/render-host`'s `< 1 MB` `pkg-player` bundle.
  - [ ] Expose declarative Skia primitives in `target custom/skia` (canvas/group transforms, paths, boolean path ops, paints/gradients, blurs & image filters, paragraph typography, and `RuntimeEffect` SkSL shaders) wired to `--dw-*` Paperclip design tokens, `getNodeBounds` hit-testing, direct canvas transforms, and Inspector controls.
  - [ ] Support live `<Mount>` composition inside `target html` / native `.pc` layouts and engine-provided code preview / export targeting `@shopify/react-native-skia` JSX, CanvasKit, and Compose/Skiko `Canvas`.
- **Track B — `WGSL → SkSL / AGSL` Shader Backend in `dotwork-compiler`:**
  - [ ] Add a fragment-only SkSL / AGSL lowering backend alongside the existing MSL / GLSL ES 3.00 / SPIR-V / WGSL outputs in `libs/rust/dotwork-compiler/src/shader/`, with clear compile-time diagnostics for `portable-gpu` features unsupported by SkSL/AGSL (vertex stages, instanced vertex attributes, multi-pass `rgba16float` feedback).
  - [ ] Emit uniform/param bindings and `RuntimeShader` / `Skia.RuntimeEffect` glue so `dotwork/skin` shaders run natively in Android Jetpack Compose (AGSL), React Native Skia (SkSL), and Compose Multiplatform (Skiko).
- **Track C — Cross-Backend Verification:**
  - [ ] Add compiler golden tests for WGSL → SkSL/AGSL output and a sample `.pc` scene verifying live CanvasKit preview parity and clean export.

### Done when
A designer can author a `target custom/skia` scene in Studio with live CanvasKit preview, token bindings, and direct manipulation, export clean React Native Skia / CanvasKit code, and compile a `dotwork/skin` WGSL shader cleanly to SkSL/AGSL for Android Compose and React Native Skia while keeping `pnpm check:all` green.

---

## T39 — Working-Tree Typecheck Unblock, CI Pipeline Repair & `swiftui-pulse` Recovery *(Landed)*
**Priority:** P0 · **Size:** S  
**Scope:** `libs/studio`, `libs/code-runtime`, `.github/workflows/ci.yml`, `examples/paperclip/swiftui-pulse/app.pc`

### Goal
Restore a green `pnpm check:all` and working GitHub Actions CI immediately by fixing the 11 uncommitted TypeScript compile errors (including a live `ReferenceError` when following a peer), restoring accidental deletions in `swiftui-pulse/app.pc`, and fixing broken Linux/macOS CI steps.

### Requirements
- **Fix TypeScript compile errors (`pnpm typecheck:dotwork`):**
  - [x] Replace the 4 dangling `peerAccentColor(followedPeer.id)` calls in `libs/studio/src/containers/SessionOverlays.tsx:823-834,930` with `peerNameColor(followedPeer.name, followedPeer.id)` (fixes live runtime `ReferenceError` when following a collaborator).
  - [x] Annotate the `flatMap` callback in `libs/studio/src/containers/RightPanel.tsx:348-376` as `(v): VariantItem[] => ...` so `componentVariants` and `mergedVariants` typecheck cleanly.
  - [x] Remove non-existent `initialSnapshot?.activePcPath` lookups in `libs/studio/src/DotworkStudio.tsx:706,1559` (or source fallback path from typed props/session state).
  - [x] Remove the impossible `|| n.kind === 'entity'` branch in `libs/studio/src/session/pcLayerTree.ts:558`.
  - [x] Fix invalid `clockModel: 'realtime'` assignment in `libs/code-runtime/src/nativeSurfaceHost.ts:1132` to a valid `ClockModel` value (`'simulation'`).
- **Repair GitHub Actions CI (`.github/workflows/ci.yml`):**
  - [x] Remove the nonexistent `pnpm --filter @dotwork/render-host build:embed` command on line 49.
  - [x] Add `node scripts/generate-engine-spec.mjs --check` and `node scripts/build-surface-runtime.mjs --check` to `linux-check` so CI matches `check:fast` / `check:dotwork`.
  - [x] Install dependencies and run `pnpm --filter @dotwork/desktop build` (populating `designers/dotwork-desktop/dist`) before `cargo check` in `macos-swift-tauri`.
- **Restore accidental deletions in `examples/paperclip/swiftui-pulse/app.pc`:**
  - [x] Restore `PulseMetricCard`'s header `HStack` (`icon` + `label`), the `"94%"` `readiness` hero text in `PulseDashboardScreen`, and the `"Move"` metric card (`640 kcal`).

### Done when
`RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` exits `0`, `swiftui-pulse/app.pc` has zero unused props/missing hero widgets, and both `.github/workflows/ci.yml` jobs pass on a clean checkout.

---

## T40 — Hardened SwiftUI Live Surface Runner (`surface_runner.rs`, `runners/swiftui.rs` & `nativeSurfaceHost.ts`) *(Landed)*
**Priority:** P0 · **Size:** L  
**Scope:** `libs/rust/dotwork-server/src/{surface_runner.rs,runners/swiftui.rs,runners/swiftui_stream_harness.swift,session_routes.rs,sessions/pc_live.rs,sessions/mod.rs,server.rs,embedded.rs}`, `libs/code-runtime/src/nativeSurfaceHost.ts`

### Goal
Make the live `Surface::Native` SwiftUI streaming runner memory-safe, process-leak-free, multi-tenant isolated, and locked down to authenticated loopback connections before shipping it.

### Architecture
- **Separate binary cache from live process ownership:** Share compiled runner binaries on disk by `source_hash` (with single-flight compile coalescing, unique atomic build dirs, and LRU pruning), while scoping live runner processes to `(session_id, cache_key)` so independent tabs/sessions never share one `NSWindow` or mutate each other's theme/viewport/input.
- **Loopback + stdin-bound lifecycle & auth:** Have `NWListener` allocate its own ephemeral loopback port (`127.0.0.1:0`, eliminating the TOCTOU port picker and `0.0.0.0` LAN exposure), pass a per-launch random auth token over `stdin` (never argv/env), watch `stdin` EOF (and `getppid()`) inside the Swift process so it exits immediately if `dotwork-server` crashes/exits, and drain `stderr` asynchronously so OS pipe buffers never deadlock AppKit/VideoToolbox.
- **Serialized VideoToolbox & main-thread state:** Guard `_DWHardenedH264Encoder` behind an `NSLock` + retained `_DWVTEncoderBox`, drain frames (`VTCompressionSessionCompleteFrames`) and balance callback lifetime before invalidating/deallocating on resize, and keep pointer/modifier/viewport state synchronized.

### Requirements
- **Security & Auth:**
  - [x] Enforce `verify_ws_handshake(&store, &headers, query.token.as_deref())` in `serve_surface_stream` (`session_routes.rs`), blocking unauthenticated upgrades (`401`) and `Origin: null` cross-site WS hijacking (`403`).
  - [x] Bind Swift `NWListener` strictly to loopback (`params.requiredLocalEndpoint = NWEndpoint.hostPort(host: .ipv4(.loopback), port: ...)`), verify per-launch bearer/handshake token sent by `surface_runner.rs` over `stdin` with constant-time comparison, eliminate `NWEndpoint.Port` force-unwrap, and handle `.failed` listener state immediately.
  - [x] Fix `resolve_pc_disk_path` (`sessions/pc_live.rs`) to reject `..`/absolute/backslash segments, canonicalize inside `project_root`/`allowed_roots`, and only return `source_path` when it matches the requested `.pc` file; gate sibling `.swift` controller loading (`runners/swiftui.rs`) behind explicit workspace boundary markers / opt-in (never scanning `~/Downloads`, `$HOME`, `/tmp`, or arbitrary parent dirs).
- **Memory & Thread Safety (`runners/swiftui_stream_harness.swift`):**
  - [x] Fix `_DWHardenedH264Encoder` use-after-free on resize: call `VTCompressionSessionCompleteFrames`, retain/release `_DWVTEncoderBox` safely across VT session teardown, synchronize `lastConfig`/`totalEncoded`/`totalEncodeMs`, and fall back cleanly to lossless PNG on recreation failure without leaving a dead invalidated encoder.
  - [x] Synchronize `cachedLogicalHeight`, `cachedWindowNumber`, `activeModifiers`, and `eventNumber` behind `inputStateLock` across `ioQueue` and main thread.
  - [x] Handle clean WebSocket `.close` opcodes (`wsMeta.opcode == .close`) by removing `conn` from `connections` + `authedConnections`, calling `conn.cancel()`, and terminating `receiveLoop`.
- **Process & Build Lifecycle (`surface_runner.rs` & `runners/swiftui.rs`):**
  - [x] Drain child `stderr` asynchronously (capturing a bounded 4 KiB startup diagnostic tail) so pipe fills cannot deadlock the runner.
  - [x] Pipe `stdin` from `RunnerBroker` and exit the Swift runner immediately on `stdin` EOF / `getppid()` change; terminate session-owned runners on `close_session` and all runners on server/broker shutdown.
  - [x] Replace `build-{short_hash}-{pid}` with an `AtomicU64`-uniqued temp dir + RAII `TempDirGuard`, coalesce concurrent builds per `short_hash`, cap cached binary count on disk (`MAX_CACHED_RUNNER_BINS = 24`), and add the `DEVELOPER_DIR` fallback.
  - [x] Eliminate `RunnerBroker::ensure_running` TOCTOU (coalesce in-flight launches per `runtime_key` before spawning), scope live runner keys by `(session_id, cache_key)`, and cancel both WS proxy futures directly inside `tokio::select!` (no detached `tokio::spawn` leak).
- **Client Stream Resilience (`libs/code-runtime/src/nativeSurfaceHost.ts`):**
  - [x] Add a `VideoDecoder` error circuit breaker (`MAX_CONSECUTIVE_H264_ERRORS = 3`) that falls back cleanly to lossless PNG (`preferPng`) instead of looping `requestKeyframe` forever.
  - [x] Guard binary frame dispatch and async decode generation across reconnects; sync `schemeBtn.textContent` on `setVariants`.

### Done when
Concurrent connections, rapid window resizes, abrupt tab closes, and server SIGTERM/SIGKILL leave zero orphaned runner processes, zero SIGSEGVs/leaks, zero LAN-exposed ports, and isolated per-session SwiftUI surfaces covered by Rust + TS tests.

---

## T41 — Centralized `dotwork-server` Auth, `allowed_roots` & Surface Origin Isolation *(Landed)*
**Priority:** P0 · **Size:** L  
**Scope:** `libs/rust/dotwork-server`, `libs/rust/paperclip/src/resolver.rs`, `libs/rust/dotwork-cli/src/mcp_cmd.rs`

### Goal
Replace opt-in, per-route security checks with structural, centralized enforcement across `dotwork-server` so `DOTWORK_AUTH_TOKEN`, `--root` / `allowed_roots`, cross-session surface isolation, and resource bounds cannot be bypassed by any HTTP, WebSocket, or MCP route.

### Requirements
- **Centralized Bearer Auth & Host/Origin Validation:**
  - [x] Enforce `ChannelSecurityConfig::verify_bearer` uniformly in `routes::guard` (`routes.rs`) and `standalone_security_middleware` (`session_routes.rs`), explicitly exempting only `/api/dotwork/health` and intentionally public `GET`/`HEAD` static/avatar assets (`/studio/*`, `/api/dotwork/surface-runtime.js`, `/api/dotwork/avatars/*`).
  - [x] Harden `ChannelSecurityConfig::validate_host`, `validate_ws_origin`, `ServerConfig::admits_host`/`admits_origin`, and `is_loopback_origin` (`channel.rs`, `config.rs`, `session_routes.rs`): reject missing/empty `Host`, reject empty authorities (`http://`, `https:///evil`), invalid ports, and `@` userinfo / whitespace in authority parsing (`http://localhost:80@evil.com`).
  - [x] Align `dotwork-cli/src/mcp_cmd.rs` (`DOTWORK_SERVER_TOKEN` → also honor `DOTWORK_AUTH_TOKEN`) and fix bracketed IPv6 `[::1]:8651` authority parsing.
- **Close All `allowed_roots` Path-Traversal & Disk-Access Bypasses:**
  - [x] `open_session` (`sessions/mod.rs`): always call `check_path_allowed(src_path)` whenever `input.source_path` is `Some(...)` (even when `has_inline_bytes == true`), and re-verify `allowed_roots` before disk writes/deletes in `persist_pc_changes_to_disk` and `workspace_source_dir` (`BlobStore::put_in_dir`).
  - [x] Attachment ingestion (`sessions/sources.rs`): enforce `self.check_path_allowed(disk_path)?` on every `disk_path` before reading bytes.
  - [x] `.pc` imports (`paperclip/src/resolver.rs`, `sessions/mod.rs`): enforce `is_path_allowed` on relative/absolute local imports AND inside `PackageFileLoader::load_source`, and pass `self.allowed_roots()` into single-`.pc` loading instead of unrestricted `PcGraph::load_fs`.
  - [x] MCP `paperclip_verify` (`mcp.rs`): validate `trajectoryPath` against `store.check_path_allowed`.
  - [x] `DotprojArchive::from_dir` (`dotproj.rs`): use `entry.file_type()`, refuse symlinks, and enforce max recursion depth (`32`) and total byte cap (`256 MiB`).
- **True Server-Bound Surface Origin Isolation:**
  - [x] Replace `Referer`-only checking in `surface_host_isolation_middleware` (`session_routes.rs`, `sessions/mod.rs`) with server-side `dw-surface-<token>.localhost` → `session_id` binding (`bind_surface_host` / `check_surface_host_session`) so session A's surface origin can never fetch session B's `/assets/*`, `/code-esm/*`, `/engines-esm/*`, or `/events` even under `Referrer-Policy: no-referrer`.
- **Server DoS, Subprocess & Concurrency Hardening:**
  - [x] Lower `.dotwork` import `ReadLimits` in `sessions/helpers.rs` to server-safe bounds (`64 MiB` entry / `256 MiB` total).
  - [x] Add subprocess timeouts + kill-on-timeout (`30s` `swiftc`, `15s` preview binary) in `native_preview.rs`.
  - [x] Serialize cached macOS Swift helper compilation (`vision.rs`, `designer.rs`) via `OnceLock<tokio::sync::Mutex<()>>` + unique temp-file-then-atomic-rename.
  - [x] Bound `mcp_clients` (`1024`), clean up `mcp_channel_sessions` & `surface_host_bindings` on `close_session`, and wrap `active_exports` (`sessions/export.rs`) in an RAII `ActiveExportGuard` drop guard.

### Done when
Automated Rust security regression tests verify every bypass above fails closed (`401`/`403`/`Err`), including inline-bytes `open_session`, attachment `disk_path`, local/absolute `.pc` imports, `trajectoryPath`, `no-referrer` cross-session surface fetches, malformed `Host`/`Origin` headers, and oversized `.dotwork` ZIPs.

---

## T42 — Codegen Escaping & Web/Desktop Trust Boundary Hardening *(Landed)*
**Priority:** P0 · **Size:** L  
**Scope:** `libs/rust/paperclip-native`, `libs/rust/paperclip-html`, `libs/rust/dotwork-server/src/{native_preview.rs,media_export.rs}`, `libs/html-host`, `libs/player`, `libs/code-runtime/src/behavior.ts`, `designers/dotwork-desktop`, `designers/dotwork-web`, `scripts/check-walls.mjs`

### Goal
Close every untrusted-input injection and privilege-escalation boundary across multi-target codegen (Swift, Kotlin, HTML/React/Portable HTML), Studio's HTML renderer, `@dotwork/player`'s `behavior.js` runner, and Tauri Desktop's WebView/IPC surface.

### Requirements
- **Multi-Target Codegen Escaping & Preview Sandboxing:**
  - [x] `paperclip-native/src/swift.rs`: routed every emitted Swift string literal (union options, discriminator tags, bundle keys) through `escape_swift_str` (`\`, `"`, `\n`, `\r`, `\t`, `\0`) and escaped identifiers; wrapped macOS `native_preview.rs` preview binary execution in `/usr/bin/sandbox-exec` (denying network, process-fork, filesystem writes outside temp dir, and sensitive `$HOME` dotfile reads).
  - [x] `paperclip-native/src/compose.rs`: added `escape_kotlin_str` (`\`, `"`, `$`, `\n`, `\r`, `\t`, `\0`) everywhere strings are emitted and validated `options.package` / external packages via `is_valid_kotlin_package`.
  - [x] `paperclip-html/src/css.rs` & `live.rs`: sanitized tags, attribute names/URLs, and `</style` in `emit_html_preview_with`; escaped `{`/`}` in JSX text and `script.src`/`script.name` in `emit_react_tsx`; decoded CSS backslash escapes and blocked `image-set(...)` / `-webkit-image-set(...)` external URLs in `sanitize_live_css`.
  - [x] `dotwork-server/src/media_export.rs`: escaped `<` → `\u003c` and `\u{2028}`/`\u{2029}` in both `bundle_json` and `title_json` (plus case-insensitive `</script` in `player_script`).
- **`HtmlPatchSurface` & Preview SVG Sanitization (`libs/html-host`):**
  - [x] Blocked dangerous tags (`script`, `iframe`, `object`, `embed`, `base`, `meta`, `link`), stripped `on*` / `srcdoc`, and rejected `javascript:`/`vbscript:`/`data:text/html` URLs in both `buildDomNode` and `setAttr`.
  - [x] Restricted `syncHeadFontsAndStyles` stylesheet links to validated URLs; HTML-escaped `title` in `htmlStageHost.ts` and `]]>` in `previewProvider.ts`; cleaned up `baseStyleEl` on `dispose()` and escaped `targetId` via `CSS.escape()` in `querySelector`.
- **`@dotwork/player` `behavior.js` Trust Gate & Shadowing:**
  - [x] Gated `behavior.js` loading (`libs/player/src/container.ts`, `player.ts`, `types.ts`, `index.ts`) behind `ScriptTrustPolicy` (`'refuse' | 'allow-verified' | 'allow-all'`) with SHA-256 verification, defaulting to `{ mode: 'refuse' }` (matching Swift's `DotworkScriptTrustPolicy`) so unverified bundles never execute JS in the host realm.
  - [x] Expanded shadowed host globals in `libs/code-runtime/src/behavior.ts` (`Function`, `navigator`, `location`, `parent`, `top`, `opener`, `frames`, `indexedDB`, `caches`, `Worker`, `process`, `require`, etc.) and documented the synchronous zero-DOM portability contract (if executing *untrusted* `behavior.js` without hash verification is ever required, add an async Worker/opaque-iframe runner as a follow-up).
- **Tauri Desktop & Web/Embed Designer Hardening:**
  - [x] Replaced `"csp": null` in `designers/dotwork-desktop/src-tauri/tauri.conf.json` with a strict CSP (loopback + Tauri protocols + `'wasm-unsafe-eval'`, zero arbitrary remote script/connect origins).
  - [x] Hardened Tauri IPC (`designers/dotwork-desktop/src-tauri/src/lib.rs`): restricted `gallery_create_from_attachments` `disk_path` to OS-verified `WindowEvent::DragDrop` paths or `projects_dir`, confined `gallery_delete_permanent` and `gallery_save` to canonicalized paths inside `projects_dir` or registered handles (`recents`/`archived`/`initial_open_path`), validated `render_module_id` against `[a-zA-Z0-9_-]+`, and added atomic sequence counters (`dotproj.<pid>.<seq>.tmp`).
  - [x] Restricted `?server=` in Embed Studio (`embedParams.ts`, `embedTarget.ts`, `EmbedStudioView.tsx`) and Web Designer (`designers/dotwork-web/app/src/main.tsx`) to same-origin or loopback (`127.0.0.1` / `localhost` / `::1` / `*.localhost`) and blocked path traversal in `/engines-esm/*`.
  - [x] Replaced wildcard `postMessage(..., '*')` in `designers/dotwork-desktop/src/embedTarget.ts` with explicit validated `parentOrigin` / referrer origin and extended Wall 24 in `scripts/check-walls.mjs` to scan `designers/`.

### Done when
Regression tests confirm Swift/Kotlin/React/HTML codegen neutralizes injection payloads, `HtmlPatchSurface` blocks script/event-handler/CDATA injection, `@dotwork/player` never executes untrusted `behavior.js` in the host window, Tauri builds with strict CSP + bounded IPC, and Wall 24 covers `designers/`.

---

## T43 — Cross-Backend GPU Parity & Resource Hygiene (Metal, WebGPU, WebGL2 & `@dotwork/player`) *(Landed)*
**Priority:** P1 · **Size:** L  
**Scope:** `libs/rust/dotwork-compiler/src/shader/portable_gpu.rs`, `libs/swift/Sources/DotworkPlayer/`, `libs/render-host/src/`, `libs/player/src/`

### Goal
Restore deterministic, leak-free 1:1 visual parity for `portable-gpu` and shader skins across Apple Metal, WebGPU, and WebGL2, and eliminate GPU/WASM/browser resource leaks across `render-host` and `@dotwork/player`.

### Requirements
- **Compiler ↔ Swift `portable-gpu` Bundle Contract:**
  - [x] Emitted `feedback: bool` and `feedbackFormat: Option<String>` on `CompiledPortableGpuPass` in `libs/rust/dotwork-compiler/src/shader/portable_gpu.rs` so Apple Metal receives feedback pass metadata.
  - [x] Made `ManifestHeader` decoding in `libs/swift/Sources/DotworkPlayer/DotworkBundle.swift` resilient to standard `interface` payloads lacking Brushwork `entities` (decodes Brushwork interface separately), honored `feedbackFormat`, and enforced `compSize == uncompSize` on STORED (`method == 0`) ZIP entries.
- **Swift Metal Rendering & View Lifecycle:**
  - [x] Fixed uninitialized VRAM reads in `DotworkPortableGpuRenderer.swift` and `DotworkMetalRenderer.swift` via per-texture `initialized` tracking (binding `clearTexture` until written); handled `feedback_resample` via `copyPipeline` on resize and capped `decodeTexture` dimensions at 4096px via `CGImageSourceCreateThumbnailAtIndex`.
  - [x] Enforced Metal's 16-sampler slot limit (`maxSamplerSlots = 16`), deduplicated `staticTextures` by `spec.id`, and fixed vertex attribute bounds validation to `attr.offsetBytes + attr.format.byteSize <= pass.instanceStrideBytes`.
  - [x] Wired `config.params`, `config.drivers`, `config.roles`, `config.sceneId`, and `config.cueTrigger` into `DotworkPortableGpuHostUIView` / `DotworkPortableGpuHostNSView` via shared `encodePortableGpuDocJSON`, paused the macOS 60 Hz timer when `!config.playing`, and respected `latestConfig?.playing ?? true` in iOS `DotworkHostUIView.didBecomeActive()`.
- **WebGPU & WebGL2 Parity + Resource Cleanup:**
  - [x] `libs/render-host/src/gpu/webgpu.ts`: replaced double-executed `passRes.pipelineOut` on `isFinal && targetObj` with a dedicated fullscreen `PRESENT_COPY_WGSL` blit pipeline presenting `targetObj.views[targetObj.read]` to `swapView`.
  - [x] `libs/render-host/src/gpu/portableGpu.ts`: reflected and bound every active sampler uniform via `gl.uniform1i(loc, unit)`, cleared both ping-pong FBOs in `clearOffscreen()` (with per-buffer `cleared` tracking + zero `clearTexture`), and freed partial WebGL textures/FBOs/shaders/programs/VAOs/buffers on error paths.
  - [x] `libs/render-host/src/gpu/gl.ts`: honored `ARTWORK_STATUS.feedbackClear` in `renderArena`, and capped `GlPool.programs` at 64 with LRU eviction calling `gl.deleteProgram`.
  - [x] `libs/render-host/src/skinHost.ts`: tracked monotonic `attachGen` per surface and freed superseded `PlayerWasmArtwork` and `WebGpuRenderer` instances across concurrent `applyDocument()` / `ensureInitialized()` / `attachGpuToSurface()` calls.
- **`@dotwork/player` Leak Fixes:**
  - [x] Revoked `URL.createObjectURL` blobs in `player.ts` and `engines/shader.ts`, tracked/closed owned `ImageBitmap`s and guarded async `setSlot` with `sessionDisposed` in `engines/shader.ts`, deduplicated `driverSubs` by driver `id` and removed `AbortSignal` listener on `dispose()` in `player.ts`, and replaced `container.innerHTML = ''` with `player.element.remove()` in `react.ts`.

### Done when
A multi-texture feedback `portable-gpu` test bundle renders matching output on Metal (`swift test`), WebGPU, and WebGL2 without double-stepping feedback or sampling `TEXTURE0`/garbage VRAM, and dispose/re-mount stress tests show zero leaked GPU/WASM/blob handles.

---

## T44 — Swift JSC Script Quarantine & `DotworkBrushworkWebView` Zero-Network Isolation *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/swift/Sources/DotworkPlayer/{DotworkGpuScriptHost.swift,DotworkBehaviorRuntime.swift}`, `libs/swift/Sources/DotworkBrushworkWeb/DotworkBrushworkWebView.swift`

### Goal
Ensure untrusted `portable-gpu` and `behavior.js` scripts on Apple platforms cannot break out of the JS harness, freeze `@MainActor` with infinite loops, or make external network requests from `DotworkBrushworkWebView`.

### Requirements
- [x] Eliminated raw `\(scriptSource)` IIFE string interpolation in `DotworkGpuScriptHost.swift` and `DotworkBehaviorRuntime.swift` via isolated function construction / separate evaluation (`eb7c2e9`).
- [x] Moved `DotworkBehaviorRuntime` execution off `@MainActor` onto a dedicated serial queue with runaway-script watchdog quarantine (`eb7c2e9`).
- [x] Added strict `dotwork-bundle:`-only CSP and `webView(_:decidePolicyFor:decisionHandler:)` blocking non-`dotwork-bundle` navigations in `DotworkBrushworkWebView.swift` (`eb7c2e9`).

### Done when
Swift tests verify an IIFE-breakout payload cannot access harness internals, a runaway script cannot freeze the main thread, and `DotworkBrushworkWebView` blocks external `fetch`/`WebSocket`/navigation attempts.

---

## T45 — Studio & UI State Consistency Pass (Virtual Layers, Variants, Doodle Lifecycle, Component Isolation & Light Theme) *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `libs/studio/src/`, `libs/ui/src/`

### Goal
Fix the functional regressions and visual/theme inconsistencies introduced in the recent Studio/UI wave (virtual layers, component variants, Doodle/Direct AI chrome, component isolation, and Light mode).

### Requirements
- **Component Isolation & Variants:**
  - [x] Fix Component Isolation `←` button (`LeftEntitiesPanel.tsx:71-86,876-881`) to deselect any selected inner layer when exiting explicit `editingComponentId` isolation so users aren't trapped into clicking twice.
  - [x] Make grouped `compVariant:*` toggles mutually exclusive in `RightPanel.tsx:350-358,428-481`, hide/wire Rename properly instead of dispatching a no-op Brushwork op, and pass the variant declaration name (not state name) to `removeVariant`.
- **Doodle & Escape Statechart Hygiene:**
  - [x] Guard `selectionReducer`'s `ui/escapePressed` (`selection/reducer.ts:295-315`) on `draft.session.doodleMode !== 'off'` so pressing `Escape` exits Doodle mode without also deselecting the active layer; dismiss `directOpen` in `StageChrome.tsx:85-108,396-402` when pressing `Escape` from the canvas.
  - [x] Handle `onPointerCancel`, `releasePointerCapture`, and `!isDoodleActive` mid-stroke abort in `ToolsLayer.tsx:594-681,718-735` so ghost strokes and live peer doodles never freeze on screen.
- **Export Modal, Commands & Multi-Scene Actions:**
  - [x] Guard `runCompile` in `SessionOverlays.tsx:172-260,778-785` against missing `exportArtifact`/`sessionClient` (no infinite spinner) and reset `codeModal.target` to `'react'` when switching away from a custom-export engine.
  - [x] Pass `st.stage.sceneIndex` into `resolvePcNodeByRuntimeId` in `deleteSelectedPcNode` and `duplicateSelectedPcNode` (`pcActions.ts:330-343`).
  - [x] Add `.catch()` handlers to both `compilePcFile` calls in `DotworkStudio.tsx:1538,1562`, wire missing callbacks (`focusDirectPrompt`, `focusFilesSearch`, `centerSelectedInCanvas`, `deleteSelectedPcNode`, `duplicateSelectedPcNode`) in `useImperativeHandle.executeCommand` (`DotworkStudio.tsx:1474-1486`), and switch peer cursors/live doodles in `Stage.tsx:130,149` from `peerAccentColor` to `peerNameColor`.
- **Virtual Layer Tree Integrity:**
  - [x] Recursively emit nested virtual descendants and deduplicate runtime layer IDs in `mergeRuntimeVirtualLayers` (`pcLayerTree.ts:981-1055`).
  - [x] Block AST drag-over/drop onto `layer.virtual` rows (`LeftEntitiesPanel.tsx:1145-1188`), clear `st.runtimeLayers` on page/scene switches (`stage/reducer.ts:193-213`), resolve virtual layer names in Chat chips & draft Comment pins (`RightPanel.tsx:1020-1030`, `selection/reducer.ts:227-231`), and dispatch a real canvas ID instead of synthetic `'ast:root'` on virtual visibility toggles (`LeftEntitiesPanel.tsx:112,1448-1452`).
- **Light Theme Parity & Dead CSS Cleanup:**
  - [x] Replace hardcoded light-on-dark hex values (`#e9d5ff`, `#fbcfe8`, `#a7f3d0`, `#ffffff`) in `libs/ui/src/styles/stage.css` and `RightDesignerPanel.tsx:1261,1279` with `--dw-*` theme tokens, and prune obsolete CSS rules (`.dw-direct-pill*`, `.dw-ink-strip`, `.dw-playtest-pills*`, etc.).

### Done when
Studio unit tests cover nested virtual layers, exclusive `compVariant` toggling, Escape single-layer unwind, and mid-stroke Doodle cancellation; Light & Dark modes pass visual contrast checks across toolbar, chips, and Inspector; `pnpm check:fast` is green.

---

## T46 — Lottie Custom Engine Hardening & `.pc` Override Reconciliation *(Landed)*
**Priority:** P1 · **Size:** M  
**Scope:** `examples/paperclip/engines/lottie/`, `libs/code-runtime/src/schemaKit.ts`, `libs/code-runtime/test/lottieEngine.test.ts`

### Goal
Fix playback cue triggers, Undo/AST override shadowing, `.lottie` ZIP decompression safety, `<Ring>` transforms, export fidelity, and `schemaKit` metadata edge cases in the Lottie custom engine.

### Requirements
- [x] Fix `onFireCue` marker pills (`engine.ts:485-516,1100-1116`, `controller.ts:115-126,326-383`): resolve `effectiveMarker = state.runtimeMarkerOverride ?? pb.marker` in `render()` and synchronize `runtime.marker` / `runtime.elapsedSeconds` in `lottieController.step` so marker pills work in both Design and Preview modes.
- [x] Reconcile/clear `runtimeHiddenLayers` (both `name` and `String(index)` keys) and `runtimeColorOverrides` whenever `.pc` updates (or let declarative `<Layer>`/`<ColorSlot>` take precedence in `renderer.ts:569-585,1066-1075`) so Inspector edits and `Cmd+Z` Undo are never permanently shadowed.
- [x] Fix `unpackDotLottie` / `inflateRawBytes` (`model.ts:717-811`): cancel `reader` and abort `writer` on 32 MiB limit errors (eliminating backpressure deadlock), inflate only `.json` entries, enforce total entry/aggregate byte caps, and verify `dataStart + compSize <= bytes.byteLength`.
- [x] Fix `<Ring>` resize/scale gestures (`engine.ts:655-711`) to update `width`/`height` consistently with `schema.json` and `model.ts:1102-1103`, and change `rawStart <= 1` to `rawStart < 1` (`model.ts:1700-1701`) so `Marker(start: 1)` doesn't jump to `doc.op`.
- [x] Bake `<Layer>` transform/paint overrides, `<TextSlot>` overrides, and Solid layer (`ty === 1`) colors in `exportLottieJson` / `packDotLottie` (`model.ts:1889-1946`).
- [x] Forward `provenance` for `arg.display === 'pills'` and scope `argKindByName` per element tag in `libs/code-runtime/src/schemaKit.ts:292-300,407-414`.

### Done when
`lottieEngine.test.ts` covers Design+Preview marker cues, virtual-layer hide/recolor + `Cmd+Z` undo, malformed/oversized `.lottie` archives without hanging, `<Ring>` resize, `Marker(start: 1)`, and full override baking on export.

---

## T47 — Low-Severity Edge Cases, LSP Range Safety & Repo Asset/Script Hygiene *(Landed)*
**Priority:** P2 · **Size:** S  
**Scope:** `libs/rust/paperclip-lsp/src/workspace.rs`, `libs/rust/dotwork-player-ffi/src/cabi.rs`, `libs/particle-shapes/src/card.js`, `libs/render-host/assets/modules/`, `scripts/build-surface-runtime.mjs`

### Goal
Clean up the remaining edge-case bugs, FFI micro-guards, build warnings, and stale asset/script paths surfaced during the repo health audit.

### Requirements
- [x] Normalized inverted incremental edit ranges (`start > end`) in `OpenDocument::apply_range_edit` (`libs/rust/paperclip-lsp/src/workspace.rs`) with unit test coverage.
- [x] Replaced `LAST_ERROR.with(...)` with `LAST_ERROR.try_with(...)` (with static empty C-string fallback) and added `len > isize::MAX as usize` guards before `slice::from_raw_parts` in `dotwork_player_preflight_json` and `dotwork_player_create_from_json` (`libs/rust/dotwork-player-ffi/src/cabi.rs`).
- [x] Removed duplicate `get holding()` getter in `libs/particle-shapes/src/card.js`.
- [x] Fixed `libs/render-host/assets/modules/currents-wgsl/shader.pc:19` (`shaders/main.wgsl` → `shaders/currents.wgsl`).
- [x] Fixed fallback package path in `scripts/build-surface-runtime.mjs:22` (`designers/dotwork-web/package.json` → `designers/dotwork-web/app/package.json`).

### Done when
LSP unit tests cover inverted ranges, `@dotwork/player` builds with zero esbuild warnings, `currents-wgsl/shader.pc` resolves its WGSL entry cleanly, and `pnpm check:all` passes.

---

## T48 — Universal Designer Capabilities Protocol (Engine Chrome + Selection Affordances) `[area: designer]`
**Priority:** Medium (P2 — Pull when triggered by real multi-engine usage) · **Size:** M · **Tags:** `area: designer`  
**Scope:** `libs/stage-protocol/src/{engine.ts,protocol.ts,schema.ts}`, `libs/code-runtime/src/{defineWebEngine.ts,schemaKit.ts}`, `libs/studio/src/containers/{Stage.tsx,RightPanel.tsx}`, `libs/ui/src/views/stage/{ToolsLayer.tsx,StageChrome.tsx}`

### Goal
Let rendering engines declaratively opt into universal Studio tools, handles, and chrome facets (e.g., on-canvas rotation, corner-radius handles, path editing, inline text editing, 3D orbit, guides/measurements) via concise capability flags + narrow universal contracts — keeping engines DRY and Studio's UX consistent while keeping Paperclip UI (`libs/ui` and `.pc` Studio chrome) 100% universal and engine-agnostic.

### Design Guardrails (Rule of 3 + Universal Paperclip UI)
- **Two capability scopes:**
  - **Engine / scope-level capabilities** (`EngineCapabilities`): govern which Studio chrome regions, modes, and viewport interactions exist for the active scope (`activeScopeTargetId`, stretching/shrinking cleanly across cross-target `<Mount>` boundaries).
  - **Selection / node-level capabilities** (`EngineSelectionManipulator.describeSelection` & `LayerNode.transformCaps`): govern which on-canvas handles and contextual tools activate for the currently selected node (`move`, `resizeBox`, `scale`, `rotate`, `cornerRadius`, `inlineText`, `pathEdit`, etc.).
- **Rule of 3 litmus test:** Only promote an interaction verb into the universal capability protocol when ≥ 3 distinct engines share the exact same interaction grammar. Engine-specific knobs stay data-driven in `schema.json` (rendered via generic Lego Inspector controls) or `canvasTools`.
- **No capability lies:** Extend `validateEnginePluginCapabilities()` so every declared capability flag is validated against an actual handler or semantic schema binding.
- **Trigger to start:** Pull incrementally when actively polishing a real multi-engine workflow (starting with the first concrete missing universal handle, e.g., `canRotate` across `html`, `svg-studio`, and `lottie`) rather than building a speculative taxonomy upfront.

### Requirements
- [ ] **First vertical slice (e.g., universal `rotate`):**
  - Extend `describeSelection` / `LayerNode.transformCaps` with `canRotate?: boolean` (and optional `rotationDeg?: number` / pivot) and add `{ kind: 'rotate', angleDeg, deltaDeg, phase, coalesceKey }` to `SelectionTransformGesture`.
  - Render one universal rotation handle + Shift-15° snapping + live degree HUD readout in `ToolsLayer` (zero engine-specific branching in `libs/ui`).
- [ ] **Optional zero-code semantic schema bindings (`schema.json` → `schemaKit` / `defineWebEngine`):**
  - Allow element args in `schema.json` to declare a universal semantic role (e.g. `"semantic": "transform.rotate"`, `transform.x/y/width/height/scale`, `cornerRadius`) so `defineWebEngine` automatically infers transform capabilities, reads live values, and synthesizes canonical `PcMutationOp` mutations with zero per-engine JS boilerplate.
- [ ] **Truthful capability validation & grouped facets:**
  - Group engine-level designer capabilities cleanly (transforms, viewport, playback, authoring) and validate parity in `validateEnginePluginCapabilities()`.

### Done when
At least three distinct engines (e.g., `html`, `svg-studio`, and `lottie`) opt into a shared universal canvas affordance (starting with `rotate`) with zero engine-specific branches in `libs/ui` / Studio chrome, backed by unit tests in `@dotwork/code-runtime` and `@dotwork/studio`, and `pnpm check:all` passes.

---

## T49 — Spatial Pointing Live E2E Verification for `Control`, `Layer`, `Region`, and Ephemeral `PreviewFrame` *(Landed)*
**Priority:** High (P1) · **Size:** S  
**Scope:** `libs/studio/src/session/attentionController.ts`, `libs/ui/src/views/panels/{LeftEntitiesPanel.tsx,RightDesignerPanel.tsx}`, `libs/studio/test/attention.test.ts`

### Goal
Verify and harden the remaining `TargetRef` kinds (`Control`, `Layer`, `Region`) and read-only `PreviewFrame` scrubbing live in Studio (building on the landed `Node`, multi-stop tour, `#hash`, ambient nudge, and Auto-Follow E2E coverage in `feat/spatial-pointing-auto-follow`).

### Requirements
- [x] **Inspector `Control` target:** Fire `session_point` with `{ kind: "control", id: ... }` and verify the right panel auto-opens to the Design tab, scrolls to `[data-testid="inspector-row-..."]`, and pulses cleanly without mutating the document.
- [x] **Layers tree `Layer` target:** Fire `session_point` with `{ kind: "layer", id: ... }` (including collapsed nested children) and verify the left panel expands ancestors, scrolls `[data-layer-id="..."]` into view, and pulses the row.
- [x] **Canvas `Region` pinpoint/box target:** Verify both normalized (`space: "norm"`) and world-pixel (`space: "world"`) 2-tuple `[x, y]` and 4-tuple `[x, y, w, h]` highlights render accurately under zoom/pan and clear cleanly.
- [x] **Ephemeral `PreviewFrame` (`scene` / `t` / `variant`):** Verify clicking `Show` previews the requested state/timestamp read-only (zero AST/file mutation) and clicking `← Back` restores the exact prior `sceneIndex` and playback state.
- [x] Add automated regression tests covering any DOM/scroll edge cases uncovered during live verification.

### Done when
All five `TargetRef` kinds (`node`, `region`, `layer`, `control`, `file`) and `PreviewFrame` pass live end-to-end verification in Studio with zero console errors, zero unintended document mutations, and exact `← Back` restoration.

---

## T50 — OS-Level `dotwork://` Deep-Link Registration & Desktop Window Routing `[area: designer]`
**Priority:** Medium (P2) · **Size:** S · **Tags:** `area: designer`  
**Scope:** `designers/dotwork-desktop/src-tauri/{tauri.conf.json,src/lib.rs}`, `designers/dotwork-desktop/src/App.tsx`, `libs/studio/src/session/attentionController.ts`

### Goal
Allow clicking `dotwork://session/<id>?...` deep links returned by `session_point` and `session_select` from external terminals (Claude Code, Codex, iTerm, Slack, docs) to focus the running Dotwork Desktop window and steer directly to the target without opening a duplicate instance.

### Requirements
- [ ] Register the `dotwork://` URL scheme in `designers/dotwork-desktop/src-tauri/tauri.conf.json` (and macOS `Info.plist` bundle config) using Tauri's deep-link / single-instance plugin.
- [ ] Forward incoming `dotwork://session/<id>?...` URLs from Rust (`open-url` / single-instance callback) to the active Studio webview, focusing the matching session window (or opening the session if not yet mounted).
- [ ] Route the incoming URL directly into `AttentionController.handleUrlNavigation(url)` so cold links share the exact same smart framing, beacon, and `← Back` restoration path as live MCP pointers.
- [ ] Add an integration test verifying `dotwork://` parsing + single-instance handoff behavior.

### Done when
Clicking a `dotwork://session/<id>?node=...` link from macOS Terminal or Claude Code focuses the running Dotwork Desktop window, switches to the target session/file if needed, and illuminates the target beacon with zero reload.

---

## T51 — Clean Up Pre-Existing `pnpm typecheck:dotwork` Errors on `main` *(Landed)*
**Priority:** Medium (P1) · **Size:** S  
**Scope:** `libs/studio/src/DotworkStudio.tsx`, `libs/studio/src/session/nativeSurfaceHost.ts`, `libs/studio/test/nativeSurfaceHost.test.ts`

### Goal
Resolve the 8 pre-existing TypeScript errors present on `main` (`b254a4d`) so `pnpm typecheck:dotwork` returns exit code `0` cleanly and acts as a reliable CI gate.

### Requirements
- [x] Fixed the pre-existing type mismatches in `libs/studio/src/session/nativeSurfaceHost.ts` and `libs/studio/test/nativeSurfaceHost.test.ts`.
- [x] Fixed the pre-existing type errors in `libs/studio/src/DotworkStudio.tsx`.
- [x] Verified `pnpm typecheck:dotwork` exits `0` across the workspace.

### Done when
`pnpm typecheck:dotwork` exits `0` with zero errors and `pnpm check:fast` passes.

---

## T52 — Native Apple (`SwiftUI` / iPadOS / macOS) Spatial Pointing & `dotwork://` Client Adapter `[area: designer]`
**Priority:** Medium (P2 — Pull when building the native Apple Designer shell) · **Size:** M · **Tags:** `area: designer`  
**Scope:** `libs/swift/Sources/DotworkPlayer/`, future native SwiftUI Designer shell

### Goal
Implement the native Apple client projection for the already-shipped platform-agnostic spatial pointing protocol (`VolatilePresenceFrame.pointer` over `WorkspaceChannel` + `dotwork://session/<id>?...` deep links) so macOS, iPadOS, and iOS native Designer apps get identical guided focus, multi-stop tours, and Auto-Follow with zero `WebKit`.

### Requirements
- [ ] Add Swift `Codable` models mirroring Rust `TargetRef`, `PreviewFrame`, `AttentionStop`, `PointerIntent`, and `PresencePointer`, plus a lossless `dotwork://` URI parser/encoder tested against the shared cross-language fixture vectors.
- [ ] Implement a native `SurfaceAttentionAdapter` consuming `WorkspaceChannel` `presence_volatile` frames and SwiftUI `onOpenURL` (`dotwork://`) events.
- [ ] Mirror the headless steering rules (`smartFraming` deadband/clamp/safe-insets, `FollowArbiter` doc-dwell/speaker-hysteresis/frame-0 touch yield, requester-scoped `show` vs. quiet `ambient` nudge pill, `← Back` view restore, and Auto-Follow toggle) in native SwiftUI + Metal overlays.

### Done when
A native SwiftUI/Metal client decodes live `session_point` pointers over `WorkspaceChannel` and cold `dotwork://` deep links with parity against `@dotwork/studio` (`PF6–PF10`), with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift test` passing.

---

## T53 — Paperclip Multi-Target Platform Fallbacks & Native iOS "Zero-Webbyness" Affordances (Prism UI Proof Point) *(Landed)*
**Priority:** High (P1 — Explore alongside Prism UI) · **Size:** M (Audit + Design Homework + Scoped iOS Prototype)  
**Scope:** `libs/rust/paperclip`, `libs/rust/paperclip-native`, `libs/rust/paperclip-html`, `libs/rust/dotwork-server/src/runners/swiftui.rs`, `libs/swift/Examples/DotworkIOSDemo/`, `docs/`

### Goal
Explore a clean **Shared Contract + Platform Specialization + Progressive Capability Fallback** model in Paperclip so one UI kit (**Prism UI**) can deliver an **unapologetically native iOS SwiftUI 6 experience** (zero webbyness, zero WebView, zero React Strict DOM) alongside **full-power Desktop Web & Mobile Web** — sharing typed contracts, tokens, and portable visual engines without degrading either platform to a lowest common denominator.

### Requirements
- [x] **Three-Layer Fallback Model (Design Homework):**
  - **Layer 1 — Token & Capability Fallbacks:** Semantic intent + target fallback chains in `tokens.pc` / styles (`glass` → iOS 26 `.glassEffect()` → `.ultraThinMaterial` → Web `backdrop-filter` → reduced-transparency solid; `continuous(r)` → SwiftUI `.continuous` → Chrome `superellipse(1.3)` → standard `border-radius`; Dynamic Type `Font.TextStyle` ↔ Mobile Web `17/22` ↔ Desktop Web `13/16`; SF Symbols ↔ Material Symbols; interruptible `.spring(duration, bounce)` ↔ CSS `linear(...)`).
  - **Layer 2 — Shared Component Contracts + Target Implementations:** One shared typed contract (`prop`s, `variant`s, `slot`s, tokens — also directly exportable to A2UI `catalog.json`) backed by platform-specialized implementations (`target swiftui`, `target html` desktop & mobile-web) with an explicit opt-in fallback chain — *never* silently translating arbitrary HTML/CSS into fake native views.
  - **Layer 3 — Portable Visual Engine Fallbacks:** Evaluate extracting Prism UI's standalone rendering/geometry engines (`Marker` in `src/components/Marker/shapes.ts`, GPU chart marks `dotGL`/`heatmapGL`/`streamGL`, and `Constellation`/`layoutGraph.ts`) into Dotwork engines with graceful renderer fallbacks (`Metal` → `WebGPU` → `WebGL2` → `SVG`/reduced-motion).
- [x] **Native iOS "Zero-Webbyness" Affordances (`paperclip-native`):**
  - Audit and specify first-class SwiftUI 6 affordances in `schema.rs` & `swift.rs`:
    - Real chrome & presentations: `NavigationStack` (collapsing large title + `.toolbar`), `.sheet` (detents), `TabView`, `.safeAreaInset`, `.scrollDismissesKeyboard(.interactively)`, `.refreshable`.
    - Real native controls (configured, not redrawn): `Button` (`buttonStyle`, `controlSize`, `tint`), `Toggle`, `Slider`, `Picker` (`.segmented`), `Menu`, `TextField`, `List` (`.insetGrouped`).
    - Apple geometry, typography & feel: `RoundedRectangle(..., style: .continuous)`, capsules/concentric radii, system materials, `1 / displayScale` hairlines, `Font.TextStyle` Dynamic Type, SF Symbols, `.contentTransition(.numericText())`, interruptible `.spring`, `.sensoryFeedback` haptics, `.swipeActions`, `.contextMenu`, 44pt hit targets.
    - Reactive `@Environment` theming for Prism UI's `v0.178.0` OKLCH token model (12 Page Colors × 12 Accents × Light/Dark + `surfaces.block` contextual token remapping).
- [x] **Prism UI Native iOS Proof Point (1:1 Benchmark):**
  - Benchmark against `fourthplaces/prism-ui`'s existing Expo/RSD Phone Template (**Feed**, **Story**, **Filters**, **Ask**) compiled from `.pc` → SwiftUI 6, running natively in iOS Simulator + live-streamed inside Dotwork Studio (`runners/swiftui.rs`), with an embedded pure-Metal `DotworkView` (`AgentThinking`) tinted by active Prism OKLCH tokens.

### Done when
The gap audit & fallback design homework are reviewed, open architectural calls (shared contract syntax, OKLCH `roots.json` → `tokens.pc` flow, `surfaces.block` in SwiftUI `@Environment`, and fallback policy) are settled, and a runnable native iOS Simulator prototype demonstrates zero-webbyness iOS feel alongside Web fallback parity from shared Prism UI tokens and contracts.

---

## T54 — Explore A2UI v1.0 Interop (Agent-Card Protocol & Paperclip Catalog Export) `[exploration]`
**Priority:** Medium (P2) · **Size:** S (Research + Decision Memo) · *Superseded / concretized by `T66` for Prism UI & Omono integration*  
**Scope:** `docs/agentic-canvas-capabilities-homework.md`, `libs/rust/paperclip`, `libs/code-runtime`, `libs/studio`

### Goal
Evaluate [A2UI v1.0](https://a2ui.org/) as both **(1)** a standard declarative wire protocol for cross-host interactive agent cards across Dotwork Studio, Mothership, and Omono, and **(2)** a Paperclip export target for authoring/maintaining multi-platform A2UI Component Catalogs (React, SwiftUI, Jetpack Compose).

### Questions & Exploration Areas
- [ ] **Agent-card wire protocol (`agentic-canvas-capabilities-homework.md` Family B / C / E):**
  - Evaluate adopting A2UI's **negotiated Component Catalogs** (`supportedCatalogIds`, `@catalogId` catalog mixing, `allowedParents`/`allowedChildren`, callable functions, and bundled LLM prompt instructions) instead of a bespoke widget protocol so Dotwork Studio (`dotwork/spatial`), Mothership (`core/cards`), Omono (`core/choices`), and external agents (Claude, Codex, Gemini, MCP Apps) interoperate cleanly with guaranteed plain-text fallback.
  - Evaluate adopting A2UI's **flat adjacency-list component stream** (`updateComponents`) + **isolated reactive JSON data model** (`updateDataModel` with RFC 6901 `@path` pointers and two-way bindings) for streaming pipeline progress, taste sliders, multi-take galleries, and approval cards without re-streaming full UI trees.
  - Assess A2UI **server-side macros** and **MCP Apps embedding** alongside Dotwork's `<Mount>` model for mixing native catalog widgets with sandboxed visual engines.
- [ ] **Paperclip → A2UI Catalog export (synergy with T53):**
  - Assess compiling `.pc` component contracts (`prop`s, `variant`s, `slot`s, inspector docco `@group`/`@min`/`@max`, and `tokens.pc`) into an A2UI `catalog.json` + LLM prompt instructions + native React / SwiftUI / Jetpack Compose renderer bindings.
- [ ] **Build vs. Adopt boundary:**
  - Confirm where A2UI stops and Dotwork's own protocols remain canonical (spatial pointing/doodling, AST mutations, 60fps GPU/motion engines, and `SURFACE_STREAM_PROTOCOL`).

### Done when
A short decision memo in `docs/` settles whether to adopt A2UI (full or subset) for cross-app interactive agent cards, whether to add a Paperclip `a2ui-catalog` export target, and any follow-up implementation tickets.

---

## T55 — Cross-Engine Computed Style & Cascade Provenance Layer (Runtime Calculation + Inspector Attribution) `[area: designer]`
**Priority:** Medium (P2) · **Size:** L · **Tags:** `area: designer`  
**Scope:** `libs/stage-protocol`, `libs/html-host`, `libs/live-bar`, `libs/rust/paperclip-native`, `libs/rust/dotwork-server`, `libs/studio`, `libs/ui`

### Goal
Build directly on top of the existing universal inspection contracts (`ComputedNodeState`, `InspectorControlProvenance`, `PcSourceMap`, and `LiveHitTarget`) so **both Dotwork Studio AND DWHMR (`<dotwork-design-bar>`)** always show what *actually rendered* — including undeclared system/browser defaults (e.g. `Times New Roman`, `box-sizing`, `<ul>` bullet/list padding, SwiftUI Dynamic Type / `@Environment` theme defaults, embedded React/Tailwind CSS) and *where* cascaded properties came from (Webflow-style origin colors + upstream attribution) — without bending `.pc` syntax to fight platform cascading rules.

### Requirements
- [ ] **Extend existing `@dotwork/stage-protocol` universal inspection contracts (zero parallel API):**
  - Extend `InspectorControlProvenance` (`libs/stage-protocol/src/protocol.ts`, which already has `'token' | 'variant' | 'mixin' | 'override' | 'prop' | 'default' | 'computed' | 'inherited' | 'animated'`) with `'global'` plus optional `sourceVirtId?: string` / `sourceRule?: string` for click-to-jump attribution.
  - Add optional `propertyProvenance?: Record<string, InspectorControlProvenance>` onto `ComputedNodeState` (`libs/stage-protocol/src/engine.ts`).
- [ ] **Honest 3-tier Web computed-style & cascade resolver (shared by `@dotwork/html-host` Studio & `@dotwork/live-bar` DWHMR):**
  - Expand live `getComputedStyle` extraction beyond the current 7 typography props + `width`/`height`/`opacity` to include undeclared `display`, `box-sizing`, `list-style`, UA `padding`/`margin`/`border`/`background`.
  - Resolve attribution cleanly in 3 honest tiers (never guessing from `getComputedStyle` alone):
    1. **Paperclip AST + live ancestor match:** Match against authored declarations and ancestor `slot { style }` / `style global "<target>"` rules (`el.matches(selector)` via `data-pc-id` / `PcSourceMap`) → exact `authored` / `inherited` / `global` provenance with clickable jump-to-source.
    2. **Cached `<tag>` UA baseline:** Compare against a clean cached per-tag User-Agent default probe → honest `default` (*"Browser default: Times New Roman"*).
    3. **External CSS / host overrides:** Values matching neither `.pc` nor UA baseline (e.g., Tailwind resets, third-party React widgets, `data-dw-src`) → honest `computed` (*"External CSS"*), never falsely blamed on Paperclip or the browser.
- [ ] **Honest native engine defaults & live geometry (`SwiftUI` & `Compose`):**
  - Because iOS/Android do not expose a runtime `getComputedStyle(view)` API, keep `ComputedNodeState` strictly honest by splitting **live-measured geometry** (from `.pcNode` / `Modifier.pcNode` bounds) from **resolved `@Environment` / system default tables** (Dynamic Type `.body` point sizes for active size category, `.tint`, Material3 `LocalContentColor` / `LocalTextStyle`).
- [ ] **Studio Inspector & Live Design Bar UX (`libs/ui`, `libs/live-bar`):**
  - Visually distinguish local authored, tokens, upstream `.pc` cascade, `style global` escapes, browser/system defaults, and external CSS in property label colors/tooltips, with click-to-jump to upstream source and 1-click quick-fixes for cascade smells (`style-global-escape`, `slot-non-ambient-style`).

### Done when
Dropping an unstyled text/list/button element or inspecting a live `.pc` component mounted inside a real host app (Tailwind / third-party React / SwiftUI) displays its real computed font, spacing, box model, and honest 3-tier cascade provenance in Studio and `<dotwork-design-bar>` with clear origin coloring and jump-to-source attribution — with zero changes required to `.pc` source files.

---

## T56 — Studio Visual Authoring for `public style` States & `slot` Ambient / `style global` Rules *(Landed)*
**Priority:** High (P1) · **Size:** M  
**Scope:** `libs/rust/paperclip/src/{inspect.rs,mutate.rs,source_map.rs}`, `libs/rust/paperclip-lsp`, `libs/stage-protocol`, `libs/rust/dotwork-server`, `libs/studio`, `libs/ui`

### Goal
Wire the newly landed Paperclip developer-unblocking syntax (`public style` 1-level nested states, `slot { style / style global }`, `prefer(..., fallback: ...)`, portable triggers `open`/`focusWithin`/`disabled`/`checked`, and `enter` transitions) into Studio's visual editing workflow with 1:1 Inspector parity — built cleanly on top of the universal `InspectorSection[]` + `PcSourceMap` contracts.

### Requirements
- [x] **AST inspection & invertible mutations (`inspect.rs` / `mutate.rs`):**
  - Added `global_styles` on `InspectedNode`, `Slot` ambient/`global` inspection, `inspect_style_mixin`, and 6 strictly invertible `MutationOp`s (`SetSlotStyleDecl`/`RemoveSlotStyleDecl`, `SetNodeGlobalStyleDecl`/`RemoveNodeGlobalStyleDecl`, `SetStyleMixinNestedDecl`/`RemoveStyleMixinNestedDecl`).
- [x] **`public style` Inspector view (`dotwork-server` / `libs/studio` / `libs/ui`):**
  - Added `GET /api/dotwork/sessions/{id}/pc/inspect-style`, clean discriminated union (`PcInspectedTarget`), Left Sidebar **Styles** section + `⌘P` mixin selection, and `PcStyleMixinInspector` (live preview swatch, `Used by N elements` blast-radius chip, scoped `+ State` pills for portable triggers + imported `public variant`s, reusing `PcPropertiesPanel` for declarations, `::pseudo`, and amber `Global Targets` with strictly invertible `SetStyleMixinNestedDecl` / `RemoveStyleMixinNestedDecl` undo/redo).
  - Extended `PcSourceMap` (`source_map.rs` + `libs/stage-protocol/src/liveInspect.ts`) with `styleMixins?: string[]` and `styleMixinReuseCounts` for DWHMR `<dotwork-design-bar>` → `/studio/` deep-links.
- [x] **`slot` styling Inspector view (`libs/ui` / `libs/studio`):**
  - Selecting a `slot` in Layers shows **Ambient Style** alongside the amber-badged **Global Targets** (`⚠ global "<target>"`) section backed by target-aware suggestions (`html`, `swiftui`, `compose`) and undoable mutations.
- [x] **Linter quick-fixes in Studio & LSP (`paperclip-lsp/src/actions.rs`):**
  - Added 1-click LSP code actions for `slot-non-ambient-style` (*Move `<prop>` to enclosing `<tag>`*) and `style-global-escape` (*Allow with `// pc-allow(style-global-escape)`*).

### Done when
Designers can author, preview, and undo/redo `public style` states and `slot` ambient/`global` styles visually in Studio (and jump directly from DWHMR `<dotwork-design-bar>` to a shared `public style` in `/studio/`) without hand-editing `.pc` code, and every state maps 1:1 to a flat Inspector pill.

---

## T57 — Jetpack Compose Motion Parity (`transition`, `enter` / `exit`, `blend`, Reduced Motion) *(Landed)*
**Priority:** Medium (P2) · **Size:** M  
**Scope:** `libs/rust/paperclip-native/src/compose.rs`, `libs/rust/paperclip-native/tests/`

### Goal
Bring `target compose` to full motion parity with `target html` (`@keyframes` / `@starting-style` / `prefers-reduced-motion`) and `target swiftui` (`.keyframeAnimator` / `.spring` / `.transition` / `accessibilityReduceMotion`).

### Requirements
- [x] Lower `transition a <-> b { duration; easing; motion: spring(...) }` into Jetpack Compose `animateColorAsState` / `animateDpAsState` / `animateFloatAsState` with `spring(...)` / `tween(...)` + `if (_pcReduceMotion) snap() else ...`.
- [x] Lower lifecycle `transition enter -> <state>` + `style variant enter` into `AnimatedVisibility(visible = ..., enter = fadeIn() + slideInVertically(...) / scaleIn(...), exit = ...)` with reduced-motion `snap()` fallback.
- [x] Lower `blend time` / `blend <prop>` into Compose `rememberInfiniteTransition` / `lerp(...)` keyframes (`.scale`, `.rotate`, `.offset`, `.alpha`) and omit blend-only states from manual params/overrides.
- [x] Respect Android reduced-motion / animator duration scale (`LocalContext` / `Settings.Global.ANIMATOR_DURATION_SCALE == 0f`) cleanly.

### Done when
The same `.pc` `transition`, `enter`, and `blend` declarations compile cleanly to Web CSS, SwiftUI, and Jetpack Compose with reduced-motion safety across all three platforms. *(Verified in `paperclip-native/tests/developer_unblocking.rs::compose_motion_parity_transitions_enter_visibility_blends_and_reduced_motion`.)*

---

## T58 — Guardrailed No-Code App Ecosystem (Dotwork + Tinker Tank `.machine` Circuit Board & Infra Lego Blocks) `[exploration]`
**Priority:** Medium (P2 — Horizon / outside immediate core scope) · **Size:** L (Design Homework + Architecture + Vertical Slice)  
**Scope:** `docs/`, `../tinkertank/state-machine-language/`, `libs/rust/paperclip`, `libs/studio`, `../shared`

### Goal
Explore a guardrailed, no-code / AI-directed application ecosystem pairing **Dotwork + Paperclip (`.pc`)** with **Tinker Tank's `.machine` state-machine circuit board** so people can build scalable multi-platform software without wrestling with "fuzzy infrastructure" — serving as a drop-in replacement for free-form vibe-coding tools by replacing unrestricted code generation with **compiler-enforced Lego blocks** (covering ~95–99% of app needs mechanically) plus **scoped, sensible escape hatches** for the last ~5%.

### Core Hypothesis & Architecture Pillars
- **Mechanical guardrails over prompt rules:** Instead of letting an LLM write arbitrary cross-wired code (`useEffect` / `@State` sprawl, tangled I/O, ad-hoc backend glue), the compiler enforces architecture by construction — keeping LLM context bounded and features strictly additive past screen 10.
- **Clean split between ephemeral & semantic state:**
  - **Paperclip (`.pc`) + Dotwork** own typed UI, tokens, layout, and 60fps ephemeral interaction/motion state (`variant`, `trigger`, `transition`, `blend`) across Web, SwiftUI, Compose, and GPU/Lottie engines.
  - **`.machine` circuit board** owns typed domain state slices, pure single-writer reducers, capability-injected side effects (`latest` / `queue` / `drop` concurrency + mandatory failure handling), and projected UI bindings (`reads` + `ui/*` intents).
- **Typed Capability Packs for "fuzzy infrastructure":** Package the error-prone infra layer (auth/permissions, persisted storage/migrations, realtime sync, durable jobs, budgets, typed AI calls, HTTP, clocks — building on domain-free primitives in `fourthplaces/shared` such as `durable`, `live-view`, `collab-guard`, `ai-client`, `budget`, `clock`) as pluggable, schema-declared capability blocks with zero-config local emulators for Studio preview.
- **Sensible escape hatches for the last ~5%:** Keep custom logic strictly scoped inside bounded slots (pure leaf reducer/effect scripts, custom capability adapters, or custom Dotwork `engines/<name>/` visual engines) so stepping outside defaults never requires ejecting or collapsing the guardrails around the rest of the app.

### Exploration Checklist
- [ ] **Design homework (`docs/`):** Run structured design homework enumerating user flows, the boundary between client vs. server/durable domains, capability pack schemas, and escape-hatch ergonomics.
- [ ] **Unified `.pc` ↔ `.machine` project graph:** Define how `.pc` components bind typed state projections and `ui/*` dispatchers to `.machine` domains, and how Studio clicks/scrubs circuit-board states directly onto live `.pc` artboards.
- [ ] **Sandboxed preview & deterministic replay:** Evaluate compiling pure `.machine` reducers to `.wasm` (enforcing zero-I/O purity at the Wasm boundary for instant live preview + `(initialState, eventLog[])` time-travel replay and automated AI self-verification in Studio, with native `XCFramework` / Swift / TS targets for production).
- [ ] **Full-stack "fuzzy infra" contract:** Prototype how a persisted/synced domain compiles wire/auth/sync glue automatically (e.g., over `live-view` + `durable`) vs. local client-only domains.
- [ ] **Litmus-test vertical slice:** Pick one concrete multi-screen app (CRUD + auth + realtime + AI) that typically rots in vibe-coding tools and validate the Lego block set + escape hatches end-to-end.

### Done when
A design homework doc and architecture spec settle the `.pc` ↔ `.machine` contract, the starter capability-pack set, and the scoped escape-hatch model, backed by a concrete vertical-slice plan (or follow-up implementation tickets) for Dotwork Studio.

---

## T59 — Studio Visual Designer UI for Universal `mode:`, `cornerShape` Smoothing, and Accessibility / Responsive Breakpoint Previews `[area: designer]`
**Priority:** Medium (P2) · **Size:** M · **Tags:** `area: designer`  
**Scope:** `libs/stage-protocol`, `libs/rust/paperclip/src/inspect.rs`, `libs/rust/dotwork-server`, `libs/studio`, `libs/ui`

### Goal
Expose the newly landed universal Paperclip v2 authoring primitives (`mode: t.block` / `mode: [t.dark, t.block]`, CSS Borders 4 `cornerShape: squircle | round`, `borderWidth: hairline`, `glass(blur:, fallback:)`, `select(...)`, and universal `viewport.*` / `container.*` / `system.*` queries) as first-class, Figma-intuitive controls inside Dotwork Studio's Design & Properties panels — so designers never have to hand-edit `.pc` code to assign Frame Modes, toggle Corner Smoothing, or preview High Contrast / Reduced Transparency / RTL / responsive breakpoints live.

### Requirements
- [ ] **Figma-style Frame Mode Dropdown (`mode: t.block` / `mode: [t.dark, t.block]`):**
  - Surface `modes` and `availableModes` (all `public variant`s backed by `token variant` blocks across imported token files) on `InspectedNode` / `@dotwork/stage-protocol`.
  - Render a **Mode** multi-select / dropdown in [PcPropertiesPanel.tsx](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/views/panels/PcPropertiesPanel.tsx) backed by Studio's existing invertible `SetElementArg` / `RemoveElementArg` mutations (`mode: t.block` or `mode: [t.dark, t.block]`) with live canvas and Inspector token remapping.
- [ ] **Corner Smoothing & Hairline Design Controls:**
  - Pair the existing numeric **Corner Radius** scrubber with a `Corner Smoothing` segmented toggle (`Round` | `Squircle`, writing `cornerShape: round` / `cornerShape: squircle`) while keeping `borderRadius` a pure `length` token.
  - Add a 1-click `Hairline` preset option in the **Border Width** control (`borderWidth: hairline`).
- [ ] **Glass Fill Popover Mode:**
  - Add a **Glass** tab alongside Solid/Gradient in the Fill picker (`ColorPickerControl.tsx` / `basicControls.tsx`) with a **Blur** numeric slider and **Fallback Color** token swatch writing flat `glass(blur: 20px, fallback: t.overlay)`.
- [ ] **Accessibility & Universal Breakpoint Preview Bar (`StatesSection.tsx` / Stage Toolbar):**
  - Add live preview toggles for portable OS preferences (**High Contrast**, **Reduced Transparency**, **Reduced Motion**, **RTL**) directly in Studio's States/Preview bar so designers can inspect and author `style variant highContrast | reducedTransparency | reducedMotion | rtl` across both Web and SwiftUI canvases.
  - Sync live artboard resize handles and device presets (**iPhone 390pt**, **iPad Split View 507pt**, **iPad Landscape 1024pt**, **Desktop 1440px**) with `viewport.width` evaluation in both `html-host` and the SwiftUI live-stream runner (`.paperclipViewport(...)`).
- [ ] **Multi-Target Interface Switcher (`implements api.*Props`):**
  - When inspecting a component implementing a shared `public type ...Props` interface, show an `implements <Props>` badge + 1-click **Target Switcher** (`Web` | `iOS` | `Android`) keeping shared prop/variant preview controls in sync and surfacing drift diagnostics inline in `InspectorDiagnosticsBar.tsx`.

### Done when
A designer in Dotwork Studio can assign `mode: t.block` from a dropdown, toggle `Squircle` corner smoothing, configure a `Glass` fill with fallback swatch, flip **High Contrast** / **RTL** / **iPhone ↔ iPad** device widths live on both Web and SwiftUI stages, and undo/redo every edit cleanly via invertible AST mutations.

---

## T60 — Zero-Friction Multi-Ecosystem Build Plugins & Legacy-to-`.pc` Importers (3-Minute Agentic Drop-In)
**Priority:** High (P1 — 2026→2027 Agentic Coding) · **Size:** L  
**Scope:** `libs/bundler-core`, `libs/vite`, `libs/next` *(new)*, `libs/swift`, `libs/android`, `libs/rust/paperclip-html`, `libs/rust/dotwork-cli`

### Goal
Let an autonomous coding agent or engineer drop Paperclip into *any* existing Web, iOS, or Android repository in one shot with zero manual `pc:build` plumbing, full production bundler parity, `.pc` DevTools source maps, and automated migration from existing UI code (Tailwind / React / HTML+CSS / Figma).

### Background
`@dotwork/vite` and `@dotwork/bundler-core` already provide dev-only `.pc` compilation and Draft Take HMR in Vite, but real-world adoption still hits friction across production builds, Next.js/Turbopack/Webpack, Xcode SwiftPM, Android Gradle, and migrating existing components. In an end-to-end agentic coding workflow (2026→2027), agents will only reach for Paperclip by default if installation and incremental migration take one clean command.

### Requirements
- [ ] **Production + Dev Web Bundler Plugins (`libs/vite`, `libs/bundler-core`, `libs/next`):**
  - [x] Graduate `@dotwork/vite` from dev-only to full production builds (`dotworkBuild` + `dotwork pc-compile` emitting `oxc`-transpiled ESM JS + extracted `?dotwork-pc.css` cleanly in `vite build`, proven with real Vite 7).
  - [ ] Ship `@dotwork/next` (Next.js App Router / Turbopack / Webpack) on top of `@dotwork/bundler-core` with sub-50ms HMR and `.pc` source maps pointing browser DevTools straight back to `.pc` lines.
- [ ] **Native Build-Tool Plugins (`libs/swift`, `libs/android`):**
  - Ship a SwiftPM build-tool plugin (`PaperclipBuildPlugin`) so Xcode compiles `.pc` → SwiftUI 6 automatically during build with inline diagnostics mapped to `.pc` lines.
  - Ship a Gradle plugin so Android Studio compiles `.pc` → Jetpack Compose automatically during build with incremental caching.
- [ ] **Zero-Lock-In Ejectable Output (`dotwork eject` / `paperclip-html` / `paperclip-native`):**
  - Ensure generated `.tsx`/`.css`/`.swift`/`.kt` code is cleanly formatted, readable, and idiomatic enough for teams (and agents) to eject or inspect without opaque runtime magic.
- [x] **Automated Legacy-to-`.pc` Importers (`dotwork import`):**
  - Landed deterministic CLI/MCP importers (`dotwork import`, `dotwork project`, `dotwork apply`, and MCP `dotwork_html_lens`) converting constrained HTML/JSX + Tailwind + CSS into tokenized `.pc` + `tokens.pc` with lossless `data-pc-id` round-tripping and strict lint verification. *(Figma importer remains a future follow-up.)*

### Done when
A coding agent can run a single install/init flow in an existing Vite, Next.js, Xcode SwiftUI, or Android Compose repo, import an existing Tailwind/React component into `.pc`, get live sub-50ms HMR + production builds with zero manual codegen steps, and pass full CI cleanly.

---

## T61 — Zero-Config Variant-Matrix Catalog & Deterministic Visual Regression Suite (`dotwork test`) *(Landed — Core)*
**Priority:** High (P1 — 2026→2027 Agentic Coding) · **Size:** L  
**Scope:** `libs/rust/paperclip/src/matrix.rs`, `libs/rust/paperclip-html/src/css.rs`, `libs/rust/dotwork-cli/src/{visual_matrix.rs,agent_cmd.rs,mcp_cmd.rs}`, `libs/studio`

### Goal
Turn Paperclip's static knowledge of every `component`, `prop` default, `variant`, `slot`, and `token variant` into a **zero-config Component Catalog and deterministic visual regression oracle** (`dotwork test`) — replacing Storybook + manual Playwright visual boilerplate while giving autonomous coding agents an objective visual verification loop on every UI change.

### Background
In full agentic coding (2026→2027), typechecks and unit tests cannot catch clipped mobile text, broken dark mode, unintended layout shifts, or contrast failures. Because Paperclip already knows every component's full state matrix statically, it can automatically render, inspect, and diff every visual state with zero `.stories.tsx` files.

### Requirements
- [x] **Static State-Matrix Enumeration (`libs/rust/paperclip/src/matrix.rs`):**
  - Statically enumerates every `public component` × declared boolean/exclusive `variant` states × primary document `token variant` themes (`light`/`dark`/`block`) × desktop & mobile (`390px`) viewports across any target (`html`, `swiftui`, `compose`, `dotwork/*`).
- [x] **Headless Chrome Matrix Renderer, Live Layout Oracle & Pure-Rust PNG Differ (`paperclip-html` + `dotwork-cli/src/visual_matrix.rs`):**
  - Renders self-contained, labeled multi-state HTML contact sheets (`emit_html_matrix_sheet`) inside exact-width `<iframe srcdoc>` tiles via local Chrome/Chromium `--headless=new` (~0.7s, zero Playwright/Node server).
  - Audits real browser layout per tile (`horizontalOverflow`, `overflowPx`, `clippedNodes`, `<44px` `smallTouchTargets`, `zeroSize`) and stamps crisp visual pass/warn badges directly onto the contact sheet.
  - Pure-Rust perceptual PNG diff engine compares against `.dotwork/snapshots/*.png` baselines (`dotwork test --visual [--update] [--threshold 0.05]`) and emits 3-up `Expected | Actual | Diff Heatmap` PNGs on regressions.
- [ ] **Zero-Config Live Component Catalog (`dotwork dev --catalog` / Studio):**
  - *(Follow-up)* Browse, search, and filter the full variant matrix interactively inside Studio's catalog view.
- [x] **MCP Visual Oracle & Inline Multimodal Return (`paperclip_verify(captureVisual: true)` + `dotwork_test_matrix`):**
  - Both `dotwork verify --visual` and standalone MCP `paperclip_verify({ captureVisual: true })` / `dotwork_test_matrix` return structured per-tile layout/snapshot diagnostics **plus** an inline `image/png` contact sheet so multimodal coding agents see every rendered state directly in-turn with zero Studio daemon required.

### Done when
Running `dotwork test --visual` (or calling `dotwork_test_matrix` / `paperclip_verify(captureVisual: true)` over MCP) on any `.pc` project automatically renders and verifies every component across its variant, theme, and breakpoint matrix with zero story files, flags pixel or layout regressions with actionable diagnostics + 3-up diff PNGs, and updates baselines deterministically.

---

## T62 — Make Paperclip the #1 Agentic UI Format (Closed Verify Loop, `dotwork add` Starter Kits & Tailwind/StyleX Benchmark) *(Landed)*
**Priority:** High (P1 — 2026→2027 Agentic Coding) · **Size:** L  
**Scope:** `libs/rust/paperclip`, `libs/rust/paperclip-native`, `libs/rust/dotwork-paperclip`, `libs/rust/dotwork-cli`, `libs/rust/dotwork-server/src/mcp.rs`, `docs/paperclip-llms.txt`, `benchmarks/agent-ui-eval/`

### Goal
Make Paperclip measurably the highest-taste, lowest-regression UI authoring format for frontier coding agents (Claude, Gemini, Codex) in 2026→2027 — so teams pull Paperclip into their stack specifically because autonomous agents produce dramatically better, token-faithful, cascade-free UI in `.pc` than in Tailwind or StyleX.

### Requirements
- [x] **Single-Call Closed Agentic UI Verify Loop (`dotwork_paperclip::verify` + `dotwork verify` + `paperclip_verify` MCP):**
  - Unified parse → workspace graph (including downstream callers) → schema discovery (built-ins + `engines/*/schema.json`) → project-configured lint (`dotwork.toml`) → bounded LLM slip normalizer (`paperclip::agent_assist::normalize_llm_pc_draft`) + deterministic `apply_safe_fixes()` → target lowering (`html`, `swiftui`, `compose`, `dotwork/skin`, `dotwork/brushwork`, custom engines) → Design System Report Card + exact host call-site snippets (`hostUsage`). Works identically headless via `dotwork mcp` / `dotwork verify` and live via `dotwork-server`.
- [x] **Universal Platform Linters & Clean Idioms (`paperclip`, `paperclip-native`):**
  - Added first-party `SwiftUiLinter` and `ComposeLinter` (`native-target-size`, `native-a11y-label`, `native-min-font-size`) registered alongside `HtmlLinter` in `dotwork_linter_registry()`, fixed `unused-import` false positives on `implements api.<Props>`, added surgical cross-language parse recovery hints (`diagnose_parse_error_hint`), and refreshed `pc-spec` / `docs/paperclip-llms.txt` to teach bare portable states (`style variant hover|focus|disabled|...`).
- [x] **Zero-Fragmentation Multi-Target Starter Kits (`dotwork add <primitive>` + `dotwork_kit_list` / `dotwork_kit_add` MCP):**
  - Shipped 11 strict-lint-verified primitives (`button`, `badge`, `card`, `input`, `select`, `tabs`, `dialog`, `popover`, `menu`, `toast`, `sheet`) across `html`, `swiftui`, and `compose` with zero-dep native HTML/ARIA React controllers, single-token-system binding onto any existing `tokens.pc`, and progressive `contracts.pc` (`implements api.<Name>Props`) on multi-target installs (all 33 primitive × target combinations verified at 0 errors & 0 warnings under `LintPreset::Strict`).
- [x] **Compressed Target-Adaptive Agent Context, 15ms Post-Edit Hook & Focused Coding MCP (`dotwork init --agent` / `dotwork agent sync`):**
  - Compresses arbitrarily large token files into a semantic role summary inside `.dotwork/AGENT.md` + non-destructively wires `.claude/skills/paperclip/SKILL.md`, `.cursor/rules/paperclip.mdc`, fenced `AGENTS.md`, `.mcp.json`, and a ~15ms Claude `PostToolUse` hook running `dotwork verify --fix --json` on edited `.pc` files; added `--profile coding` to `dotwork mcp` plus standalone `dotwork_agent_context` and `dotwork://paperclip/{spec,project-context}` resources.
- [x] **Two-Track Head-to-Head Agent Eval Suite (`benchmarks/agent-ui-eval/` + `pnpm test:agent-eval`):**
  - Shipped deterministic 5-axis grader + offline CI self-test (`--self-test`) + on-demand `--live --agent claude|gemini|codex` runner covering **Track 1 (Web Parity: Paperclip vs. Tailwind vs. StyleX)** and **Track 2 (Universal Multi-Target: Web + SwiftUI 6 + Jetpack Compose via real `dotwork verify --strict --json`)**.

### Done when
An agent using `dotwork init --agent`, `dotwork add`, and `paperclip_verify` / `dotwork verify --fix` reliably generates multi-screen light/dark/responsive UIs with zero lint/a11y/visual-matrix errors and outperforms Tailwind and StyleX baselines on the automated benchmark. *(Design homework: [paperclip-agentic-ui-homework.md](./paperclip-agentic-ui-homework.md); Architecture: [paperclip-agentic-ui-architecture.md](./paperclip-agentic-ui-architecture.md).)*

---

## T63 — Production Multi-Target Native Fidelity & Live Preview Parity (Web + iOS SwiftUI 6 + Android Compose)
**Priority:** High (P1 — 2026→2027 Agentic Coding) · **Size:** L *(Builds on landed T53 & T57)*  
**Scope:** `libs/rust/paperclip-native`, `libs/rust/dotwork-server/src/runners/`, `libs/swift`, `libs/android`, `libs/studio`, `libs/rust/dotwork-cli`

### Goal
Close the remaining gaps after T53's SwiftUI 6 proof point so autonomous agents building apps from one `.pc` design system ship **unapologetically native Web + iOS (SwiftUI 6) + Android (Jetpack Compose)** apps with real side-by-side live preview runners and CI-enforced zero cross-target drift.

### Background
T53 landed the three-layer fallback model and SwiftUI 6 zero-webbyness foundation, and T57 landed Jetpack Compose motion parity. However, `runners/swiftui.rs` still previews via a macOS AppKit `NSHostingView` (blocking iOS-only modifiers and linked `DotworkPlayer` Metal views), Android Compose lacks parity with T53's native chrome/theming/OKLCH affordances and has no live preview runner, and multi-target contract drift is not yet gated end-to-end across all targets.

### Requirements
- [ ] **Real iOS Simulator & Android Compose Live Preview Runners (`dotwork-server/src/runners/`):**
  - Add an iOS Simulator target mode to `runners/swiftui.rs` supporting iOS-only SwiftUI 6 modifiers (`.navigationBarTitleDisplayMode`, `.listStyle(.insetGrouped)`, `.topBarTrailing`, `.scrollDismissesKeyboard`) and linked `DotworkPlayer` Metal `DotworkView` surfaces.
  - Add a Jetpack Compose live preview runner so Studio and agents (`T61` / `T62`) can inspect true Web + iOS + Android renders side by side.
- [x] **Jetpack Compose Native Fidelity Parity (`paperclip-native/src/compose.rs`, `schema.rs`):**
  - Brought `target compose` to parity with T53's SwiftUI 6 affordances: reactive `CompositionLocal` multi-axis theming (`mode:` subtree remapping), OKLCH gamut-mapped `Color`, native Material 3 chrome & presentations (`TopAppBar`, `CenterAlignedTopAppBar`, `NavigationBar`, `NavigationBarItem`, `ModalBottomSheet`, `LazyColumn`, `OutlinedTextField`, `Switch`, `Slider`), Layer 1 `continuous()`/`concentric()`/`icon(sf:, material:)` lowering to `Icons.Rounded.*`, and real Android `Settings.Global.ANIMATOR_DURATION_SCALE` reduced-motion queries.
- [x] **CI & MCP Multi-Target Contract Drift Gate (`paperclip::contracts`, `dotwork check --targets`, `dotwork_check` MCP):**
  - Validates `implements <ContractProps>` completeness across all configured `[[paperclip.targets]]` (respecting valid fallback chains and rejecting circular or native-to-HTML fallbacks), flags missing platform implementations, prop/variant signature drift, missing `icon(sf:, material:)` keys, and uncovered `select(...)`/`prefer(...)` fallback branches before an agent merges code.
- [ ] **Portable Engine Fallback & Reactive Theme Binding Matrix:**
  - Formalize `Metal → WebGPU → WebGL2 → static SVG/calm` fallback declarations for mounted `DotworkView` / custom engines with automatic reactive theme-token binding across Web CSS vars, SwiftUI `@Environment`, and Compose `CompositionLocal`.

### Done when
A single `.pc` shared-contract kit compiles and previews cleanly across Web, real iOS Simulator (SwiftUI 6 + linked `DotworkView`), and Android Jetpack Compose with reactive multi-axis OKLCH theming, native controls/chrome, and `dotwork check --targets` enforcing zero cross-target contract drift in CI and MCP.

---

## T64 — Parallel "Shotgun" Multi-Agent App Synthesis (Contracts-First Fan-Out, HTML/TW Lens, `.machine` Vertical Slices & Live Conductor Studio) `[exploration]`
**Priority:** High (P1 — 2026→2027 Agentic Coding) · **Size:** L *(Builds on `T58`, `T61`, `T62` & `exp/agentic-zero-to-one` HTML/Tailwind Lens)*  
**Scope:** `docs/`, `libs/rust/paperclip`, `libs/rust/paperclip-html`, `libs/rust/dotwork-server`, `libs/rust/dotwork-cli`, `libs/studio`, `../tinkertank/state-machine-language/`

### Goal
Explore turning Dotwork + Paperclip (`.pc`) + Tinker Tank's `.machine` circuit board into a **parallel, "multi-threaded AI" full-app compiler** ("shotgun" synthesis) that generates coherent, visually editable, multi-target apps in ~10–20 seconds wall-clock — outclassing sequential single-LLM vibe-coding tools (Bolt.new, Lovable, v0) on speed, Day-2 maintainability, design craft, and Web + Native iOS/Android output.

### Core Hypothesis & Architecture Pillars
- **Contracts-First Skeleton → Parallel Vertical Slices (and Fractal `O(depth)` Fan-Out):**
  - **Stage 0 (Architect — 1 strong model, ~5–8s):** Locks taste (`tokens.pc` via `dotwork explore`), shared `styles.pc`, typed `contracts.pc` (`public type ...Props` enforcing props, variants, *and* `slot`s via `paperclip::schema`), `app.pc` Skeleton Shell with 1-line layout boundary rules per slot, a ~15-line HTML+Tailwind density/craft anchor, and (for full apps) the `app.machine` circuit board (`T58`).
  - **Stage 1 (Shotgun Fan-Out — N parallel `flash`/`flash_lite` workers):** Workers author constrained HTML+Tailwind (projected deterministically into `.pc` in `< 20ms` via `paperclip-html/src/lens.rs`) against their exact slice contract — scaling recursively (`App → Screens → Regions → ~30-line leaf widgets`) so wall-clock latency scales with tree depth rather than total app size. Only failing slices retry against the `< 20ms` contract/token gate + `0.7s` headless Chrome layout oracle (`T61`).
  - **Stage 2 (Visual Checker & Stitch):** Assembles verified slices into `app.pc`, renders one full contact sheet, and applies surgical `data-pc-id` lens patches to smooth cross-slice density or seam mismatches.
- **Full-Stack Parallelism via `.machine` + Dotwork/Mothership Walls (`T58`):**
  - Promote the battle-tested Dotwork/Mothership `check-walls.mjs` invariants (single writer per state slice, zero sideways domain imports, pure reducers, truth-of-origin effect namespaces with no silent catches, event liveness, stateless containers, pure dumb UI) into a tiny declarative `.machine` circuit board compiled initially to `@fourthplaces/machine`.
  - Every domain fans out **3 parallel workers simultaneously** — pure `.pc` UI view, pure single-slice reducer (`*.reduce.ts`/Rust→Wasm), and capability-scoped effect (`*.effect.ts`) — while **stateless containers & typed selectors/dispatchers are generated deterministically (0 LLM tokens)**.
  - Ephemeral 60fps UI/gesture state stays strictly in Paperclip (`variant`, `transition`, `blend`, audited kit primitives); durable semantic state lives in `.machine` with deterministic `(initialState, eventLog[])` replay and click-a-state live Studio preview.
- **Minimal, 100% UI-Native Paperclip & Hub Primitives (Zero Agent Syntax in `.pc`):**
  - **Component-scoped raw-source mutation:** Add `UpsertComponentSource { name, source }` (or component-scoped `dotwork_pc_stream`) addressed at `FieldPath` `pc/<file>/component/<Name>` (instead of whole-file `pc/<file>`) so N parallel participants can live-stream raw `.pc` / lens-projected components into the *same* `.pc` playground file with `reconciler.rs` commutative auto-merge and per-session undo.
  - **Canvas Sections + Auto-Flow (`@section("...")`):** Figma-style labeled canvas sections with automatic non-overlapping frame layout so parallel workers never stack artboards at `(0, 0)`.
  - **Readiness Status & Slot Boundary Docco:** `@status("stub" | "wip" | "review" | "ready")` and optional `@accepts` / layout-intent hints on `slot` — mapping 1:1 to Studio wireframe badges, Layers filters, and smart slot drop-zones while keeping locks, leases, and review threads strictly in `dotwork-server`.
- **Beyond 0→1 Speed — Speculative Taste, Progressive LOD & Live Conductor UX:**
  - **Speculative 4-Way Shotgun:** Spawn 4 competing visual interpretations of the *same* `implements` contract side-by-side on one `0.7s` contact sheet (or sibling canvas artboards), with 1-click contract-safe hot-swap or `data-pc-id` subtree cross-breeding.
  - **Progressive LOD Materialization:** `t=0.5s` clickable wireframe stubs → `t=3–6s` multi-nozzle streaming fill (`pc_stream_projector` + `lens.rs`) → `t=6–10s` concurrent specialist passes (states/a11y, motion/springs, SwiftUI/Compose native parity) preserved by `data-pc-id`.
  - **Live Conductor & Always-On Sentinels:** Watch N colored participant cursors build live on the multiplayer Studio canvas (`multiplayer-studio-blueprint.md`), click `FieldLock` mid-flight to protect approved tokens/components, drop a Room pin/doodle to cancel & re-fire *only* one slice (`requestCancel` + `thread.claim`), and attach lightweight background sentinels (responsive overflow, WCAG contrast, DRY extraction, native parity) to `WorkspaceChannel`.

### Exploration Checklist (Verified on `exp/shotgun-app-synthesis`)
- [x] **Experiment A — Timed Fractal Shotgun UI Benchmark (`Pulse`, `Ledger`, `PULSEBOX`, `Atelier No. 04`, `Lumen Pro iOS`):**
  - **Web (`Atelier No. 04`):** 4 parallel `flash_lite` slices in **3.0s** → single-process `dotwork import --batch --strict` in **33–36ms** (`4/4` pass, `100%` tokens, `0` mixin warnings) → `dotwork board` (`5/5` green) → zero-LLM `dotwork heal --fuzz` (`3 failed → 8/8 OK` across `320px`, 2× German, RTL, 135% zoom) → `esbuild` **22ms**.
  - **Native iOS (`Lumen Pro` — Swift 6 + Raw Metal `MTKView`):** 4 parallel `flash_lite` slices targeting `--target swiftui` in **2.0s** → `dotwork verify --strict` + `dotwork build --target ios` in **< 300ms** (`7/7` components, `4` live themes, `0` errors, `100%` tokens) → incremental `xcodebuild` + live iPhone 17 Pro Simulator launch in **~8s**.
- [x] **Experiment B — Speculative Multi-Way Design Shotgun (`Ledger` 4-way row skins + `PULSEBOX` 3-way hardware pad skins + `Lumen Pro` 4-theme native iOS Studio Lab):**
  - 3 competing `flash_lite` skins implementing one locked `api.*Props` contract generated in **2–3s flat**, gated in **60–63ms**, hot-swapped live mid-session with zero errors.
- [x] **Experiment C — Full-Stack `.pc` + `.machine` Shotgun Proof (`Pulse`, `Ledger`, `PULSEBOX`):**
  - Minimal `.machine` compiler enforcing Dotwork/Mothership walls + deterministic zero-token container emission + exact `(initialState, eventLog[])` replay & live Time-Travel scrubber (`13` parallel `flash_lite` UI + logic workers in `7.0s` wall-clock on `PULSEBOX` with real WebAudio 808+303 synthesis).
- [x] **Layer 1 Core Rust Primitives Built & Tested (`71/71` core tests + `7/7` `paperclip-native` + all 24 repo walls green):**
  - `MutationOp::UpsertComponentSource` (`pc/<file>/component/<Name>` `FieldPath` with algebraic undo/redo in `paperclip/src/mutate.rs`).
  - Element- and CSS-property-level 3-way AST merge (`merge_component_3way` inside `merge_pc_documents` in `paperclip/src/graft/merge.rs`) so concurrent Studio Designer + AI worker edits to the *same component* converge with 0 conflicts (Designer wins on exact property collision).
  - `< 20ms` Zoom-0 Live AST Map (`synthesize_live_ast_map` + `dotwork map`) with `workspaceHash`, `usedBy` reverse edges, and per-component FNV-1a checksums.
  - 6 high-craft `paperclip-html` compiler fixes (role-safe dark-hex protection, `font-mono`/`font-serif` preservation, proportional micro-font snapping, arbitrary CSS grids + `<button>` resets, HTML entity decoding, blockified flex-`<span>` lint) + directional SwiftUI padding lowering (`paddingInline`/`paddingBlock`/`paddingTop/Left/...`) in `paperclip-native/src/swift.rs`.
- [ ] **Production Rollout — Wave 1 (Clean 5-Module PR Stacked on PR #36 `exp/llm-to-pc-turbo` Waves A/B/C):**
  - Wait for PR #36 (`--batch`/`--bundle`, `StyleMixinCatalog`, `dotwork heal --fuzz`, `dotwork board`, Wave A/B/C art-grade + Liquid Glass + `surface`/`bleed`) to land on `main`, then rebase and open one clean, zero-overlap Rust core PR containing **only** our 5 non-overlapping modules:
    1. `paperclip/src/graft/merge.rs` — `merge_component_3way` element/property-level 3-way AST merge.
    2. `paperclip/src/mutate.rs` — `MutationOp::UpsertComponentSource`.
    3. `dotwork-paperclip/src/agent_context.rs` + `dotwork-cli/src/agent_cmd.rs` — `dotwork map` Zoom-0 Live AST Map.
    4. `paperclip-native/src/swift.rs` — SwiftUI directional padding lowering.
    5. Clean module decomposition of `paperclip-html/src/import/` (`mod`, `catalog`, `html_parser`, `tailwind`, `emit`) + `dotwork-cli/src/import_cmd/` (`mod`, `batch`) + remaining craft guards (role-safe dark-hex, proportional micro-font snap, HTML entities, CLI `--implements`/`--variants`).
  - Gate: full `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`.
- [ ] **Production Rollout — Wave 2 (`dotwork-server` Live Engine & Deterministic Orchestrator):**
  - Expose `dotwork_map`, `dotwork_import_batch`, `dotwork_heal`, `dotwork_board`, and live `merge_component_3way` projection directly via `dotwork-server` MCP + Studio `LiveSession` backed by a **warm persistent Chromium CDP pool** (`~150ms` incremental visual audit vs. ~2s cold boot).
  - Add a deterministic code orchestrator (`map → 1.5-hop contract stream → parallel flash_lite → batch import → warm heal`) eliminating chat-turn overhead permanently.
- [ ] **Live Conductor Studio UX & Reactive Sentinels:** Prototype multi-cursor shotgun streaming on the live Studio canvas with mid-flight `FieldLock` protection, pointer-down commit buffering / Ghost Take previews, pin-to-steer single-slice cancellation, and always-on sentinels (responsive overflow, WCAG contrast, DRY extraction).

### Done when
(1) Wave 1 (5-module unified Rust core stacked cleanly on PR #36) passes full `pnpm check:all` and merges to `main`, and (2) Wave 2 wires `dotwork_map`, warm-CDP `dotwork_heal`/`dotwork_board`, and live `merge_component_3way` into `dotwork-server` + Studio for real-time 2–10s collaborative Web & native iOS/Android UI synthesis and Day-2 editing.

---

## T65 — Paperclip Native Template Boundary Exploration (`each`, Named Native `insert`/`slot`s, Interactive Previews & Native Craft) `[experiment]`
**Priority:** Low (P3) · **Size:** M · **Tags:** `experiment`, `priority: low` *(Builds on `0cd47c2` Unconstrained Native Core & `T63`)*  
**Scope:** `docs/`, `libs/rust/paperclip`, `libs/rust/paperclip-native`, `libs/rust/paperclip-html`, `libs/rust/paperclip-lsp`, `libs/studio`

### Goal
Define crisp, Occam's-razor boundaries between **Paperclip (`.pc` visual templates)** and **host code (`.tsx` / `.swift` / `.kt` logic)**, and explore the highest-leverage template & native-codegen capabilities needed so real Web, iOS (SwiftUI 6), and Android (Jetpack Compose) apps feel effortless to design visually and wire in code.

### Design Principle (Non-Negotiable)
- **Zero conditional rendering in `.pc`:** All application logic—`if`/`else` branching, loading/empty/error states, data fetching, filtering, routing, and state machines—lives strictly in code (`script(...)` controllers or host callers).
- **Pure visual template responsibility in `.pc`:** `.pc` owns layout, design tokens, visual variants, named slots, native chrome, and (under exploration) pure declarative collection repetition (`each`), keeping every `.pc` node 100% statically inspectable, visually editable in Studio, and cleanly round-trippable through 3-way AST merge.

### Exploration Tracks
- [ ] **Track 1 — Declarative `each` Template Node (`ChildNode::Each`) vs. Pure `slot` Pattern:**
  - Compare Option A (zero DSL change: named `slot`s + `LazyListScope` slots on Compose, caller owns `ForEach`/`items`/`.map`) vs. Option B (one pure template node `each item in items { ... }` with zero expressions/conditionals).
  - Design the Studio visual-editing story for `each`: how canvas renders concrete editable sample rows (e.g. default/preview fixture items or inline fallback preview children), how click-to-select provenance maps back to the single template AST subtree, how `key` / `Identifiable` stays clean across React/SwiftUI/Compose, and how `paperclip::graft::merge` + LSP autocomplete handle `item.<field>` typing.
- [ ] **Track 2 — Named Native `insert` Modifier & Chrome Slots (Zero DSL Change):**
  - Lower existing `ChildNode::Insert` (`insert <name> { ... }`) natively instead of ignoring it on SwiftUI/Compose:
    - **SwiftUI:** `insert toolbar`, `insert sheet`, `insert popover`, `insert contextMenu`, `insert overlay`, `insert background`, `insert swipeActions` → native `@ViewBuilder` view modifiers.
    - **Compose:** `insert topBar`, `insert bottomBar`, `insert fab`, `insert actions`, `insert leadingIcon`, `insert trailingIcon`, `insert supportingText` → native Material 3 named composable lambda parameters (`Scaffold`, `TopAppBar`, `OutlinedTextField`, etc.).
- [x] **Track 3 — Multi-Named Component `slot`s (SwiftUI & Compose) *(Core Landed; `LazyListScope` Follow-Up)*:**
  - Upgraded `swift.rs` and `compose.rs` to full multi-named component `slot`s (`slot header`, `slot body`, `slot footer`, preserving single-slot `Content: View` / `content` ergonomics and guarding Swift `View.body` shadowing -> `bodyContent`), proven with real Apple `xcrun swiftc -typecheck -swift-version 6`. *(Remaining follow-up: native `LazyListScope.() -> Unit` when a `slot` sits directly inside `LazyColumn`/`LazyRow`/`LazyVerticalGrid`.)*
- [ ] **Track 4 — Interactive `#Preview` / `@Preview` State Harnesses (Zero DSL Change):**
  - Emit lightweight `@Previewable @State` (SwiftUI 6) and `remember { mutableStateOf(...) }` (Compose) preview wrappers so `TextField`, `Toggle`/`Switch`, `Slider`, and `Picker` controls are immediately interactive in Xcode and Android Studio previews without hand-written glue.
- [ ] **Track 5 — Real Kotlin / Jetpack Compose Compiler Verification in Local & CI Tests:**
  - Wire `kotlinc` / Compose compiler verification alongside our existing macOS & iOS Simulator `swiftc -swift-version 6` tests so Compose codegen has the same real-compiler guarantee as SwiftUI.
- [ ] **Track 6 — High-Craft Native Platform Primitives Audit (Zero DSL Change):**
  - Audit remaining real-world mobile polish gaps that make generated apps feel indistinguishable from hand-crafted iOS/Android: safe-area insets & keyboard avoidance (`ignoresSafeArea` / `imePadding` / `WindowInsets`), Dynamic Type / font scaling (`@ScaledMetric` / `sp`), native haptic feedback cues on interactions, SF Symbols / Material icon weights & rendering modes, and navigation route/sheet presentation ergonomics.

### Done when
A short design homework doc (`docs/paperclip-template-boundary-homework.md`) settles the `each` vs. `slot` decision with concrete Web + SwiftUI + Compose examples and Studio canvas UX, and tracks 2–6 are prioritized into scoped implementation waves.

---

## T66 — Opinionated Generative UI Architecture (Paperclip Contracts → Curated A2UI v1.0 Catalogs for Prism UI & Omono)
**Priority:** Medium (P2) · **Size:** M · **Tags:** `priority: medium`, `a2ui`, `generative-ui` *(Builds on `T53` & `T54`)*  
**Scope:** `libs/rust/paperclip/src/a2ui.rs`, `libs/rust/dotwork-cli`, `examples/prism-phone`, shared `@fourthplaces/a2ui` runtime shell (Web + SwiftUI), kit-level catalog adapters (`@prism/a2ui-catalog`, `@omono/a2ui-catalog`), `libs/studio` (optional fixture preview)

### Goal
Establish a clean, layered integration between **Paperclip** (build-time multi-target UI compiler), **opinionated design systems** (**Prism UI** and **Omono's calm kit**), and **A2UI v1.0** (runtime generative UI wire protocol) — so agents in Omono, Prism, Mothership, and Dotwork Studio can stream native, on-brand, contrast-proved generative UIs across Web and SwiftUI without leaking A2UI runtime concerns into Paperclip core.

### Core Architectural Boundary (Keep Paperclip Pure)
1. **Layer 1 — Authoring (`Paperclip` + Dotwork Studio):** Pure build-time UI compiler. Zero A2UI syntax, wire state, or RPC concepts inside `.pc`. Authors opinionated kits (`tokens.pc`, `public type ...Props` contracts, `web/*.pc`, `ios/*.pc`, `compose/*.pc`, and portable `<Mount>` visual engines) and emits native Web/SwiftUI/Compose packages plus clean contract reflection metadata.
2. **Layer 2 — Curated Catalog Adapter (Per-Kit Bridge, outside Paperclip core):** Thin adapter per design system (e.g., `@prism/a2ui-catalog`, `@omono/a2ui-catalog`) exposing an explicit allowlist of high-level, taste-locked components to LLMs — emitting spec-valid A2UI v1.0 `catalog.json` + LLM `instructions`, hiding host-injected props (e.g., Prism OKLCH `accentHex`/`groundHex` on `AgentThinkingBannerProps`), and binding `@path` data pointers, slots (`Child`/`ChildList`), two-way form bindings, and `userAction` callbacks onto compiled Paperclip components.
3. **Layer 3 — Shared A2UI v1.0 Runtime Shell (`@fourthplaces/a2ui` + Swift package):** One small, reusable runtime shared across host apps managing surfaces (`createSurface`/`deleteSurface`), reactive JSON Pointer data store (`updateDataModel`/`@path`), flat adjacency-list composition (`updateComponents`), action/RPC dispatch (`userAction`/`@call`), and automatic plain-text fallback.
4. **Layer 4 — Host Apps (`Omono`, `Prism`, `Mothership`, `Dotwork Studio`):** Each host advertises `supportedCatalogIds` fitting its surface (`omono/calm-v1`, `prism/editorial-v1`, `mothership/huddle-v1`, `dotwork/spatial-v1`) and injects its own active theme environment (e.g., Prism's 12×12 OKLCH Page × Accent × Dark mode).

### Requirements
- [ ] **Spec-accurate A2UI v1.0 contract export (`libs/rust/paperclip/src/a2ui.rs` & `dotwork build --a2ui`):**
  - Align the prototype `a2ui.rs` output with the real A2UI v1.0 catalog schema (`protocolVersion: "1.0"`, `instructions`, component schemas using `DynamicString`/`DynamicNumber`/`DynamicBoolean`/`Child`/`ChildList` so props accept literals or `@path`/`@call`, `allowedParents`/`allowedChildren`, explicit `functions` map with `allowedCallers`/`requiresUserActivation`, UAX #31 names, and no catalog-level `theme`).
  - Support a neutral contract manifest or explicit allowlist + hidden/host-injected prop configuration so kits never blindly expose internal components or raw theme-color props (`accentHex`/`groundHex`) to LLMs.
- [ ] **Two-tier opinionated catalog pattern for Omono & Prism UI:**
  - **Tier 1 (~10–15 high-level semantic blocks):** Taste-locked Paperclip/Prism components (`FeedStoryCard`, `StoryCallout`, `FilterChip`, `ChoiceCard`, `ComparisonMatrix`, `MetricStrip`, `ConfirmGate`, `AgentThinkingBanner`) so agents never burn tokens assembling generic raw `Row`/`Column`/`Text` trees.
  - **Tier 2 (~4–5 restrained layout primitives + 1 escape hatch):** Token-bound `Stack`/`Grid`/`Section`/`Tabs` plus a single sandboxed escape-hatch component (Dotwork `<Mount>` visual engine or MCP App frame) for genuinely bespoke interactive visualizations outside the catalog.
- [ ] **Minimal shared A2UI v1.0 subset runtime spike (`@fourthplaces/a2ui`):**
  - Implement the core v1.0 subset (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`, `userAction`) in React first (with SwiftUI parity planned next) and bind 5–6 real Prism UI / Omono components as an end-to-end generative UI proof point.
- [ ] **Dotwork Studio catalog QA hook (optional follow-up):**
  - Allow previewing sample A2UI JSONL surface fixtures against a live `.pc` catalog inside Studio across Prism's 12×12 OKLCH palettes, Dark mode, Dynamic Type, and mobile/desktop viewports.
- [ ] **Preserve hard protocol boundaries:**
  - Keep spatial pointing/doodling, `.pc` AST mutations, and 60fps GPU/Metal/Brushwork streams (`SURFACE_STREAM_PROTOCOL`) strictly on Dotwork's native protocols rather than forcing them into A2UI.

### Done when
`a2ui.rs` emits spec-valid A2UI v1.0 catalog metadata without adding any A2UI concepts to `.pc` syntax, a curated 5–6 component Prism UI / Omono catalog adapter renders streaming A2UI v1.0 payloads natively via the shared `@fourthplaces/a2ui` runtime shell with host-injected OKLCH theming and plain-text fallback, and the final boundary is documented for Mothership & Dotwork Studio reuse.

---

## T67 — Omono A2UI v1.0 Playground & Rust-First Runtime Spike (`omono/calm-v1`)
**Priority:** Medium (P2) · **Size:** S–M · **Tags:** `priority: medium`, `a2ui`, `omono`, `rust`, `spike` *(Builds on `T66`)*  
**Scope:** Omono calm kit `.pc` contracts, `dotwork build --lib --a2ui`, pure zero-I/O Rust A2UI crate (`libs/rust/dotwork-a2ui` or equivalent), Omono Rust backend streaming endpoint + rich/plain-text client playground

### Goal
Give **Omono** a small, self-contained playground to test A2UI v1.0 end-to-end with a **100% Rust backend** and evaluate whether A2UI's curated catalog + JSONL streaming model feels right for Omono's calm workspace chat before committing to broader rollout across Unplug (Prism UI) and Mothership.

### Why Omono First
- Omono has the smallest, cleanest surface vocabulary (`ChoiceGroup`, `ConfirmGate`, `SummaryCard`, `StatusBanner`, plus `DotworkSurface` for `omono-icon-wgsl`) and a strict calm aesthetic where unconstrained LLM HTML/UI is unacceptable.
- Omono spans both rich UI drawers and minimal/CLI text surfaces, making it the best testbed for A2UI's negotiated `supportedCatalogIds` (`["omono/calm-v1"]`) and automatic plain-text fallback.

### Requirements
- [ ] **Author a tiny `omono/calm-v1` Paperclip contract set (zero `.pc` DSL changes):**
  - Define 5 calm Tier-1 contracts (`ChoiceGroupProps`, `ConfirmGateProps`, `SummaryCardProps`, `StatusBannerProps`, `DotworkSurfaceProps`) + 2 restrained Tier-2 layouts (`Stack`, `Section`).
  - Export `a2ui/catalog.json` purely in Rust via `dotwork build --lib --a2ui --a2ui-allow ... --a2ui-hide-prop ...` (hiding host-injected theme props so the LLM cannot invent colors).
- [ ] **Pure zero-I/O Rust A2UI v1.0 core (`dotwork-a2ui`, optional FFI/WASM):**
  - Implement the A2UI v1.0 JSONL envelope validator, RFC 6901 JSON Pointer store (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`), budget-bounded adjacency-list tree resolver, fail-closed `allowedParents`/`allowedChildren`/`allowedCallers` guards, and plain-text renderer in pure Rust — so Omono's Rust backend, CLI/minimal surfaces, native SwiftUI (via FFI), and Web share one single source of truth instead of duplicating logic in TypeScript.
- [ ] **End-to-end Rust backend ↔ Omono playground loop:**
  - Wire a simple Rust `axum` SSE/WS (or stdio) endpoint that puts `a2ui/catalog.json` in the LLM prompt/tool schema, validates/streams A2UI JSONL lines to the client, and handles incoming `userAction` events (`choiceSelected`, `confirmAction`, etc.) to push incremental `updateDataModel` patches.
  - Exercise both a **rich Omono drawer** (host-injected calm theme + compiled Paperclip components + optional `omono-icon-wgsl` `DotworkSurface`) and a **minimal/CLI text surface** (automatic plain-text degradation when unknown components arrive).
- [ ] **Go / No-Go evaluation memo:**
  - Measure LLM adherence to `omono/calm-v1` `catalog.json`, token/latency overhead vs. plain JSON tool calls, incremental `updateDataModel` responsiveness, and ergonomics of native SwiftUI/Rust rendering to decide whether to expand to Unplug (`prism/editorial-v1`) and Mothership (`mothership/huddle-v1`).

### Done when
Omono can stream live A2UI v1.0 JSONL from a Rust backend into a curated 5-component `omono/calm-v1` playground (with round-trip `userAction` → `updateDataModel` patching and automatic plain-text fallback), backed by a clear Go/No-Go recommendation for Unplug and Mothership.

---

## T68 — Live AI Canvas Cursors, Screen-Aware Presence & Multi-Mode Swarm Run Settings (Pen.dev Parity) `[area: designer]` *(Landed — Core)*
**Priority:** Low (P3) · **Size:** M · **Tags:** `priority: low`, `area: designer`, `agentic`, `swarm` *(Builds on `T64`, `observe.rs`, `shotgun.rs` & `ToolsLayer.tsx`)*  
**Scope:** `libs/rust/dotwork-server/src/sessions/presence.rs`, `libs/rust/dotwork-server/src/sessions/shotgun.rs`, `libs/rust/dotwork-server/src/designer.rs`, `libs/rust/dotwork-server/src/mcp.rs`, `libs/studio`, `libs/ui`

### Goal
Give Dotwork Studio the visual co-presence and parallel agent controls popularized by Pen.dev (`docs.pen.dev`): visibly gliding AI cursors driven by live scene-graph awareness (zero extra LLM pixel-math tokens) and user-configurable parallel swarm modes (**Divide & Conquer**, **Separate Versions**, and **Explore Variations**).

### Background
Dotwork already ships ~85% of the underlying primitives:
- **Screen awareness (`observe.rs`):** `StudioFocus` already streams `active_pc_path`, `selected_entity_ids`, `viewport`, `rects` (live normalized bounding boxes), `live_ui` (spatial ARIA + `data-pc-source` screen map), `cursor`, `gesture_path`, `perf`, `runtime_errors`, and `preview_png`.
- **Multiplayer cursor rendering (`Stage.tsx` + `ToolsLayer.tsx`):** Already renders `peerCursors` (with `🤖` agent badges and Figma-style `cursorChat` pills) and `peerSpotlights` whenever `peer.focus.cursor` is populated.
- **Divide-and-Conquer parallel synthesis (`shotgun.rs` / `dotwork_shotgun`):** Already streams an Architect NDJSON blueprint and fans out up to 16 parallel fast-tier workers (`agent:shotgun-worker-{idx}`) onto ghost artboards at `@frame(x, y, w, h)` with 30fps live slice streaming.

What is missing is wiring synthetic agent cursor coordinates into `set_agent_focus_connection` + Shotgun workers, and exposing Pen.dev-style competing-version / variation-axis controls in Studio's composer.

### Requirements
- [x] **Synthetic AI Canvas Cursors & `cursorChat` Pills (Zero Extra LLM Tokens):**
  - Updated `SessionStore::set_agent_focus_connection` (`libs/rust/dotwork-server/src/sessions/presence.rs`) with `resolve_target_cursor_point` (fast `src.contains` pre-filter) + `set_agent_cursor_connection` to populate `focus.cursor: Some([x, y])` automatically from `s.focus.rects[target_id]` or `@frame(x, y, w, h)` (while cleanly clearing `focus` on explicit `None`).
  - Wired per-file cursor filtering + agent `activity.label` → `cursorChat` fallback in `Stage.tsx` and smooth `240ms cubic-bezier(0.22, 1, 0.36, 1)` agent cursor gliding in `ToolsLayer.tsx`.
- [x] **Live Swarm Cursors & Per-Worker Cancellation in `dotwork_shotgun`:**
  - Every `agent:shotgun-worker-{idx}` publishes live gliding `🤖` cursor presence across its `@frame(x, y, w, h)` via `execute_slice_worker` + RAII `WorkerPresenceGuard` / `ShotgunRunRegistryGuard`.
  - Level-triggered `tokio::sync::watch` per-worker and whole-run cancellation via `SessionStore::cancel_shotgun`, `POST /api/dotwork/sessions/{id}/shotgun/cancel`, MCP `dotwork_shotgun_cancel`, and `cancel_designer_turn`.
- [x] **Multi-Mode Swarm, Per-Call Model Overrides & Composer Run Settings:**
  - Added `DesignerProvider::text_stream_with_model`, `ResolvedLlmConfig::with_model_override` (fail-closed multi-provider routing), and `DesignerCapabilities.available_models` / `fast_model`.
  - Extended `ShotgunRequest`, `dotwork_shotgun`, and Studio Chat `ChatRunSettings` with `mode` (`divide_and_conquer` | `separate_versions` | `explore_variations`), `workerModels`, `variationAxis` (`layout` | `style` | `creative`), and `experimentBold`.
  - Added Composer **Run Settings** popover + live per-worker status & `Stop` (`×`) / `Stop all` roster in `RightDesignerPanel.tsx` / `RightPanel.tsx` / `wsSessionSync.ts`, verified by `swarm_cursors_e2e.rs` and full `pnpm check:all`.
- [ ] **(Optional Spike) Opt-In OS Computer Use Boundary:**
  - Evaluate whether Dotwork Desktop should ever support an opt-in macOS Accessibility + Screen Recording / browser automation bridge for inspecting or driving *external* apps (strictly off by default, cleanly separated from Studio's internal semantic `StudioFocus` + `live_ui` awareness).

### Done when
(1) Single-agent edits and `dotwork_shotgun` parallel workers visibly glide `🤖` cursors with `cursorChat` pills across their target artboards/nodes on the Studio canvas, and (2) Studio's composer Run Settings lets users switch between `Divide & Conquer`, `Separate Versions` (multi-model side-by-side comparison), and `Explore Variations` (`layout` / `style` / `creative`) with per-worker and whole-wave cancellation.

---

## T69 — Omono & Unplug Expressiveness Audit & 3-Tier Runtime UI Ladder (A2UI Bricks + `DotworkSurface` + Bespoke Escape Hatch)
**Priority:** Medium (P2) · **Size:** S–M · **Tags:** `priority: medium`, `a2ui`, `omono`, `unplug`, `prism-ui`, `architecture` *(Builds on `T66` & `T67`)*  
**Scope:** Real Omono & Unplug runtime UI inventory, `libs/rust/dotwork-a2ui` (promoted from `examples/omono-a2ui/rust-backend/src/a2ui_core.rs`), SwiftUI/Web A2UI client adapters, `ProseBlock` & editorial broadsheet catalog bricks, sandboxed bespoke escape hatch

### Goal
Audit every runtime/agent-generated UI surface currently built or planned in **Omono** and **Unplug** (broadsheets, streaming prose with citations, interactive charts/graphs, freeform mini-apps) against our **3-Tier Runtime UI Ladder** to verify neither product is ever boxed in or blocked by A2UI's LEGO-brick model.

### The 3-Tier Ladder to Validate
1. **Tier 1 — Curated Paperclip → A2UI LEGO Bricks (~85–90% of surfaces):** Multi-column editorial broadsheets (`BroadsheetMasthead`, `EditorialBand`, `LeadStory`, `BriefItem`, `PullQuote`), streaming `ProseBlock` (Markdown + inline citation chips), `ComparisonTable`, `FilterBar`, `ChoiceGroup`, `ConfirmGate` — 100% taste-locked, host-themed (OKLCH Light/Dark), multi-target (Web + SwiftUI + CLI plain-text).
2. **Tier 2 — Sandboxed `DotworkSurface` Escape Hatch (inside A2UI):** Live 60fps Metal / WebGPU / WebGL2 visuals (`currents-wgsl`, `omono-icon-wgsl`, GPU charts `dotGL`/`heatmapGL`/`streamGL`, `Constellation` spatial graphs, Brushwork illustrations) receiving host-injected theme roles and calm-mode signals.
3. **Tier 3 — Bespoke / One-Off Mini-App Escape Hatch (for the truly novel ~5%):** Evaluate a clean, sandboxed HTML/MCP-App frame brick (or design-time Paperclip promotion loop) for novel interactive widgets that cannot be composed from registered LEGO bricks.

### Requirements
- [ ] **Real-world expressiveness gap audit against live Omono & Unplug repos:**
  - Inventory the most expressive UIs Omono and Unplug generate today (layouts, streaming markdown + citations, animations, charts, custom gestures/editors) and map each one explicitly to Tier 1 (brick), Tier 2 (`DotworkSurface`), or Tier 3 (bespoke escape hatch).
  - Flag any interaction that genuinely hits friction with A2UI's `userAction` → `updateDataModel` round-trip (e.g., high-frequency local editing, drag/scrubbing, optimistic state) and define the clean local-state boundary for those bricks.
- [ ] **Promote pure Rust `a2ui_core` into a shared workspace crate (`libs/rust/dotwork-a2ui`):**
  - Extract the zero-I/O Rust A2UI v1.0 parser, RFC 6901 pointer engine, budget-bounded tree resolver, fail-closed policy guard, and plain-text renderer from the `T67` playground into a standalone pure Rust crate usable by Rust servers, CLI/minimal surfaces, native SwiftUI (via FFI), and Web (via WASM/TS).
- [ ] **Broadsheet & conversational brick parity:**
  - Design and validate `ProseBlock` (streaming markdown + inline citations) and a complete ~12–15 brick Unplug broadsheet / Omono calm catalog compiled from `.pc` to Web React, SwiftUI 6, and `a2ui/catalog.json`.
- [ ] **Progressive LLM token-streaming benchmark:**
  - Connect a real LLM JSONL stream directly into Rust's `parse_a2ui_line` and measure time-to-first-brick (masthead + lead story) vs. full-page generation and token overhead vs. raw HTML/JSX generation.

### Done when
Every current and planned Omono & Unplug generative UI flow is mapped onto Tier 1 / Tier 2 / Tier 3 with zero unaddressed expressiveness blockers, `dotwork-a2ui` is scoped (or extracted) as the shared Rust core across Web + native SwiftUI + CLI, and progressive JSONL broadsheet streaming is benchmarked against a real model.

---

## T70 — Physical-Media Engine Factory & Composable Medium Physics Kit (Pencil, Watercolor, Oil) `[exploration]`
**Priority:** Medium (P2) · **Size:** L · **Tags:** `priority: medium`, `engines`, `portable-gpu`, `physics`, `factory` *(Builds on `ENGINE_SPEC.md`, `portable-gpu`, `examples/paperclip/engines/watercolor-sim`, `engines/marker` & `creative-engine-pipeline-homework.md`)*  
**Scope:** Shared physical-media primitives package (`libs/medium-kit` / reusable WGSL + pure-TS kernels), `dotwork new engine` archetype scaffolding (`libs/rust/dotwork-cli`), standardized medium calibration proof-sheet harness (`dotwork render` / `dotwork preview --metal --diff`), and 3 flagship reference engines (`engines/pencil`, `engines/watercolor`, `engines/oil`)

### Goal
Turn building a realistic, cross-platform (`portable-gpu`: WebGPU + WebGL2 + native Apple Metal) physical-medium engine in Dotwork from a bespoke multi-week graphics research project into a fast, repeatable **Engine Factory** workflow — combining a composable library of physical-media primitives (substrates, subtractive pigment optics, deposition/transport passes, stylus-aware stroke kernels) with a closed-loop calibration & visual-verification harness.

### Core Hypothesis & Architecture Pillars
Rather than building one bloated "uber-brush" engine with 200 sliders (which ruins medium-native calm) or rewriting fragile WGSL physics from scratch per engine (which hits `portable-gpu` limits and produces digital-looking RGB blending), split the factory into two clean layers:
1. **Composable Physical-Media Primitives (`@dotwork/medium-kit` — zero-DOM TS + `portable-gpu`-compliant WGSL modules):**
   - **Substrate Physics:** Procedural & tileable paper/canvas heightfields (cold-press cotton, hot-press smooth, laid paper, woven linen canvas), absorbency/porosity maps, and directional grain.
   - **Optical / Pigment Mixing:** Subtractive Kubelka-Munk / spectral-inspired pigment mixing in linear `rgba16float` (so blue + yellow yields natural olive/green instead of muddy RGB gray), glazing translucency, and pigment granulation.
   - **3 Canonical Transport & Deposition Pass Archetypes (strictly fragment ping-pong `rgba16float`, zero `@compute` / `var<storage>`):**
     - *Dry Media (Pencil / Charcoal / Pastel):* Contact deposition driven by `pressure × tilt × paper_tooth_height`, broadside shading when tilted, micro-smudge, and lift/erase.
     - *Wet Capillary Media (Watercolor / Ink Wash):* Multi-buffer shallow-water / semi-Lagrangian pigment advection, capillary wicking into paper grain, evaporation, wet-on-wet bloom, and pigment-ring edge darkening (backruns/cauliflowers).
     - *Viscous Impasto Media (Oil / Acrylic / Gouache):* Paint heightfield + raking-light normal shading, stateful multi-bristle color pickup/loading and directional smearing, palette-knife scraping, and tunable drying rate.
   - **Deterministic Stylus & Stroke Geometry Kernels (JSC no-JIT safe, ≤ 2 ms/frame):** Pressure/tilt/velocity resampling from `PointerSample`, ribbon triangulation (`ctx.triangles`), bristle/stamp instance emitters (`ctx.instances`), and seed-deterministic replay so strokes stay live, editable `.pc` scene elements rather than baked pixels.
2. **Closed-Loop "Engine Factory" Workflow (Spec → Scaffold → Calibrate → Ship):**
   - **5-Axis Medium Physics Brief:** Standardize a concise physical spec before writing code: *Substrate*, *Pigment Optics*, *Deposition & Transport*, *Gesture/Tool Response*, and *Signature Physical Artifacts / Failure Modes*.
   - **Archetype Scaffolding:** Extend `dotwork new engine <name> --archetype <dry-media|wet-capillary|viscous-impasto>` to wire up the minimal `schema.json` (with `@sweet` ranges, `doodleSemantics`, and starter `pipeline.styles`), `engine.ts`, and `passes/*.wgsl`.
   - **Standardized "Proof Sheet" Calibration Harness:** Render a fixed suite of physical benchmark strokes (pressure ramp, tilt ramp, slow vs. fast stroke, cross-hatch, wet-on-wet bleed, glazing overlap, subtractive Blue+Yellow mix) through `dotwork render` + `dotwork preview --metal --diff` (99.9% parity SLO) + `JSC_useJIT=false` timing budget, enabling rapid human + multimodal-agent visual critique against real-world reference photos.

### Requirements
- [ ] **Design homework & `portable-gpu` physics feasibility spike:**
  - Validate how dry-media tooth deposition, watercolor multi-buffer advection/evaporation, and oil heightfield + bristle color-pickup fit cleanly inside `portable-gpu` constraints (no `@compute`, no `var<storage>`, linear `rgba16float` ping-pong budgets, ≤ 16 vertex attribs, ≤ 2 ms/frame no-JIT JSC).
  - Document any minimal `portable-gpu` profile extensions genuinely needed (e.g., multi-target MRT / named feedback pass inputs, WGSL `#include` / module composition in `dotwork-compiler`, or stylus tilt fields on `PointerSample`) — keeping the profile small and Metal/WebGPU/WebGL2 portable.
- [ ] **Extract `@dotwork/medium-kit` shared primitives (TS + composable WGSL):**
  - Implement reusable substrate heightfield generators, linear-space subtractive pigment mixing, deterministic stroke/nib resampling kernels, and the 3 canonical `portable-gpu` pass templates (`dry-media`, `wet-capillary`, `viscous-impasto`).
- [ ] **Build the Medium Calibration Proof-Sheet Harness:**
  - Create a reusable `.pc` / stroke-fixture testbench that renders a standardized physical calibration sheet per engine via `dotwork render`, enforces cross-backend parity via `dotwork preview --metal --diff`, and measures frame + JSC budgets automatically.
- [ ] **Prove the factory by shipping 3 canonical reference engines (and timing the 4th):**
  - **`engines/pencil`** (Dry Media): Graphite tooth skip, pressure/tilt broadside shading, layering/burnishing, subtle smudge.
  - **`engines/watercolor`** (Wet Capillary — graduating/upgrading `examples/paperclip/engines/watercolor-sim`): Wet-on-wet bleed, capillary paper granulation, pigment-ring drying edges, subtractive glazing.
  - **`engines/oil`** (Viscous Impasto): Thick-paint relief lighting, bristle ridges, dirty-brush pickup/smearing across strokes, wet-into-wet blending.
  - **Factory speed test (4th medium):** Use the completed factory workflow to build a 4th medium (e.g., `charcoal`, `sumi-e`, or `gouache`) end-to-end and verify it can go from physical brief → calibrated, Metal-parity engine in hours with zero Rust or Studio core changes.
- [ ] **Integration with Dotwork's Creative Loop (`creative-engine-pipeline-homework.md`):**
  - Ensure factory-built medium engines declare clean `doodleSemantics`, starter styles, and stroke/layer `.pc` schemas so they work both for live hand-drawing (mouse / Apple Pencil) and as downstream living craft engines in Brushwork / Doodle-to-Art fan-out.

### Done when
(1) `@dotwork/medium-kit` provides reusable `portable-gpu`-compliant substrate, subtractive pigment, stroke-kernel, and transport primitives; (2) the automated calibration proof-sheet harness verifies visual physics, `--metal --diff` parity, and ≤ 2 ms JSC performance; and (3) `pencil`, `watercolor`, and `oil` ship as clean, distinct `portable-gpu` engines — plus a 4th medium built through the factory workflow proves the rapid-creation affordance end-to-end.

---

## T71 — Chat-Native Taste Memory, Variation Trees (`↻`/`⊞`/`✓`) & Multi-Device Portal Navigation `[area: designer]`
**Priority:** Medium (P2) · **Size:** L · **Tags:** `priority: medium`, `area: designer`, `taste-memory`, `exploration`, `portals` *(Builds on landed `dotwork-server::exploration`, `explore/*` DAG Takes, `dotwork-designer-core` & `w10-taste-memory-flows.pc`)*  
**Scope:** `libs/rust/dotwork-server/src/exploration/`, `libs/rust/dotwork-server/src/sessions/exploration.rs`, `libs/rust/dotwork-designer-core`, `libs/swift/Sources/DotworkDesigner`, `libs/stage-protocol`, `libs/studio`, `libs/ui`, `docs/project-scrapbook-homework.md`, `docs/taste-memory-and-portals-architecture.md`

### Goal
Deliver consistent, human-calibrated visual direction across Dotwork projects with **zero extra top-level chrome** and **zero Paperclip grammar changes for v1**, unifying:
1. **Chat-Native Taste Memory (`.dotproj/taste/`):** Drop inspiration, anti-references (`Avoid`), doodles, and gut reactions directly into the existing `✦` Chat rail; manage atomic notes, `Influence`, `Capture screen`, and 1-click versioned `Revert` in a slide-over Taste Memory Drawer + `⌘/` Spotlight + turn-only pause in the unified composer strip, with full MCP / external agent parity.
2. **On-Canvas Variation Tree (`↻` / `⊞` / `✓`):** Branch 3 variations below any candidate (`↻`), pop into a Multi-Device Full-App preview (`⊞`), or commit (`✓`) while folding unchosen takes cleanly behind a single History receipt.
3. **Multi-Device `⊞ Full App` Breadcrumb Portal:** Evaluate a single candidate direction across true-to-device canvases (`Desktop 1440×900`, `Settings 1280×800`, `iOS 390×844`) backed by isolated `explore/*` DAG Takes and live in-memory token overlays, with whole-style `↻` and `✓` in the top Breadcrumb Control Bar (`Project › ⊞ <candidate> | ↻ ✓ | Esc`) powered by portable `dotwork-designer-core::EditingScopeKind::Portal` across Web and Native macOS.

### Design & Architecture References
- **Locked UX Homework:** [`docs/project-scrapbook-homework.md`](./project-scrapbook-homework.md)
- **Aligned Architecture Spec (reviewed with GPT-6.3-Astra):** [`docs/taste-memory-and-portals-architecture.md`](./taste-memory-and-portals-architecture.md)
- **Verified Clean-Room Studio Storyboard:** [`libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc`](../libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc) (`W10_01`–`W10_08`)

### Requirements
- [ ] **Wave 1 — Seal Landed Exploration Foundations (7 P0/P1 Fixes + Convergence):**
  - **P0 (`exploration/service.rs:824`):** Freeze effective `Option<TasteSnapshot>` per run (including explicit `None` when `muteTaste: true`) so muted turns and retries never silently resurrect prior taste.
  - **P0 (`sessions/exploration.rs:407`):** Pin the initial base beat and fork child rolls (`↻`) from the inspected parent candidate's private Take (never live `main` or stale `rec.base_pc_files`).
  - **P0 (`exploration/service.rs:719`):** Fence generation, progress, and cancellation per branch/run so rolling two sibling candidates concurrently does not cancel the first.
  - **P0 (`exploration/engines/html.rs:891`):** Remove `Steered by {taste.summary}` provenance strings from generated production fallback content and add sentinel export-leakage tests.
  - **P1:** Filter private `explore/*` Takes consistently across `history_beats`, `summarize_active_takes`, events, mutation, and exports; stage `draft_take_ref` before publishing candidate readiness; require `(proposal_id, expected_memory_version)` and durable disk flush on `approve_taste_delta`.
  - Converge `mcp.rs:2304` (`session_propose_variations`) onto Universal Exploration and converge TS `libs/studio/src/domains/exploration/index.ts` onto portable `dotwork-designer-core::transition_exploration` with shared Rust/WASM/Swift fixtures.
- [ ] **Wave 2 — Durable `.dotproj/taste/` Repository & Chat-Native Taste UI:**
  - Implement per-file git-mergeable repository (`taste.json` with monotonic `memoryVersion` / `activeRevisionId` / `influence`, `notes/<id>.json`, `revisions/<id>.json`, `media/<sha256>.*`), one-time legacy snapshot migration, and out-of-band pending proposal queue.
  - Make `ExplorationService::TasteSnapshot` a bounded read-only projection of `.dotproj/taste/` (strict `Avoid` quarantine, capped positive visual anchors, motion contact strips) and expose `dotwork_taste_read` + `dotwork_taste_propose` MCP tools.
  - Build Taste Memory Drawer (`Influence`, `Capture screen`, 1-click `Revert`, atomic note toggles), unified composer strip (click-to-pause turn-only detour), and `⌘/` Spotlight taste actions in clean-room Kit.
- [ ] **Wave 3 — Variation Tree (`↻`/`⊞`/`✓`) & Portable `EditingScopeKind::Portal` *(shared with T77)*:**
  - Reuse / extend the generic `EditingScopeKind::Portal` + `PortalScope { kind: PortalKind, return_viewport, return_selection }` + `SelectionUnwindAction::PopPortalScope` primitive in `dotwork-designer-core` (`selection.rs`, `cancellation.rs`, see **T77** — adding `PortalKind::Exploration { exploration_id, candidate_id, revision }` alongside `PortalKind::ChangeReview`); key `ScopePushed` dedup by portal kind identity, preserve portals across `ScopeRemapped`, and wire full scope context into `NativeStudioReducer.swift:401`.
  - Add target-neutral `previewManifest` per immutable candidate revision and ephemeral in-memory token overlays over immutable `TreeView` compilation (`compile_history_tree_view`) so steering inside `⊞ Full App` updates Desktop, Settings, and iOS in lockstep without mutating `tokens.pc`.
  - Ship on-canvas `↻`/`⊞`/`✓` overlays, tidy-tree branch auto-layout, and top Breadcrumb Control Bar (`↻` / `✓` / `Esc`) derived from active `EditingScope`.
- [ ] **Wave 4 — Atomic `PromotionPlan` & Conversational Calibration Loop:**
  - Extend `SessionStore::exploration_promote` with explicit `PromotionPlan` (chosen production files, preview-only stress-test exclusions, optional `sync_tokens` with dependency-graph validation, optional coordinated taste revision, optimistic concurrency guards in idempotency digest) committing in one undoable transaction behind a single History receipt.
  - Wire conversational Split → Gut Diff (`cut`/`keep`/`shift`) → Blind Multi-Device Proof → Lock loop into Studio Chat.

### Done when
(1) All 7 Wave-1 exploration defects are sealed and shared Rust/WASM/Swift reducer + `PopPortalScope` Escape fixtures pass; (2) `.dotproj/taste/` persists cleanly across git merges, reverts, missing media, MCP proposals, and zero-export-leak checks; (3) the `W10_08 → W10_07` Variation Tree and Multi-Device `⊞ Full App` portal flow works end-to-end with isolated live token scrubbing and atomic undoable `PromotionPlan` commits; and (4) `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` exits 0 with zero Paperclip grammar regressions.

---

## T72 — [DONE] Fix No-Op `Add Element` Menu Action & Canvas `Container`/`Text` Tool Insertion `[area: designer]`
**Priority:** Low (P3) · **Size:** S · **Tags:** `priority: low`, `area: designer`, `layers`, `stage-tools`  
**Scope:** `libs/studio/src/session/pcInsert.ts`, `libs/studio/src/session/pcActions.ts`, `libs/studio/src/containers/LeftPanel.tsx`, `libs/studio/src/containers/Stage.tsx`, `libs/ui/src/views/stage/ToolsLayer.tsx`, `libs/html-host/src/htmlStageHost.ts`

### Problem Observed
Found during live end-to-end verification on `mothership.dotproj` (`previews/landing-demo.pc`, `HTML / CSS / React` target):
1. **Layers `Add layer (+)` → `Add Element` is a no-op:** Clicking `Add layer (+)` → `Add Element` closes the menu without inserting a child element into the selected component/node or dispatching a `pc.mutate` command (tested both with the root component `LandingDemo` selected and with its child `title` selected).
2. **Canvas `Container` (`□`) & `Text` (`T`) tools do not insert elements on click/drag:** Selecting the `Container` or `Text` tool in the bottom stage toolbar and clicking/dragging inside an existing HTML component (`LandingDemo`) does not insert a new element or emit a mutation (whereas `Layers → Add layer (+) → New Component…` works reliably).

### Requirements
- [x] Wire `Layers → Add layer (+) → Add Element` to dispatch a valid `insertElement` / `pc.mutate` op into the selected component or container (defaulting to the active component root when a leaf text node is selected) and auto-select the inserted node.
- [x] Wire canvas `Container` (`□`) and `Text` (`T`) tool click/drag gestures in `ToolsLayer` → `Stage` → `pcActions` to insert a new `div` / `p` node inside the hit component/frame (or create a new top-level frame when drawn on empty canvas), sync Layers + Inspector immediately, and return cleanly to the Select tool.
- [x] Add regression tests covering both insertion flows (`libs/studio/test/pcInsert.test.ts`).

### Done when
(1) `Add layer (+) → Add Element` inserts and selects a child element cleanly across HTML `.pc` pages; (2) `Container` (`□`) and `Text` (`T`) stage tools insert elements on click/drag with immediate Stage/Layers/Inspector sync and clean undo; and (3) regression tests pass.

---

## T73 — Mobile Doodle-to-Living-Art Mini Studio (Live Brushwork Pipeline, Branching Exploration Tree & Tap-and-Speak Polish) `[area: mobile]`
**Priority:** High (P1) · **Size:** L · **Tags:** `priority: high`, `area: mobile`, `brushwork`, `doodle`, `voice`, `exploration`, `spatial-pointing`  
**Scope:** `projects/mobile-studio.dotproj/`, `docs/mobile-doodle-art-homework.md`, `libs/rust/dotwork-server/src/synthesis/brushwork.rs`, `libs/html-host/src/mountManager.ts`, `libs/particle-host/`, `libs/player/`, `designers/`

### Goal
Bring Dotwork to mobile as a zero-prompt consumer/creator **Mini Studio** where anyone can sketch a 5-second finger doodle, immediately explore **actual live Dotwork engine output** (starting with `dotwork/brushwork` looks/filters + `dotwork/skin` / `custom/watercolor`), wander a non-destructive branching tree (**Shuffle** wider across mediums/looks vs. **More like this** / **Vary Subtle** / **Vary Strong** deeper), and polish the chosen piece by **tapping directly on the living art and speaking** (*"make the seagull bigger and slow the breeze"*) — with backend Studio/AI orchestration running in `dotwork-server` and thin live rendering on mobile.

### Design & Prototype References
- **Design Homework (Affordances, Flows, Edge Cases & Invariants):** [`docs/mobile-doodle-art-homework.md`](./mobile-doodle-art-homework.md)
- **Dotwork Mobile Design Project:** [`projects/mobile-studio.dotproj/`](../projects/mobile-studio.dotproj/)
  - Live engine-mounted flow: [`brushwork-studio.pc`](../projects/mobile-studio.dotproj/pc/brushwork-studio.pc) + synthesized doodle Brushwork engine [`doodle-brushwork.pc`](../projects/mobile-studio.dotproj/pc/doodle-brushwork.pc) (18k real strokes synthesized from [`coastal-doodle.png`](../projects/mobile-studio.dotproj/assets/coastal-doodle.png))
  - Visual & interaction direction studies: [`explore-directions.pc`](../projects/mobile-studio.dotproj/pc/explore-directions.pc) (8 aesthetic/UX directions), [`ios.pc`](../projects/mobile-studio.dotproj/pc/ios.pc) & [`ios-variations.pc`](../projects/mobile-studio.dotproj/pc/ios-variations.pc) (native `target swiftui` explorations)

### Requirements
- [ ] **Wave 0 — Fix Real Engine Blockers Exposed During Live Mobile Brushwork Prototyping:**
  - **Fix `synthesis/brushwork.rs` wave flow serialization:** Stop emitting a 2D vector array (`along: [dx, dy]`) on `Flow(kind: "wave")` when `libs/particle-shapes/src/flows.js` requires `"across" | "upright" | "depth"` (currently causes `bookOf()` to throw and renders synthesized doodle Brushwork scenes blank). Add a regression test verifying doodle-synthesized `book.json` / `brushwork.pc` compiles cleanly through `readBook()` + `bookOf()`.
  - **Forward per-mount `style.*` Brushwork look/filter props in `HtmlMountManager` / `particle-host`:** Ensure mounted `dotwork/brushwork` children apply call-site `style.look` (`watercolour`, `impasto`, `sumi-e`, `moonlight`, `ember`, `blueprint`, etc.), `style.ground`, `style.painterly`, `style.brushScale`, `style.fat`, `style.paper`, and `style.relief` immediately on mount so multi-card galleries actually display distinct live Brushwork looks instead of falling back to the default dark stippled `brushed` look.
- [ ] **Wave 1 — Mobile Touch Doodle Pad & Hybrid Backend Synthesis Loop:**
  - Full-bleed touch-locked canvas (preventing iOS Safari pull-to-refresh / back-swipe conflicts) with minimal 5-swatch palette, Undo/Clear, and stroke velocity/motion capture (`DoodleStroke` + `point_times_ms` / `DoodleMotionProfile`).
  - Zero-confirmation transition into the style gallery: render fast doodle-reactive previews within ~1s while `dotwork-server` runs one shared vision/semantic brief + Brushwork synthesis in parallel, upgrading cards progressively without ever rug-pulling a piece the user already opened (Homework Invariant 1).
  - Quiet editable interpretation whisper pill (*"Three pines, sun, seagull & breeze · Edit"*) to correct misread doodles without redrawing.
- [ ] **Wave 2 — Live Engine Gallery, Drill-Down Filter Stacking & Branching Tree:**
  - Display real live Dotwork engine output (never static placeholder illustrations) while staying safely within mobile WebGL/GPU context budgets (poster-freezing off-screen/inactive cards, animating focused cards at 60fps).
  - Clear two-axis exploration with thumb-friendly breadcrumb lineage (`Doodle › Brushwork › Watercolour › Dusk`) and Favorites tray:
    - **Shuffle / Go wider:** explore across distinct engines & Brushwork looks.
    - **Drill in / Go deeper:** stack real Brushwork looks & filter knobs (`paper`, `grain`, `breeze`, `painterly`) and branch with **Vary Subtle** vs. **Vary Strong** (non-destructive backtracking to any ancestor/sibling).
- [ ] **Wave 3 — Spatial Tap-and-Speak Polishing & Export:**
  - Full-bleed polish canvas where tapping locks spatial context at tap time (`TargetRef` entity hit-test for structured engines, or normalized `[x, y]` `region` pinpoint + frame crop for continuous/shader engines, freezing moving targets like a gliding seagull at tap instant).
  - Hold-to-speak mic with live visible transcription + Cancel + silent **Type instead** fallback, routing scoped edits through `dotwork-server` while preserving untouched regions/styles.
  - Atomic 1-tap **Undo / Redo**, **Hold to Compare (Before / After)**, **Admire** full-screen mode, and still/loop/live-piece export.

### Done when
(1) Both Wave 0 Brushwork engine bugs (`wave.along` synthesis crash and per-mount `style.*` look/filter forwarding) are fixed with regression tests and all 6 mounted Brushwork looks render visibly distinct in `projects/mobile-studio.dotproj/pc/brushwork-studio.pc`; (2) a user on iPhone Safari (or mobile viewport) can doodle → browse live engine variations across a branching breadcrumb tree → tap a subject and speak a polish edit → compare/undo → save/share their finished living art piece end-to-end against `dotwork-server`; and (3) `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` exits 0.

---

## T74 — Shared Gallery for Published Artifacts and Reusable Techniques
**Priority:** Low (P3) · **Tags:** `priority: low`, `area: designer`, `gallery`

### Goal
Let creators browse work published by others and borrow a specific technique for any project. For example, “Use the way the grass moves in this painting for my trees, but keep my colors.”

### Requirements
- [ ] Let creators publish a live preview with attribution, a version, and permissions for reusing the underlying source.
- [ ] Let users browse the Gallery from any project and point to a region or moment in a work, or describe the aspect they want in chat.
- [ ] Retrieve the permitted code and dependencies behind the selected technique, adapt them to the target painting, and preview the result before applying it.
- [ ] Keep accepted changes editable and undoable, with a reference to the original creator and version.

### Done when
One creator can publish a painting and another can reuse its wind motion in a different project without manually copying code. The target painting retains its palette and composition. Dismissing the preview or undoing the edit restores the original painting.

---

## T75 — Demoscene-Scale Procedural `.dotwork` Bundles (16–32 KB AI-Synthesized `portable-gpu` Shaders, Procedural Audio & Sizecoding Benchmark) `[exploration]`
**Priority:** Low (P3) · **Size:** M · **Tags:** `priority: low`, `exploration`, `portable-gpu`, `shader`, `sizecoding`, `mobile`, `audio`  
**Scope:** `libs/rust/dotwork-compiler/src/shader/`, `libs/rust/dotwork-runtime/`, `libs/render-host/`, `libs/swift/Sources/DotworkPlayer/`, `engines/`, `benchmarks/`

### Goal
Explore capturing the demoscene "500k live particles + stereo music in 16 KB" superpower inside Dotwork **without** sacrificing memory safety, cross-platform portability (WebGPU/WebGL2 + iOS/macOS Metal), or editability. Rather than bypassing Rust/compilers to emit unportable, unreviewable raw CPU machine code, test whether frontier coding models can synthesize **ultra-compact (~16–32 KB) procedural `.dotwork` bundles** — pairing `portable-gpu` WGSL particle/SDF shaders with compact procedural audio recipes — that load instantaneously on mobile and remain safely sandboxed and tweakable.

### Key Questions & Exploration Tasks
- [ ] **16–32 KB Live-Art Sizecoding Spike:** Synthesize 2–3 reference procedural `portable-gpu` bundles (including one seeded from a rough mobile doodle skeleton) targeting high visual density (e.g., 100k–500k GPU-driven particles/strokes with zero baked 180 KB JSON stroke arrays) and measure raw/compressed bundle size, mobile cold-start latency, and 60fps GPU frame time.
- [ ] **Cross-Backend & Mobile Parity Gate:** Verify generated micro-bundles pass `dotwork-compiler` `portable-gpu` validation, translate cleanly through `naga` to WGSL/GLSL/MSL, and match across WebGPU/WebGL2 and native Apple Metal (`dotwork preview --metal --diff`), with strict bounds against runaway shader loops or GPU OOM.
- [ ] **Editability vs. Compression ("Anti-Machineslop") Check:** Test whether AI-compressed procedural shaders can still expose a clean, human-legible parameter/uniform contract (`schema.json` + semantic regions) so Studio Inspector and `T73` mobile tap-and-speak edits (*"slow the breeze"*, *"warmer dusk"*) work without opaque full-bundle rewrites.
- [ ] **Tiny Procedural Audio Companion (Exploratory):** Assess whether a small deterministic audio-synth recipe (a few KB mapped to WebAudio + Apple `AVAudioEngine`/DSP) synced to the `dotwork-runtime` timeline clock unlocks self-contained living audio-visual pieces without shipping binary audio assets.
- [ ] **Hybrid vs. Pure-Procedural Decision Memo:** Write a concise findings note comparing baked Brushwork stroke clouds vs. pure procedural micro-bundles vs. a hybrid (compact semantic doodle skeleton + procedural GPU expansion), recommending what (if anything) should graduate into `T73` (Mobile Mini Studio) or `T70` (Medium Factory).

### Done when
(1) At least one AI-synthesized procedural `.dotwork` bundle runs live on both Web and native Metal (`--metal --diff` verified) under a ≤ 32 KB bundle budget with interactive parameter/uniform controls intact; and (2) a short benchmark & architecture memo documents the speed, size, visual quality, and editability tradeoffs to guide a go/no-go decision.

---

## T76 — Paperclip Dynamic Instancing (`each` + Scoped Slots), Brushwork Physics / Passive `Thread` Schema & Portable `BehaviorWorld` Instance Pools `[area: paperclip]`
**Priority:** Medium (P2) · **Size:** L · **Tags:** `priority: medium`, `area: paperclip`, `brushwork`, `instancing`, `physics`, `behavior-runtime`  
**Scope:** `libs/rust/paperclip/`, `libs/rust/paperclip-html/`, `libs/rust/paperclip-native/`, `libs/rust/paperclip-lsp/`, `libs/rust/dotwork-paperclip/`, `libs/code-runtime/`, `libs/rust/dotwork-server/`, `libs/rust/dotwork-cli/`

### Goal
Enable a Paperclip parent component to accept a reusable child component template, control an arbitrary/dynamic number of instances (`each` + scoped `slot`/`insert`), randomize per-instance properties (e.g. "Christmas-light" color/size/depth variations), and dynamically birth, track, and gracefully dissolve instances over time (`0 → 1 → 0`) — while exposing the lab-validated Brushwork physics behaviors (`euler-bernoulli-beam`, `free-3d-actor`, `radial-beam`, fluid flows, and strictly passive springy-wire `Thread` tracking live instance pools) as first-class Designer-inspectable affordances.

### Requirements
- [ ] **Wave 1 — Pure Target-Agnostic Paperclip Core (`libs/rust/paperclip`, `paperclip-html`, `paperclip-native`, `paperclip-lsp`, `dotwork-server`, `dotwork-cli`):**
  - Keep **zero `dotwork-*` dependencies** inside `paperclip`, `paperclip-html`, `paperclip-native`, and `paperclip-lsp`, and keep all `.pc` grammar additions 100% backwards-compatible.
  - Add `ChildNode::Each { id, item, index, source, key, children, span }` supporting `each <item>[, <index>] in <expr> [key <expr>] { ... }` over arrays (`T[]`) and ranges (`0..count`), with contextual keyword parsing and lossless `serialize.rs` round-trip.
  - Add scoped slot support: optional `args: Vec<(String, Expr)>` on `ChildNode::Slot` (`slot item(tint: ..., radius: ...)`) and optional `params: Vec<String>` on `ChildNode::Insert` (`insert item(tint, radius) { ... }`), with lexical scope validation in `semantic.rs` & `typecheck.rs`.
  - Add deterministic pure variation helpers `pick(list, seed[, index])` and `random(range, seed[, index])` in `eval.rs` & `typecheck.rs` so Design mode, SSR, and snapshot tests stay deterministic.
  - Extend `paperclip::expand` & `tree.rs` with opaque `virt_id` expansion (`"{each_id}[{idx}]"`) capped cleanly in Design mode (`MAX_EACH_PREVIEW_INSTANCES = 64`), and update exhaustive `ChildNode` handling across `mutate.rs`, `graph_mutate.rs`, `graft/`, `lint/`, `paperclip-html` (React `.map()` + render props), `paperclip-native` (SwiftUI `ForEach` / Compose loops + scoped closures), `paperclip-lsp`, `dotwork-server`, and `dotwork-cli`.
- [ ] **Wave 2 — `dotwork/brushwork` Schema & Lowering (`libs/rust/dotwork-paperclip`):**
  - Lower `ChildNode::Each` inside `target dotwork/brushwork` into a Brushwork `InstancePool` descriptor (template entity, `count`/`source`, `seed`, per-instance evaluated props, and `0 → 1 → 0` lifecycle envelope) and allow `Thread(follows: [poolId])` to dynamically track all currently alive instances in a parent pool.
  - Upgrade first-class `Thread` in `brushwork_target_schema()` (`schema.rs`) with passive springy-wire controls: `passive` (default `true`, zero back-pressure on actors/stems), `stiffness`, `bendRadius`, `weight` (down to `1px` gossamer), `opacity`, and `shimmerSpeed`.
  - Expose proven zero-cheat physical `Flow` kinds & Inspector args in `brushwork_target_schema()`: `euler-bernoulli-beam` (`stiffness`, `naturalFreq`, `dampingRatio`, `windLoad`, `tipFollowThrough`), `free-3d-actor` (`speed`, `driftRadius`, `depthRange`, `buoyancy`, `spacing`, `drag`, `mass`), `radial-beam` (`travelDistance`, `period`, `minAlpha`, `maxAlpha`, `stagger`), directional fluid/sky flows (`river-channel`, `pond-ripple`, `sea-swell`, `sky-swirl`, `waterStrength`), and `3d-orbit` (`depthOrder: true`).
  - Refresh `.dotwork/AGENT.md` generation in `agent_context.rs` to document `each`, scoped `slot`/`insert`, `pick`/`random`, and updated `Thread`/`Flow` affordances.
- [ ] **Wave 3 — Portable `BehaviorWorld` Instance Lifecycle Contract (`libs/code-runtime`):**
  - Extend `ActorTransform` (`types.ts`) with optional `tint`, `variant`, and `props` overrides so parent scripts can vary per-instance appearance (e.g. subtle color shifts like Christmas lights) on spawn or over time.
  - Add 4 minimal zero-DOM commands/methods (`spawn`, `despawn`, `setInstance`, `listInstances`) to `BehaviorCommand` & `BehaviorWorld` (`types.ts`, `behavior.ts`) with deterministic `${poolId}#${seq}` IDs and default `0 → 1 → 0` fade envelopes so Web and Apple `JavaScriptCore` stay identical.

### Done when
(1) Parser/formatter round-trip, typechecker, deterministic `pick`/`random`, Design-mode expansion cap, multi-target codegen (`html`/`swiftui`/`compose`/`dotwork/brushwork`), and zero-DOM `BehaviorWorld` spawn/despawn/setInstance unit tests all pass; (2) a parent component (`OrbField`) can dynamically manage variable instances of a caller-provided child (`LuminousOrb`) with randomized hues while a sibling `Thread(follows: [orbs], passive: true, stiffness: 0.92, weight: 1px)` tracks them cleanly; and (3) `node scripts/check-walls.mjs && pnpm test:walls` and `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` exit `0`.

---

## T77 — Ambient AI Change Radar & On-Canvas Change Review Portal (Unified `PortalScope`, Guided Before/After Walkthrough & 80+ Screen Blast Radius) `[area: designer]`
**Priority:** High (P1) · **Size:** M–L · **Tags:** `priority: high`, `area: designer`, `portals`, `impact-gallery`, `ai-review`, `diff`, `history`, `blast-radius`  
**Related:** Shares the portable `EditingScopeKind::Portal` canvas-mode primitive with **T71** ([PR #50](https://github.com/fourthplaces/dotwork/pull/50), `docs/taste-memory-and-portals-architecture.md`) without depending on `ExplorationService` or Taste Memory.  
**Scope:** `libs/rust/dotwork-designer-core/src/selection.rs`, `libs/rust/dotwork-designer-core/src/cancellation.rs`, `libs/swift/Sources/DotworkDesigner/NativeStudioReducer.swift`, `libs/rust/dotwork-server/src/sessions/history.rs`, `libs/rust/dotwork-server/src/sessions/pc_live.rs`, `libs/rust/dotwork-server/src/history_targets/mod.rs`, `libs/rust/dotwork-server/src/history_engine/compose.rs`, `libs/studio/src/session/useHistoryReel.ts`, `libs/studio/src/containers/SessionOverlays.tsx`, `libs/studio/src/containers/App.tsx`, `libs/ui/src/views/stage/`

### Goal
Give designers instant, opt-in global visibility whenever an AI agent (via MCP, built-in agent, or external disk edits through `watch.rs` → `ingest_external_pc_change`) modifies UI files—surfacing a non-blocking, dismissible **"Changes Applied — See What Happened"** pill that steps into an **on-canvas Change Review Portal** (instead of a cramped modal gallery) where you can pan/zoom across all directly edited and cascading affected screens at true scale, walk through changes sequentially Before/After, and keep, revert, or rescue unintended cascades across 80–100+ screen projects.

### Background & Unification Strategy (with T71 / PR #50)
- **Existing plumbing we reuse:** `GraphHistoryStore` already retains immutable content-addressed `TreeView` beats on every edit; `history_engine/compose.rs` computes transitive `blast_radius` (`hop_depth`, `reasons`, shared token hits) and `evaluate_blast_radius_gate`; and `build_impact_gallery` / `ImpactGalleryDrawer` already prototype isolated Before/After comparisons. Today, however, `ImpactGalleryDrawer` is a modal limited to `224×112` thumbnails, is wired only to *pre-commit* History/Live-Draft flows, and drops all thumbnails when `blast_radius.len() > 16`.
- **Unify the *canvas mode*, keep the *domain engines* decoupled:** PR #50 (**T71**) introduces `EditingScopeKind::Portal` + top **Breadcrumb Control Bar** + saved `return_viewport`/`return_selection` + 1-key `Esc` unwind (`PopPortalScope`) in `dotwork-designer-core` (portable across Web WASM and Native SwiftUI/Metal, honoring Studio's 2-Bar Law). Rather than building a modal for Change Review and a separate Portal for Exploration, **T77 builds `PortalScope` generically with a `PortalKind` enum** (`PortalKind::ChangeReview` first; `PortalKind::Exploration` plugged in later by T71 Wave 3). This delivers one cohesive on-canvas review/decision UX without blocking P1 Change Review behind P2 Exploration/Taste Memory work.

### Requirements
- [ ] **Portable Generic `EditingScopeKind::Portal` Primitive (`dotwork-designer-core` + Swift parity):**
  - Introduce `EditingScopeKind::Portal` and `PortalScope { kind: PortalKind, label, return_viewport, return_selection }` with `PortalKind::ChangeReview { baseline_beat_id, head_beat_id }` (extensible for `PortalKind::Exploration` in **T71**).
  - Add `top_scope_is_portal` to `EscapeContext` and `SelectionUnwindAction::PopPortalScope` in `cancellation.rs` (preserving strict one-layer-per-Escape unwinding and camera restore), key `ScopePushed` dedup by portal identity, preserve portal scopes across `ScopeRemapped`, and wire full scope context into `NativeStudioReducer.swift`.
  - Derive the floating top **Breadcrumb Control Bar** directly from the active Portal scope: `Project › ⊞ Review · N screens changed | [← 1/N →] [Before/After] [Split] [Revert All] [Done] | Esc`.
- [ ] **Coalesced Baseline Tracking (`reviewBaselineBeatId..liveBeatId`) for External/AI Turns:**
  - Track a session-local `reviewBaselineBeatId` anchored immediately before the first unreviewed external/AI beat (`tool:fs-watch`, MCP, or AI actor), ignoring human canvas edits.
  - Coalesce multi-file agent turns into one live diff (`reviewBaselineBeatId..liveBeatId`) instead of firing per-file notifications; dismissing the pill, clicking **Done**, or starting a manual edit advances the baseline to `liveBeatId`.
- [ ] **Opt-In, Non-Blocking "Change Radar" Notification Pill:**
  - Surface a lightweight, dismissible Studio pill (never auto-opening or hijacking focus) summarizing the unreviewed batch: e.g., *"Agent updated 3 files · 14 screens affected (11 off-screen)"* with **Review on Canvas**, **Undo**, and **Dismiss (`×`)** actions.
  - Highlight off-screen cascading impact (`hop_depth >= 1` or touched shared tokens/components affecting pages not currently open) with a subtle Refactor Radar accent.
- [ ] **On-Canvas Change Review Portal & Guided Before/After Walkthrough:**
  - Project a virtual canvas board of affected `@frame` screens from `(baseline_beat_id TreeView, head_beat_id TreeView)` grouped cleanly into **Direct (Hop 0)** and **Cascading (Hop 1+)** bands (with quick filter toggles for **Screens / Frames** vs. **Shared Components** and **Visually Changed only**).
  - Support both **bird's-eye overview** (pan/zoom across all changed screens) and a **guided sequential walkthrough** (`←` / `→` in the Breadcrumb Bar or keyboard shortcuts smoothly flying the camera to each affected screen at 1:1 scale).
  - Default to **1 canvas per affected screen with in-place Before ↔ After blink (`Space` / toggle)** so 40 screens don't become 80 artboards, plus an optional **Side-by-Side Split** toggle on the focused screen.
  - Provide **Done / Keep**, atomic 1-click **Revert All** (`baseline..live` rollback as a single forward beat / `1× Undo`), jump-to-live-screen, and optional **Detach / Fork Component** rescue when an agent unintentionally mutated a shared component across other screens.
- [ ] **80+ Screen Scale & Viewport-Culled / LOD Rendering:**
  - Expose a lightweight diff-range endpoint (`history/diff-range?from=<beatId>&to=<beatId>`) returning the static blast-radius manifest immediately (< 30 ms) plus on-demand isolated Before/After renders—removing the all-or-nothing `> 16` blank-thumbnail cutoff.
  - Use **viewport-culled / LOD rendering** on the Portal board: lightweight cached snapshot cards when zoomed out or off-viewport, promoting only the 1–4 frames in the active viewport to full interactive live renders so 50–88+ affected screens stay smooth without exhausting DOM/WebGL budgets.

### Done when
(1) `EditingScopeKind::Portal` / `PortalScope` (`PortalKind::ChangeReview`) and `PopPortalScope` pass shared Rust/WASM/Swift tests; (2) when an external coding agent or MCP client edits shared tokens/components or multiple `.pc` files in a 50–88+ screen project, Studio displays one coalesced, dismissible Change Radar pill reporting direct and off-screen cascading impact without stealing focus; (3) clicking **Review on Canvas** enters the on-canvas Change Review Portal with smooth LOD rendering across > 16 affected screens, `←/→` guided 1:1 walkthrough, `Space` Before/After blink, 1-click **Revert All**, and `Esc` returning cleanly to the exact prior viewport; and (4) `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` exits `0`.


