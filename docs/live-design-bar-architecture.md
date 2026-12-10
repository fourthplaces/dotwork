# Architecture — Embedded Live Design Bar & Batteries-Included HMR (`@dotwork/vite`, `@dotwork/webpack`, Native `#if DEBUG`)

> **Status:** Architecture Specification (Step 4 — Minimal Occam's-Razor Design)  
> **Grounded in:** [live-design-bar-homework.md](live-design-bar-homework.md), [change-reel-architecture.md](change-reel-architecture.md), [deep-comment-and-scoped-impact-homework.md](deep-comment-and-scoped-impact-homework.md), and [multiplayer-studio-blueprint.md](multiplayer-studio-blueprint.md).  
> **Core Constraint:** Zero Studio core bloat, zero AI keys inside the Design Bar or bundler plugins, zero production bundle footprint, and 100% wall-clean across `scripts/check-walls.mjs`.

---

## 1. The Batteries-Included Developer Ergonomics (The Dream DX)

The goal is **one-line install, zero daemon babysitting, zero Studio launch required, and zero dirty git files until Save** across every major stack.

### A. Vite (`@dotwork/vite`) — 2 Lines, Batteries Included

```ts
// vite.config.ts
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { dotwork } from '@dotwork/vite';

export default defineConfig({
  plugins: [react(), dotwork()],
});
```

What that single `dotwork()` call gives you immediately during `vite dev` (and compiles to **0 bytes** in `vite build`):

1. **Direct `.pc` imports with zero watcher scripts:** `import { PricingCard } from './design/pricing.pc'` compiles on demand, emits `.pc.d.ts` for IDE types, and participates natively in Vite HMR / React Fast Refresh.
2. **Invisible auto-managed headless `dotworkd`:** Attaches to an existing repo daemon if one is running (e.g., Studio is already open), or silently spawns an ephemeral headless `dotwork serve --headless --ephemeral` (scoped by repo hash, auto-reaped on `vite` exit). Hydrates real Git history immediately via `history_engine/git_adapter.rs`.
3. **Auto-injected closed Shadow-DOM Design Bar (`<dotwork-design-bar>`):** Injected via `transformIndexHtml` strictly on `apply: 'serve'`. Starts as a quiet corner pill (`Cmd+.` to arm). Immune to Tailwind/host CSS resets and never shifts host layout.
4. **Universal element provenance (`PcSourceMap` + `LiveHitTarget` across every target):**
   - Pure `paperclip::source_map::PcSourceMap` assigns every `.pc` node one canonical key `"<file>#<ast_id>"` (with semantic `layerName`, AST parent chain, tokens, variants, reuse counts, and verbatim expression).
   - Web (`paperclip-html`) emits dev-only `data-pc-id` / `data-pc-inst` (`0` bytes in prod); hand-written `.tsx`/`.jsx` gets dev-only `data-dw-src="<relFile>:<line>"`.
   - Apple SwiftUI (`paperclip-native/src/swift.rs`) emits `#if DEBUG .pcNode("<file>#<ast_id>")` / `.pcInst(...)` (`PaperclipNodeBoundsKey`); Android Compose (`paperclip-native/src/compose.rs`) emits dev-only `Modifier.pcNode(...)` / `Modifier.pcInst(...)` (`LocalPaperclipNodeBoundsSink`).
   - Custom / GPU / Canvas `<Mount>` engines (`dotwork/brushwork`, `dotwork/skin`, `custom/*`) carry `<Mount>` `pcId` plus internal sub-layer `layerId` / `layerLabel` / `engineKind` via `@dotwork/stage-protocol`'s `LiveHitTarget` & `LiveHitTargetResolver` (`__dotworkHitTest` or `data-pc-layer`).
5. **Virtual-Filesystem Draft HMR (Zero Disk Mutation Until Save):**
   - Vite's `resolveId` + `load` hooks serve changed files directly from the active **Draft Take (`TreeView`) in memory** while leaving tracked files on disk untouched (`git status` stays clean).
   - Every draft edit invalidates only the touched Vite module nodes → React Fast Refresh + CSS HMR updates the live page in ~50–120ms **without losing open modals, form inputs, cart items, or scroll position**.
   - **Hold/Toggle Compare** flips the virtual overlay bit (`draft ↔ main`) and hot-swaps in place in < 30ms.
   - **Red-Screen Immunity:** Candidate drafts compile & typecheck inside `dotworkd` *before* Vite invalidates the module graph; invalid AI output never crashes the running app.
6. **Zero-config MCP & Playground bridge:** Any connected coding agent (Antigravity, Claude Code, Codex, Mothership) immediately sees pins dropped in `localhost:3000` over `WorkspaceChannel` / Dotwork MCP and edits the exact same Draft Take.

### B. Webpack 5 / Rspack / Next.js (`@dotwork/webpack`, `@dotwork/next`) — Same Core

```js
// webpack.config.js
const { DotworkWebpackPlugin } = require('@dotwork/webpack');

module.exports = {
  plugins: [
    process.env.NODE_ENV === 'development' && new DotworkWebpackPlugin(),
  ].filter(Boolean),
};
```

- Built on the exact same shared **`@dotwork/bundler-core`** package (~300 lines):
  - Decorates Webpack's pluggable `compiler.inputFileSystem` with a thin `DraftOverlayFileSystem` that serves overlaid paths from `TreeView(draft)` before falling back to real `fs` — giving `webpack-dev-server` HMR the **exact same zero-disk-write draft preview + blink-compare** as Vite!
  - Injects the same `<dotwork-design-bar>` script into dev HTML entries.
- **Plain HTML / Rails / Django / No-Bundler Fallback:** One dev `<script src="http://127.0.0.1:8651/bar.js"></script>` attaches the identical Shadow-DOM bar + live CSS/DOM patcher (`@dotwork/html-host`) to any local web page.

### C. SwiftUI (iOS / macOS) — One `#if DEBUG` Modifier (`DotworkDevBar`)

```swift
@main
struct PrismApp: App {
    var body: some Scene {
        WindowGroup {
            ContentView()
                .dotworkDesignBar() // compiles to `self` (0 bytes) in Release!
        }
    }
}
```

- `paperclip-native` (`swift.rs`) emits `#if DEBUG .pcNode("pc/feed.pc#el_title") #endif` / `.pcInst(...)` feeding `PaperclipNodeBoundsKey` (`PreferenceKey`) so every live SwiftUI view & `<Mount>` (`DotworkView`) resolves identically against `PcSourceMap`.
- Attaches a `PassThroughOverlayWindow` (iOS) / floating `NSPanel` (macOS) so targeting works seamlessly above `.sheet`, `.fullScreenCover`, and `.popover` presentations.
- Connects automatically to local `dotworkd` (`127.0.0.1` in Simulator/macOS, or Bonjour `_dotwork._tcp` from a physical iPhone on LAN).
- **3-Tier Honest Live Fidelity:**
  1. **Style/Token/Variant Edits (60fps Live, 0ms compile):** Under `#if DEBUG`, generated SwiftUI views read tokens, colors, spacing, typography, radii, and variant toggles from `@Observable DotworkDevDraftStore` over WebSocket — updating the live Simulator instantaneously without restarting or losing `NavigationStack`.
  2. **Structural View-Hierarchy Edits (Instant `nativeCrop` Preview):** Reuses `DW Movie`'s `history_element_preview` (`mode: "nativeCrop"`) to composite a crisp cropped preview of the updated component right over its live `CGRect`, paired with an honest pill: `Structural preview · Rebuild or Save`.
  3. **Explicit Save:** Runs `prepare_composition` → atomic disk write so Xcode / Previews rebuilds cleanly.

### D. Jetpack Compose (Android) — One Debug Wrapper

- Split artifacts (`debugImplementation("dev.dotwork:design-bar")` vs. `releaseImplementation("dev.dotwork:design-bar-noop")` → 0 bytes in Release APK).
- `DotworkDesignBarHost { App() }` + `Modifier.pcNode("<file>#<ast_id>")` / `Modifier.pcInst(...)` (`LocalPaperclipNodeBoundsSink` via `onGloballyPositioned`) + `CompositionLocalProvider(LocalDotworkDraftStore)` over `adb reverse`.

---

## 2. "Free" Superpowers Unlocked by `DW Movie` + Headless `WorkspaceChannel`

Because the Design Bar is simply a thin participant wired into the **already-built** `GraphHistoryStore` + `git_adapter.rs` + `UniversalMux` + `Playground`, six extraordinary workflows come nearly for free:

1. **Live-App Git Time Machine:** Click **History** on the bar inside `localhost:3000` and scrub through your repo's real Git commits (hydrated by `git_adapter.rs`) *inside your live app's current data & route*, then click **"Bring this button back"**!
2. **Parallel "Try 3 Directions" Swapper:** Ask a pin *"give me 3 ways to lay out this pricing card"* → Playground forks 3 zero-copy Takes (`take/a`, `take/b`, `take/c`) → a compact `[ Take 1 | Take 2 | Take 3 ]` switcher appears on the bar so you test all 3 interactive layouts with real data before saving the winner.
3. **Drag-and-Drop Images & Style References onto the Live App:** Drop a PNG/SVG from Finder onto an element while armed → stored in `BlobStore` (zero untracked files in git!), live-previewed via `/history/blob/<sha256>`, and written to disk only on **Save** (or used as a visual style reference on a comment pin).
4. **Pocket-Knife Quick Dials ("Dial the Last 15%"):** Clicking a `.pc` element surfaces a single minimal chip row above the comment composer for its declared **variants** (`default · loading · error`), **theme/page tokens**, and high-leverage spacing/radius nudges — without shipping a Figma sidebar.
5. **Gradual-Adoption Wedge ("Promote to `.pc`"):** Click any messy hand-written React/Tailwind or SwiftUI element in an existing app and click **"Extract to `.pc`"** → Playground creates a clean tokenized `.pc` component and rewires the callsite inside the Draft Take → live HMR preview → 1-click Save.
6. **Live Multiplayer & Cross-Surface Pairing:** Open `localhost:3000`, iOS Simulator, and Dotwork Studio on the same repo simultaneously — all three connect to the exact same `WorkspaceChannel`, sharing live draft Takes, pins, and presence in real time.

---

## 3. Minimal Occam's-Razor Architecture (4 Primitives, Zero Bolt-Ons)

Everything above collapses into **just 4 small primitives** layered cleanly on top of what `dotwork-server`, `paperclip-*`, and `@dotwork/ui` already provide:

```text
  LIVE APP (Dev Build Only — 0 Bytes in Prod)
  ┌─────────────────────────────────────────────────────────────────────┐
  │  Web: @dotwork/vite | @dotwork/webpack | <script /bar.js>           │
  │  Native: .dotworkDesignBar() (Swift #if DEBUG) | Compose debugImpl  │
  │                                                                     │
  │  ┌──────────────────────────┐    ┌───────────────────────────────┐  │
  │  │ Primitive 4: Live Bar UI │    │ Primitive 3: DraftOverlay     │  │
  │  │ • Closed Shadow DOM      │    │ • Vite load() / Webpack FS    │  │
  │  │ • Deep hit-test + badge  │    │ • Pre-validated HMR push      │  │
  │  │ • Instant/Batch pins     │    │ • Swift/Compose DevDraftStore │  │
  │  │ • Compare/Undo/Takes/Save│    │ • Native nativeCrop overlay   │  │
  │  └─────────────┬────────────┘    └───────────────▲───────────────┘  │
  └────────────────┼─────────────────────────────────┼──────────────────┘
                   │ WorkspaceChannel (WS)           │ Virtual TreeView
                   │ (normal Participant!)           │ + HMR invalidation
                   ▼                                 │
  ═══════════════════════════════════════════════════╧═══════════════════
                   HEADLESS DOTWORK KERNEL (dotworkd)
  ┌─────────────────────────────────────────────────────────────────────┐
  │  Primitive 1: LiveDraftSession (Thin Wrapper Over GraphHistoryStore)│
  │  • main (Disk + git_adapter.rs) ↔ take/live-bar/<id> (Zero-Copy)    │
  │  • Persists in ~/.dotwork/history/<project_hash>/ (zero git dirt!)  │
  │  • GET /draft/:take/tree & /history/blob/:sha256 (immutable CAS)    │
  │  • Save = prepare_composition (ImpactReport + 3-way merge) → commit │
  │  • Room threads/pins + FieldLocks + MCP tools (exact same hub!)     │
  └───────────────────────────────▲─────────────────────────────────────┘
                                  │
                     Decoupled AI Playground
            (Built-in Designer · Codex · Claude · Mothership)
```

---

### Primitive 1 — `LiveDraftSession` (`libs/rust/dotwork-server`)

**Zero new storage engines, zero new merge algorithms.** Reuses `GraphHistoryStore`, `git_adapter.rs`, `history_engine/compose.rs`, `room.rs`, and `channel.rs` verbatim:

1. **Take-Backed Draft Lifecycle:**
   - Opening a live-bar session attaches to (or lazily forks) a repo-scoped DAG Take: `take/live-bar/default` (or parallel `take/live-bar/<name>` for "Try 3 Directions").
   - Every edit made through the Design Bar (AI turn, quick variant/token dial, dropped image blob, or MCP agent edit targeting the draft) commits a normal `HistoryBeat` onto `take/live-bar/*` — **never writing to the working tree on disk**.
   - `p:filesystem` disk watcher continues advancing `main` independently whenever the developer edits files in VS Code or runs `git checkout` / `git pull`.
2. **Project-Scoped Local Persistence (Refresh-Safe, Git-Clean):**
   - `history_engine/persist.rs` already persists `journal.jsonl`, `trees/`, and `blobs/` under `~/.dotwork/history/<sha256(project_root)>/`.
   - On reconnect after a browser refresh or dev-server restart, `dotworkd` sees `ref("take/live-bar/default") != ref("main")` and reports `{ unsavedBeats: N, baseSha, draftSha, diskDivergedPaths }` so the bar immediately offers **Resume Draft / Discard** without losing or auto-committing anything.
3. **Virtual Tree Projection Endpoint (`GET /api/dotwork/sessions/:id/draft/manifest` & `/file`):**
   - Returns `{ activeRef, baseTreeSha, draftTreeSha, changedPaths: [{ path, kind, sha256 }], renderOk, diagnostics }`.
   - Every file read (`.pc`, compiled `.pc.tsx`/`.pc.css`, hand-written `.tsx`/`.css`, `.swift`/`.kt`, or binary asset via `/history/blob/<sha256>`) flows through the exact same `TreeView` lens unified in `d012f7a`.
   - **Pre-Flight Gate (Red-Screen Immunity):** Before broadcasting `draft_updated` to bundler clients, `dotworkd` validates `.pc` parse/typecheck and JS/TS syntax (via `oxc` in `dotwork-compiler`). If validation fails, the beat is marked `render_ok: false` and bundler HMR stays pinned to the last `render_ok: true` beat while surfacing the error cleanly on the pin.
4. **Atomic Two-Phase Save (`prepare_composition` → `apply_commit`):**
   - **Phase 1 (`Prepare`):** Calls existing `prepare_composition(main, take/live-bar/default)` which computes:
     - 3-way merge against any external disk edits (`base = LCA(main, draft)`), flagging true overlapping conflicts explicitly;
     - `ImpactReport` across Paperclip's multi-file import & token graph (`blast_radius`);
     - `FieldLock` validation.
   - **Silent Fast Path:** If `conflicts.is_empty()` and `blast_radius <= 1`, immediately proceeds to Phase 2 (1-click Save!).
   - **Review Path:** If `blast_radius > 1` or conflicts exist, returns candidate Before/After thumbnails + valid scope strategies (`Only this instance`, `New variant`, `Update everywhere`, `Detach copy`) for the bar's inline `ImpactGalleryDrawer`.
   - **Phase 2 (`Apply`):** Writes the resolved tree atomically to disk as a single forward `WorkspaceTransaction` (`1× Cmd+Z` Undo), advances `main`, and drops the draft Take ref.

---

### Primitive 2 — Dev-Only Provenance Emitters (`paperclip-html`, `paperclip-native`, `@dotwork/bundler-core`)

All strictly **off by default** in production builds (zero runtime or DOM overhead in prod):

1. **Paperclip Source Map & Single `data-pc-id` (`libs/rust/paperclip/src/source_map.rs` + `libs/rust/paperclip-html`):**
   - `paperclip::source_map::build_workspace_source_map` traverses every parsed `.pc` AST node across the workspace into a canonical `PcSourceMap` (`version`, `files`, `nodes`, `componentReuseCounts`) containing exact `startLine:startCol..endLine:endCol` spans, semantic `layerName`s (preferring component names over generic `root` and flagging bare unnamed `div` wrappers so UI breadcrumbs stay crisp), AST `parentId` chains, cross-file `instanceOf` links, referenced design tokens, and the exact verbatim `.pc` expression slice.
   - `paperclip-html` accepts `dev_provenance_file: Option<String>` (strictly `None` in production builds = 0 bytes) and emits just **one compact `data-pc-id="<file>#<source_id>"`** attribute (plus `data-pc-inst="<file>#<inst_id>"` on component calls) that indexes directly into `PcSourceMap` in O(1).
   - `dotwork-server` serves `GET /api/dotwork/sessions/{id}/draft/source-map` strictly from `TreeView` and mechanically resolves `pcId` + `instId` + `paperclip::inspect::inspect_node` into the exact AST expression, line span, evaluated styles/tokens, and caller instance expression before invoking the LLM (zero guessing!).
2. **Hand-Written JSX/TSX Fallback (`@dotwork/bundler-core`):**
   - In dev mode, a fast single-pass AST transform (using `oxc` / SWC / Babel) appends `data-dw-src="<rel_file>:<line>:<col>:<ComponentName>"` to host JSX elements that don't already carry `data-dw-node`.
3. **Native SwiftUI & Compose (`libs/rust/paperclip-native`):**
   - **SwiftUI (`swift.rs`):** Under `#if DEBUG`, wrap elements with `.dwNode("<file>#<source_id>", comp: "<Comp>", path: "<instance_path>")` (collecting `CGRect`s via `_DWBoundsKey` in `.named("_dw_root")` coordinate space) and read live token/style overrides from `@Environment(\.dwDraftStore)`.
   - **Compose (`compose.rs`):** Emit `Modifier.dwNode(...)` (no-op in release) + `LocalDotworkDraftStore.current` token/style reads.

---

### Primitive 3 — `DraftOverlayAdapter` (`@dotwork/bundler-core`, `@dotwork/vite`, `@dotwork/webpack`, `DotworkDevBar`)

1. **Shared `@dotwork/bundler-core` (New Workspace Package under `libs/bundler-core`):**
   - **Daemon Lifecycle Manager:** Looks up `~/.dotwork/daemons/<sha256(repo_root)>.json` (PID + port + bearer token). Reuses an existing `dotworkd` (e.g., if Studio is open) or spawns `dotwork serve --headless --ephemeral --project <root>` with parent-PID watchdog so orphaned daemons never linger.
   - **Virtual Overlay State Machine:** Subscribes to `dotworkd` WS events (`draft_updated`, `disk_changed`, `compare_toggled`). Maintains:
     - `mode: 'draft' | 'disk'` (toggled instantaneously by **Compare**),
     - `overlayMap: Map<absPath, { sha256, content, compiledJs?, compiledCss? }>`,
     - `lastGoodTreeSha: string` (guarantees red-screen immunity).
   - **Localhost Security & Multi-Project Isolation:** Proxies all browser bar traffic through the dev server's own origin (`/__dotwork/*`), injecting the per-launch bearer token server-side so `localhost:3000` (App A) and `localhost:3001` (App B) can **never** cross-talk or expose local daemon tokens to third-party pages.
2. **`@dotwork/vite` (Thin ~150-LOC Wrapper):**
   - `apply: 'serve'` (guaranteed 0 bytes in `vite build`!).
   - `resolveId` / `load`:
     - Intercepts `*.pc` imports → compiles via `dotworkd` (using `activeTreeSha`) into virtual `.tsx` + `.css` modules with HMR accept hooks.
     - Intercepts any project source file present in `overlayMap` when `mode === 'draft'` → serves the virtual draft bytes from memory instead of disk!
   - `transform`: stamps `data-dw-src` on dev `.tsx`/`.jsx` files.
   - `transformIndexHtml`: appends `<script type="module" src="/__dotwork/bar.js"></script>`.
   - `handleHotUpdate` / WS listener: when `draft_updated` or `compare_toggled` fires, invalidates *only* the affected module IDs in `server.moduleGraph` and sends a surgical Vite HMR `update` payload (preserving React state via Fast Refresh and hot-swapping CSS without remounting!).
3. **`@dotwork/webpack` (Thin ~180-LOC Wrapper):**
   - Registers a `DraftOverlayFileSystem` decorator wrapping `compiler.inputFileSystem` (`readFile`, `stat`, `readFileSync`, `statSync`) that serves `overlayMap` entries when `mode === 'draft'` and falls back to real `fs` otherwise.
   - Triggers Webpack's watchpack invalidation on only the changed virtual paths whenever `draft_updated` or `compare_toggled` arrives, letting standard `webpack-dev-server` HMR + React Refresh handle state-preserving updates.
   - Adds a tiny `.pc` Webpack loader calling the exact same `dotworkd` compile endpoint.
4. **Native Live Adapters (`DotworkDevBar` Swift Package & Android `dotwork-dev-bar`):**
   - **SwiftUI (`libs/swift/Sources/DotworkDevBar`):**
     - Guarded completely by `#if DEBUG` (Release compiles `.dotworkDesignBar()` to `self`).
     - `DotworkDevDraftStore` (`@Observable`) receives typed `StyleOverridePatch` deltas (`tokens`, `nodeStyles`, `activeVariants`) over WebSocket for 60fps in-place updates, plus `NativeCropOverlay` payloads (`base64 PNG` + `sourceId` + `CGRect`) for structural changes that require an Xcode rebuild.
     - Window-level `PassThroughOverlayWindow` (iOS) / floating `NSPanel` (macOS) sits above `.sheet`/`.popover` and sets `allowsHitTesting(false)` when dormant.
   - **Compose (`libs/android`):** Equivalent `debugImplementation` overlay + `LocalDotworkDraftStore` + `adb reverse` WS connection.

---

### Primitive 4 — Pluck-Only Live Bar Host (`@dotwork/live-bar`, Zero Re-Authored UI!)

**Core Rule: Almost zero new UI code.** Instead of authoring a second toolbar, second pin popover, second AI loading state, or second blast-radius modal, `@dotwork/live-bar` simply treats the live browser viewport as a `scale: 1` Stage and **plucks the exact existing pure `@dotwork/ui` stage components verbatim**:

- **Dormant Pill → Slimmed 2-Bar Dock (`StageToolbarPill` / `design-kit.dotproj`):** Starts as a tiny floating **Star (AI) / Dotwork pill** in the corner; clicking it (or `Cmd+.`) expands the existing compact dock (`Star / AI`, `Comment`, `Doodle`, `Queue`, `Compare`, `History`, `Undo`, `Discard`, `Save`).
- **Spatial Pins + Calm AI Loading (`PinOverlayLayer` — already in `libs/ui/src/views/stage/PinOverlayLayer.tsx`):** Reuses `CanvasPinMarker`, `CanvasPinComposer`, `CanvasPinActivityPill` (the pulsing ring + floating activity label while AI works!), `ThreadView`, and `StageDraftPin` untouched.
- **Spotlight Halo & Off-Screen Edge Arrows (`AttentionOverlay` — already in `libs/ui/src/views/stage/AttentionOverlay.tsx`):** Reuses `AttentionHaloSpec` + `AttentionEdgeArrowSpec` to spotlight where AI is currently working or highlight on-page blast-radius targets.
- **Blast-Radius Gallery Before Applying (`ImpactGalleryDrawer` — already in `libs/ui/src/views/stage/ImpactGalleryDrawer.tsx`):** Reuses the exact `gateVerdict` (`autoPass` vs `requireReview`), `strategy` toggle (**Apply Local (`detach`)** vs **New Variant (`fork`)** vs **Apply Global (`upstream`)**), and Before/After `ImpactGalleryCardItem[]` grid powered by Dotwork's existing UI engine!
  - **Smart, Non-Brittle Gallery Card Clicking:**
    1. If a clicked gallery card is **present in the current live DOM**, smoothly scroll to it and flash `AttentionOverlay` right on the live app.
    2. If it lives on **another route/modal** (where auto-navigating arbitrary host routers is fragile), clicking the card **expands its full Before/After preview right inside the drawer** (zero broken navigation!). If the host app *optionally* passes `onNavigate?(card)` (or a `.pc` screen declares `@route`), clicking can jump straight there too — plus a 1-click *"Open in Studio ↗"* escape hatch.
- **Optional Time Machine (`HistoryReelBar` + `DoodleLayer`):** Plucked directly from `libs/ui/src/views/stage/` whenever the user toggles History or Doodle.

#### Two-Layer Live Patching (Fastest Possible Visual Feel, Zero Cascade Fights)
When a draft edit lands from the AI or quick dials, `@dotwork/live-bar` + `@dotwork/bundler-core` apply updates across **two coordinated speed layers** with **one authoritative stylesheet**:
1. **Layer 1 — Transient In-Flight CSS / Token Patch (< 5 ms):**
   - For `.pc` style rules, `--dw-*` tokens, colors, spacing, typography, or text/attr tweaks, `dotworkd` pushes the exact `paperclip-html` CSS diff over `WorkspaceChannel` into a single transient `<style data-dw-flight="<draftSha>">` sheet — giving `< 5 ms` visual feedback before the bundler even wakes up.
2. **Layer 2 — Virtual Draft HMR / React Fast Refresh (~50–120 ms):**
   - Simultaneously (and for structural JSX, slot, prop, or JS/TS behavior edits in `code/*.ts` / host `.tsx`), `@dotwork/bundler-core` updates its in-memory `overlayMap` from `TreeView(draft)` and triggers surgical Vite/Webpack HMR.
   - The exact animation frame Vite/Webpack confirms HMR applied `draftSha` (or on **Compare** / **Discard**), `<style data-dw-flight>` is cleared — guaranteeing `< 5 ms` perceived latency with **zero double-stylesheet cascade fights** and zero stale overrides.

#### Self-Contained Shadow-DOM Bundle, Readiness Indicator & Keyboard Safety
- **Framework-Agnostic Pre-Bundled Runtime:** `/__dotwork/bar.js` is served from `dotworkd` as a **single self-contained dev ESM bundle** with its own private React instance isolated strictly inside the closed `<dotwork-design-bar>` Shadow Root (`all: initial`, `@dotwork/ui` `styles.css` + `stage.css`, `position: fixed; inset: 0; z-index: 2147483647; pointer-events: none`). Works identically in React 18, React 19, Vue, Svelte, Next, Solid, or plain HTML with zero version clashes and zero prod bundle bytes.
- **Zero-Mystery Readiness & Binary Discovery:** `@dotwork/bundler-core` resolves the `dotwork` binary cleanly (`DOTWORK_BIN` / workspace binary → optional platform npm package `@dotwork/cli-<os>-<arch>` → global `PATH`), and the bar header displays a quiet live readiness dot (`Designer ready` / `Connected · Claude Code` / `Local only · Connect AI`) so a user never submits a comment into an infinite spinner.
- Only the corner pill (dormant) or active HUD / hit-capture veil (armed) takes `pointer-events: auto`.
- When armed, `document.elementsFromPoint(x, y)` walks `data-dw-node` / `data-dw-path` / `data-dw-src` to build live `Box` coordinates + parent breadcrumbs (`Icon → Button → PricingCard`) for `PinOverlayLayer` and `AttentionOverlay` — zero layout polling when dormant.
- Global shortcut ignores editable `activeElement`; inside the bar composer, `keydown`/`keyup`/`keypress` call `stopPropagation()` inside the Shadow Root.

---

## 4. Homework Invariant & Adversarial Scenario Traceability

Every single requirement from [live-design-bar-homework.md](live-design-bar-homework.md) traces directly to one of the 4 primitives (zero orphan mechanisms):

| Homework Invariant / Edge Scenario | Exact Architecture Mechanism |
|---|---|
| **1. Zero disk mutation before explicit Save** | All edits commit to `take/live-bar/*` in `GraphHistoryStore` CAS (`~/.dotwork/history/`). Vite `load()`, Webpack `DraftOverlayFileSystem`, and Swift `DotworkDevDraftStore` project the draft purely in memory until `apply_commit`. |
| **2. Zero production footprint** | Vite `apply: 'serve'`; Webpack dev-only plugin; `emit_dev_provenance = false` in prod; Swift `#if DEBUG` no-op; Android `releaseImplementation` no-op artifact. |
| **3. Zero interference when dormant** | Closed Shadow DOM with `pointer-events: none` (only corner pill interactive); Swift `PassThroughOverlayWindow` (`allowsHitTesting(false)`); zero layout observers or rAF loops when dormant. |
| **4. Never trap keyboard input** | Global arm shortcut ignores editable `activeElement`; bar composer stops key event propagation inside closed Shadow Root. |
| **5. Never crash host app on bad draft** | `dotworkd` pre-validates `.pc` + `oxc` JS/TS syntax before updating `lastGoodTreeSha` or firing HMR invalidation; failed turns stay `render_ok: false` with inline retry. |
| **6. Never silently overwrite external disk edits** | `p:filesystem` advances `main` independently of `take/live-bar/*`; non-overlaid files live-update from `main`; Save runs `prepare_composition` 3-way merge (`LCA(main, draft)`) and surfaces true conflicts visually before writing. |
| **7. Never lose unsaved draft on refresh/restart** | `take/live-bar/*` + CAS blobs persist in `~/.dotwork/history/<project_hash>/`; reconnect detects `draft != main` and shows `N unsaved draft changes · Resume · Discard`. |
| **8. Honest fidelity on native platforms** | Style/token/variant deltas hot-patch live at 60fps via `DotworkDevDraftStore`; structural SwiftUI/Compose edits composite `DW Movie`'s `nativeCrop` preview over `CGRect` with an explicit `"Rebuild or Save"` pill. |
| **9. One atomic Save, one clean Undo** | `apply_commit` writes all resolved files atomically as one `WorkspaceTransaction` / forward `HistoryBeat` (`1× Cmd+Z` Undo). |
| **10. Strict visual isolation & modals/sheets** | Closed Shadow DOM (`all: initial`, `--dw-*` tokens, `z-index: 2147483647`) + top-layer `<dialog>` support on Web; `PassThroughOverlayWindow` / `NSPanel` above `.sheet`/`.popover` on Apple platforms. |
| **11. Zero surprise blast radius** | Save runs `prepare_composition` + `ImpactReport`: blast radius == 1 → silent 1-click Save; blast radius > 1 → inline `ImpactGalleryDrawer` with *Only this instance / New variant / Update everywhere / Detach*. |
| **12. App runtime state ≠ Design draft state** | Surgical module invalidation (Vite Fast Refresh / Webpack HMR / CSS injection) + Swift `@Observable` store preserve open modals, forms, scroll, and navigation across `Compare`, `Undo`, `Takes`, and `Discard`. |
| **13. Repeated list items & disappearing pins** | Provenance carries component + instance template identity (`FeedCard · repeated item`); pins whose target rect disappears park in `Off-screen pins (N)` and auto-reanchor when the element returns. |
| **14. Multi-project localhost isolation** | Dev server proxies `/__dotwork/*` on its own origin with a per-repo daemon token (`sha256(repo_root)`); App A (`:3000`) and App B (`:3001`) never share sockets, pins, or drafts. |
| **15. Architectural wall cleanliness** | Zero `dotwork-*` deps in `paperclip` / `paperclip-html` / `paperclip-lsp`; zero `std::fs` / GPU in `dotwork-runtime`; zero cross-designer imports; new packages (`@dotwork/bundler-core`, `@dotwork/vite`, `@dotwork/webpack`, `@dotwork/live-bar`) live cleanly under `libs/`. |

---

## 5. Phased Implementation Plan (Vertical Slices)

Each slice is independently shippable, testable, and passes `pnpm check:all`:

### Slice 1 — Headless `LiveDraftSession` & Dev Provenance (`dotwork-server` + `paperclip-html`)
- Add `emit_dev_provenance: bool` to `paperclip-html` (`data-dw-node`, `data-dw-path`, `data-dw-comp`, `__dwMeta`) + unit tests verifying **0 provenance attributes when `false`**.
- Expose `LiveDraftSession` endpoints on `dotwork-server` wrapping existing `GraphHistoryStore` Takes (`take/live-bar/*`), `git_adapter.rs` auto-hydration, pre-flight `render_ok` validation, virtual `/draft/file` + `/draft/manifest`, and 2-phase `prepare_composition` → `apply_commit` Save / Discard.
- Add `dotwork serve --headless --ephemeral` daemon discovery file (`~/.dotwork/daemons/<repo_hash>.json`) + parent-PID exit watchdog.

### Slice 2 — Batteries-Included `@dotwork/vite` + `@dotwork/live-bar` (Flagship Web Vertical Slice)
- Build `libs/bundler-core` (daemon lifecycle, virtual overlay map, pre-validated HMR invalidation, dev JSX `data-dw-src` transform, `/__dotwork/*` proxy).
- Build `libs/vite` (`@dotwork/vite` plugin: direct `.pc` imports, virtual draft `load()`, `transformIndexHtml` injection, Compare toggle, `apply: 'serve'` prod zero-leak test).
- Build `libs/live-bar` (`@dotwork/live-bar` closed Shadow-DOM Web Component authored in `.pc`: dormant pill, deep element hit-tester + breadcrumb, instant + batch commenting, doodle, Compare, Undo, Discard, Save + inline `ImpactGalleryDrawer`, Open in Studio).
- Verify end-to-end inside a real Vite + React example app (real state, modals, repeated list, `.pc` + hand-written JSX, browser refresh draft recovery, `git status` clean until Save, `vite build` 0-byte leak check).

### Slice 3 — `@dotwork/webpack` & Plain-HTML `<script>` Adapter
- Build `libs/webpack` (`DotworkWebpackPlugin` wrapping `compiler.inputFileSystem` with `DraftOverlayFileSystem` + `.pc` loader on top of `@dotwork/bundler-core`).
- Serve `/bar.js` standalone script from `dotwork-server` for non-bundler HTML apps.
- Verify Webpack 5 HMR demo with state-preserving draft edits + Compare + Save.

### Slice 4 — Native SwiftUI (`DotworkDevBar`) & Jetpack Compose (`dotwork-dev-bar`)
- Add `#if DEBUG .dwNode(...)` + `DotworkDevDraftStore` token/style reads to `paperclip-native` (`swift.rs`) and debug equivalents to `compose.rs`.
- Ship `DotworkDevBar` Swift target (`libs/swift/Sources/DotworkDevBar`) with `PassThroughOverlayWindow` / `NSPanel`, live 60fps style/token/variant hot-patching, `nativeCrop` structural preview compositing, and Bonjour/localhost `dotworkd` sync.
- Verify on `examples/prism-phone` (iOS Simulator + macOS) including `.sheet` targeting and Release build zero-byte verification.

### Slice 5 — Dream-Big Superpowers (Takes Swapper, Live Git Time Machine, Drop-to-Draft & "Promote to `.pc`")
- Wire `[ Take 1 | Take 2 | Take 3 ]` switcher and compact Git/Draft **History** scrubber into `@dotwork/live-bar`.
- Wire drag-and-drop image/reference onto live elements (`BlobStore` staging) and 1-click **"Extract to `.pc`"** action via Playground MCP.

---

## 6. Voice ("Point & Speak"), Mobile/iOS Polish & Final Pre-Flight Safeguards

1. **Tap-to-Speak & Multimodal "Point + Speak" (Zero-Keyboard Mobile Vibe Coding):**
   - On iOS/Android, popping a software keyboard covers ~45% of the live UI you are trying to design. Adding **Hold-to-Speak** directly on the Star/Pin button makes live mobile vibe coding effortless:
     - **Single-element voice pin:** Tap/scrub an element → hold mic → speak (*"make this warmer and tighten spacing"*) → live streaming transcript appears in the floating pill with a brief tap-to-edit / tap-to-cancel beat before dispatch.
     - **Multi-element deictic pointing:** While holding the mic, tapping multiple elements records `(offset_ms, node_provenance)` anchors alongside the transcript so *"make **this** badge match **this** accent"* resolves unambiguously.
   - **Native-first speech engines (zero heavy SDKs):** Apple `Speech` (`SFSpeechRecognizer` / on-device SpeechAnalyzer) on iOS/macOS, Android `SpeechRecognizer` on Compose, and Web `SpeechRecognition` (with optional `MediaRecorder` → `dotworkd` fallback) on browsers.
2. **Touch-First Hover Scrubbing & Edge-Snapping Pill (iOS / Android):**
   - Touchscreens have no mouse hover. When armed on iOS/Android, **touch-and-drag** scrubs across visible elements with a live highlight and a fingertip-offset breadcrumb (`+44pt` above the finger) so the user's thumb never hides the target; lifting drops the pin.
   - The dormant Star pill respects safe areas / Dynamic Island and snaps magnetically to left/right screen edges (never blocking `NavigationBar` back buttons or `TabBar` items).
3. **Clean Window-Isolated Visual Snapshots for AI Context:**
   - Every pin attaches a tight visual crop alongside structural provenance so AI sees *why* something looks cramped.
   - Because the Design Bar lives in a closed Shadow Root (Web) or separate `PassThroughOverlayWindow` / `NSPanel` (iOS/macOS), host window capture (`UIGraphicsImageRenderer` / `PixelCopy` / DOM capture) automatically **excludes the Design Bar chrome** so the bar never photobombs screenshots sent to AI.
4. **Physical iPhone Testing via Opt-In LAN / Bonjour Pairing:**
   - Simulator and macOS hit `127.0.0.1` directly. For a real physical iPhone on Wi-Fi, `dotwork serve --headless --lan` advertises `_dotwork._tcp` via Bonjour and pairs via a one-time QR / 6-digit code backed by `channel.rs`'s existing `ChannelGrant` bearer token (strictly `#if DEBUG`, localhost-only by default).
5. **Default-Safe Prop Evolution (No Broken Callsites During Live HMR):**
   - When a live-bar edit introduces a new prop on an existing `.pc` component, `dotworkd`'s pre-flight check enforces that either a default value is supplied or callsites are updated atomically in the same Draft Take — preventing broken props from ever reaching HMR or Swift compilation.
6. **Zero-Drift Cross-Platform Protocol & Paperclip Dogfooding:**
   - All platforms (Web, iOS/macOS SwiftUI, Android Compose) speak the exact same `WorkspaceChannel` + `LiveDraftSession` protocol and reuse `dotworkd`'s server-rendered `ImpactGalleryCardItem` Before/After PNGs (zero WebKit on iOS, native 120Hz feel, shared `tokens.pc` visual grammar).
