# Architecture Specification — Universal Spatial Attention & Auto-Follow

> **Status:** Locked 11/10 Platform-Agnostic Architecture (Ready for Worktree Implementation)  
> **Homework Reference:** [spatial-pointing-and-auto-follow-homework.md](spatial-pointing-and-auto-follow-homework.md)  
> **Companion Core Spec:** [multiplayer-studio-blueprint.md](multiplayer-studio-blueprint.md)  
> **Goal:** One timeless, minimal, platform-agnostic **Attention Layer** that works identically across **8 distinct contexts** — Web Studio, Tauri Desktop, Embedded Host Panes (Mothership/IDE), Native Apple Designers (macOS / iPadOS / iOS SwiftUI + Metal), External LLMs (Claude / Codex / Antigravity), In-App Chat & Stage Pins, Multi-Device / Multiplayer Sessions, and Minimal Text Surfaces (Omono / CLI / Slack) — with zero browser-only assumptions in the protocol and zero server bloat.

---

## 1. The 8 Contexts We Design For (No Blind Spots)

Any design that leans on a browser URL bar, `BroadcastChannel`, or desktop sidebars breaks the moment Dotwork runs natively on an iPad or inside an embedded 480px pane. Conversely, a heavy server-push RPC subsystem with acks, queues, and custom pairing headers over-engineers the common case.

Every context Dotwork will ever live in fits into this 8-surface map:

| # | Context | Has URL Bar? | Layout / Input Reality |
|---|---|---|---|
| **1** | **Web Studio (Standalone Tab)** | Yes (`#hash` + `history`) | Full desktop viewport, floating left/right panels, mouse/trackpad |
| **2** | **Tauri Desktop (`dotwork-desktop`)** | Custom `dotwork://` + WebView | Multi-window native macOS app, Cmd-Tab backgrounding |
| **3** | **Embedded Surface (Mothership / IDE)** | Host controls iframe/view | Narrow/slim canvas pane; host app often owns the chat right beside it |
| **4** | **Native macOS / iPad / iOS (SwiftUI + Metal)** | **No** (`.onOpenURL` only) | Pure SwiftUI + Metal, zero WebView; touch/Pencil, compact sheet Inspector on iPad/iPhone, `scenePhase` |
| **5** | **External LLM (Claude / Codex / Antigravity)** | No UI (MCP + Markdown) | Separate app/terminal; talks to `dotwork-server` via MCP and emits text/links |
| **6** | **In-App Chat & Stage Pins (`<ThreadView />`)** | Inside Designer | Lives inside the same Designer process on Web, Desktop, or iPad |
| **7** | **Multiplayer + Multi-Device** | Mixed | Craig on Mac + iPad simultaneously; Alex on another iPad; personal MCP + shared room agents |
| **8** | **Minimal / Headless (Omono / CLI / Slack / Preview)** | Links / text only | No interactive canvas; must degrade cleanly to readable text + launch link |

---

## 2. The Core Architecture — 3 Orthogonal Layers

Just as Dotwork separates **Document State** (`StateOp`s) from **Sync** (`WorkspaceChannel`) from **Rendering** (`StageHost`), **Spatial Attention** splits cleanly into **3 tiny, orthogonal layers**:

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│  LAYER 1 — UNIVERSAL ADDRESS VALUE (`AttentionStop` / `TargetRef`)          │
│  Pure data (Rust serde · TypeScript · Swift Codable) — ZERO UI/URL coupling │
│  • Targets: node (artboard/nested/instance/entity) · region · layer ·       │
│             control · file  + optional read-only `preview` & `caption`      │
│  • Lossless dual codec: Canonical JSON  ⇄  Canonical URI (`#...` / dotwork:)│
└───────────────────────────────┬─────────────────────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────────────────────┐
│  LAYER 2 — THREE ATTENTION MODES (Zero Special Cases, ~60 Lines of Rust)    │
│  1. DIRECT   — Local click/tap/URI/host call (inherently user-initiated)    │
│  2. LIVE SHOW — One optional `pointer` field on `VolatilePresenceFrame`     │
│                 Server derives `(targetPrincipalId, targetSessionId)` from  │
│                 attested `on_behalf_of` / `threadId` author (fail-closed)   │
│  3. AMBIENT + OPT-IN FOLLOW — Existing presence + client `FollowArbiter`    │
└───────────────────────────────┬─────────────────────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────────────────────┐
│  LAYER 3 — SHARED `AttentionController` + `SurfaceAttentionAdapter` PORT    │
│  • Shared pure logic (TS & Swift): FollowArbiter, dwell/hysteresis,         │
│    isUserBusy lock, visibility-aware ("Cmd-Tab" / `scenePhase`) expiry,     │
│    `1 / N` tour stepper, `backStack`, and `computeSmartFraming()`           │
│  • Thin 5-method `SurfaceAttentionAdapter`: each form factor (Desktop,      │
│    Slim Embed, iPad/iPhone SwiftUI, Omono/CLI) renders attention natively!  │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Why This Is 11/10 (What We Eliminated Without Losing Anything)
- **Zero new WS event channels, zero 400ms ack timeouts, zero server `pendingSteer` queues, zero custom MCP pairing headers.**
- **Zero browser assumptions in the wire contract** — a pure SwiftUI + Metal iPad app connects to the exact same `WorkspaceChannel`, decodes `PresencePointer` via `Codable`, and runs the exact same 3-line decision rule.
- **Zero multiplayer steering leaks** — the old unscoped broadcast `emit_stage_focus_with_path` is retired completely; the server stamps `(targetPrincipalId, targetSessionId)` from attested transport identity and downgrades `intent` to `Ambient` for non-matching peers on fan-out.
- **Emergent Mac + iPad superpower for free:** Because `SessionRoster` tracks `last_active_at_ms` per UI session, asking Claude *"show me this"* automatically steers whichever device **you** were just touching (your Mac or your iPad — never both, never a teammate!), and a user can even send a view directly to their own companion iPad using the exact same primitive.

---

## 3. Layer 1 — Canonical `AttentionStop` & Dual JSON / URI Codec

### 3.1 Canonical Schema (Rust `serde` · TypeScript · Swift `Codable`)

```ts
export type TargetRef =
  | {
      kind: 'node';
      file?: string | null;
      /** Artboard (`frame:0`), component name, AST `sourceId`, `virtId`, or GPU/Brushwork `entityId`. */
      id: string;
      /** Optional 0-based index when a component appears multiple times on the page (`E9`). */
      instance?: number | null;
    }
  | {
      kind: 'region';
      file?: string | null;
      /** `[x, y]` pinpoint OR `[x, y, width, height]` box. */
      rect: [number, number] | [number, number, number, number];
      /** `'norm'` = 0..1 stage space (default, Brushwork/shaders/Lottie); `'world'` = canvas px. */
      space?: 'norm' | 'world' | null;
    }
  | {
      kind: 'layer';
      file?: string | null;
      /** Layers tree item ID (including virtual or hidden layers). */
      id: string;
    }
  | {
      kind: 'control';
      /** Inspector control ID (e.g. `motion.turbulence`, `role.accent`) or token (`--dw-accent`). */
      id: string;
      file?: string | null;
      /** Optional node/layer to contextualize before revealing the Inspector control. */
      nodeId?: string | null;
    }
  | {
      kind: 'file';
      file: string;
    };

export type PreviewFrame = {
  scene?: string | null;
  variant?: string | null;
  cue?: string | null;
  t?: number | null;
};

export type AttentionStop = {
  target: TargetRef;
  /** Concise human-readable caption (max 140 chars, sanitized plain text). */
  caption?: string | null;
  /** Strictly ephemeral runtime preview state — zero document mutation, zero Undo entry. */
  preview?: PreviewFrame | null;
  /** Default `false` (non-destructive spotlight); `true` also selects the target. */
  select?: boolean | null;
};
```

### 3.2 Lossless URI Projection (`encodeAttentionParams` / `parseAttentionParams`)
Every `AttentionStop` maps 1-to-1 to a compact, human-readable query string so it travels through links, terminals, Universal Links, and `#hash` fragments without losing fidelity:

| Target Kind | Canonical Params |
|---|---|
| `node` | `file=header.pc&node=NotificationBadge&instance=0&select=1&caption=Clips+at+320px` |
| `region` | `region=0.25,0.18,0.3,0.2&space=norm&scene=Dusk&t=1.4&caption=Sky+banding` |
| `layer` | `file=scene.pc&layer=layer-mist&caption=Hidden+mist+layer` |
| `control` | `control=motion.turbulence&node=Boat&caption=Lower+turbulence` |
| `file` | `file=settings.pc&caption=Settings+overview` |

Two standard URL wrappings for the exact same params:
- **Web / Embedded (`focusUrl`):** `http://127.0.0.1:8651/studio/?session=<id>&layout=slim#<params>` (fires `hashchange` in 0ms with zero page reload on open windows/iframes, and boots straight onto the target when opened cold).
- **Native Apple / Cross-App (`deepLink`):** `dotwork://session/<id>?<params>` (handled natively by SwiftUI `.onOpenURL` on macOS/iOS/iPadOS and Tauri deep-link handler).

---

## 4. Layer 2 — Three Attention Modes & Server-Derived Scope (~60 Lines of Rust)

### 4.1 One Optional Field on Existing `VolatilePresenceFrame` (`libs/rust/dotwork-server/src/channel.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PointerIntent {
    /// Passive spotlight/presence — never moves camera unless viewer opted into Auto-Follow.
    #[default]
    Ambient,
    /// Explicit "show me" — steers ONLY `target_session_id` / `target_principal_id`.
    Show,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresencePointer {
    pub id: String,
    /// 1 stop = single beacon; 2..12 stops = user-paced `1 / N` guided walkthrough.
    pub stops: Vec<AttentionStop>,
    pub intent: PointerIntent,
    /// Strictly server-derived (never trusted from client JSON).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_principal_id: Option<String>,
    /// Single most-recently-active `"ui"` session of `target_principal_id` (`E15`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_session_id: Option<String>,
    pub at_ms: u64,
    /// Server safety GC TTL (60s); each client owns its visibility-aware fade timer.
    pub expires_at_ms: u64,
}
```

### 4.2 Server-Enforced Scope Derivation (5-Line Fail-Closed Rule)
When any participant calls `presence.point` (over `WorkspaceChannel`) or MCP `session_point` / `session_select`:

1. **Activity tracking:** `ParticipantSession` maintains `last_active_at_ms: u64` (updated on user focus sync, pointer activity, or commands).
2. **Scope resolution when `intent == Show`:**
   - **Rule A (Thread-scoped — shared room agent / built-in Designer):** If `threadId` is supplied, read the latest human-authored `RoomEntryKind::Message` in `threadId` (within 10 min) and extract its server-attested `(author_principal_id, author_session_id)`. Target `author_session_id` if live & `"ui"`, else the highest-`last_active_at_ms` live `"ui"` session of `author_principal_id`.
   - **Rule B (Delegated personal agent — Claude / Codex / Antigravity via MCP or `ChannelGrant`):** Read `caller.principal.on_behalf_of`. Target the optional pinned `preferred_ui_session_id` (only if owned by that principal & live!), else the **single** highest-`last_active_at_ms` live `"ui"` session owned by that principal (`E15` — steers whichever device you were just using: Mac OR iPad, never both!).
   - **Rule C (Self cross-device handoff — human sending view to own companion device):** If a human passes `targetSessionId` belonging to their **own** `caller.principal.id` (e.g., Craig's Mac → Craig's iPad), allow `Show` strictly to that own session!
   - **Rule D (Human-to-other-human or unscoped peer):** Force `intent = Ambient`, `target_* = None` (consent-gated; teammates see a gentle spotlight/nudge or follow via Follow Mode).
3. **Abuse guard & privacy on fan-out:**
   - Per-caller token bucket: max `6` `Show` pointers per 10s; excess downgrades cleanly to `Ambient`.
   - When broadcasting `presence_volatile`, any subscriber whose `(principal_id, session_id)` does NOT match `(target_principal_id, target_session_id)` receives the frame with `intent: Ambient` and `target_*` stripped.
4. **Synchronous, Honest Tool Return (Zero Ack Timeout Complexity):**
   - Immediately returns `{ ok, pointerId, intent, targetSessionId, liveTargetWindows, focusUrl, deepLink }`.
   - `liveTargetWindows >= 1`: open Mac/iPad/Web Designer glides live with **zero clicks**.
   - `liveTargetWindows == 0`: agent knows honestly no live viewport is open and shares `focusUrl` / `deepLink`.
5. **Retire legacy broadcast:** Delete the unscoped broadcast in `emit_stage_focus_with_path` (`sessions/presence.rs:342`); `session_select` delegates straight to `presence.point` and returns `focusUrl` + `deepLink`.
6. **Awareness grounding:** `session_brief` & `session_observe` expose `studioUrl`, `deepLinkBase`, `pairedPrincipalId`, and `awareness[]` (each participant's `sessionId`, `name`, `activeDocument`, `selection`, `viewport`) so Claude/Codex can see *which* live window belongs to its human vs. other peers.

---

## 5. Layer 3 — Shared `AttentionController` + `SurfaceAttentionAdapter` Port

### 5.1 Universal 3-Line Routing Rule (Identical on Web, Desktop, Mac, iPad, iPhone)

```ts
const isDirectedAtMe =
  pointer.intent === 'show' &&
  (pointer.targetSessionId
    ? pointer.targetSessionId === mySessionId
    : pointer.targetPrincipalId === myPrincipalId);

if (isDirectedAtMe && !isPeerMuted(peerId)) {
  if (adapter.isUserBusy()) controller.enqueueNudge(pointer, 'user_busy');
  else controller.applyPointer(pointer);     // Immediate live glide + Cmd-Tab visibility beacon
} else if (followArbiter.shouldFollow(peerId, pointer)) {
  controller.applyPointer(pointer);          // Opt-in Auto-Follow (dwell + hysteresis)
} else {
  controller.showAmbientOrNudge(pointer);    // In-place halo if visible, else edge chevron / quiet pill
}
```

### 5.2 Shared Pure Logic (`@dotwork/studio`, Mirrorable 1:1 in Swift)
- **Nested & Imported Component Instance Resolution (`@dotwork/html-host`):**
  - Keep `boxes[sourceId]` untouched in `libs/html-host/src/patcher.ts:880-885` and emit companion `instanceRects: Record<string, InstanceRect[]>` via `instanceRectsUpdated`.
  - Resolves direct `rects` → `instanceRects` (with `1 of N · Next ›` switcher on multi-instance components, `E9`) → cross-file switch (via `pcProjectIndex`, 1500ms guard) → hidden-layer ghost outline (never mutating saved visibility, `Flow 6`) → calm `"not found"` toast (never `(0, 0)`, `E11`).
- **Smart Framing Geometry (`smartFraming.ts`):**
  - Unobstructed safe rect (`E8`) excluding open panels/toolbars.
  - **No-jiggle deadband (`E2`):** `>= 85%` inside inner `78%` of safe rect and screen size `[24px .. 92% safe]` → `shouldMove: false` (light up in place!).
  - **Context-preserving zoom clamp (`E3`):** Pad framing box to `max(w * 2.6, 280) × max(h * 2.6, 220)` and clamp zoom to `[0.15, 1.5]`.
  - **Cancellable glide (`E12`):** 260ms ease-out interpolation cancelled on frame 0 by user touch/wheel; instant snap under reduced motion.
- **Visibility-Aware Beacon Lifecycle ("Cmd-Tab / `scenePhase` Rule" — `E10`):**
  - Enters `armed_unseen` if `!adapter.isVisibleAndFocused()`; starts fade countdown (default 5s, hover-paused) ONLY once window/app becomes active & visible.
- **Guided Multi-Stop Walkthrough (`stops.length > 1`):**
  - Opens compact `1 / N · <caption> · ‹ Prev · Next › · Done` stepper (`←`/`→`/`Esc`), keeping the pre-tour spot on top of `backStack`.
- **`FollowArbiter` (Client Auto-Follow):**
  - 3 states: `Off` (default) · `Auto-Follow` (active speaker) · `Follow <Peer>`.
  - `DOC_SWITCH_DWELL_MS = 750` (`E1`), `SPEAKER_SWITCH_DWELL_MS = 1500` (`E5`), `BURST_TO_TOUR_THRESHOLD = 3`.
  - `adapter.isUserBusy()` hard lock (`E4`); instant frame-0 yield to `Paused` (+ 1-click `Resume`) on pan/zoom/canvas-select/`Esc`.
- **`backStack` (Depth 8):**
  - Captures `{ file, transform, selection, panelState, previewPlayback }` before jumps; 1-click `← Back` restores everything atomically with zero Undo pollution.

### 5.3 The 5-Method `SurfaceAttentionAdapter` Port (Idiomatic per Form Factor!)

```ts
export interface SurfaceAttentionAdapter {
  /** Frame & illuminate a canvas box or point (halo/ripple + caption + optional 1-of-N switcher). */
  revealCanvasTarget(req: {
    box?: Box | null;
    point?: [number, number] | null;
    hiddenGhost?: boolean;
    caption?: string | null;
    authorName: string;
    authorColor: string;
    instanceIndex?: number;
    instanceCount?: number;
  }): void;

  /** Reveal an Inspector control/token natively (sidebar pulse on Desktop; compact sheet on iPad/iPhone; popover on Slim Embed). */
  revealControl(controlId: string, caption?: string | null, authorColor?: string): boolean;

  /** Reveal a Layers tree row natively (expand & pulse on Desktop; breadcrumb pill on Slim Embed). */
  revealLayer(layerId: string, caption?: string | null, authorColor?: string): boolean;

  /** Show a non-blocking off-screen directional edge cue or cross-file "Show" pill. */
  showOffscreenNudge(nudge: OffscreenNudge): void;

  /** Visibility/focus & active-input queries (Web visibilityState/focus · SwiftUI scenePhase/touch). */
  isVisibleAndFocused(): boolean;
  isUserBusy(): boolean;
}
```

| Adapter Behavior | Web / Tauri Desktop | Embedded Slim Canvas (Mothership) | Native iPad / iPhone (SwiftUI + Metal) | Minimal Surface (Omono / CLI) |
|---|---|---|---|---|
| `revealCanvasTarget` | Safe-rect glide + CSS halo/ripple + caption | Full-frame glide + halo/ripple | Native Metal/SwiftUI spring glide + halo + light haptic | Plain-text summary + `focusUrl` / `deepLink` |
| `revealControl` | Opens right `Design` tab, scrolls & pulses `inspector-row-<id>` (no `.focus()`) | Compact floating control pill / highlights if Inspector visible | Presents compact SwiftUI sheet scrolled to control + pulse (swipe down = Back) | `"Control: <id>"` + link |
| `revealLayer` | Opens left panel, expands ancestors, scrolls & pulses `data-layer-id` | Canvas halo + sleek layer breadcrumb pill (doesn't crush narrow pane) | Expands native outline row in slide-over popover | `"Layer: <id>"` + link |
| History / Deep Links | Syncs `backStack` with `#hash` + `history.back()`; `<ThreadView />` intercepts `/studio/#...` & `dotwork://` in place; optional `BroadcastChannel` tab handoff | Host sets iframe `#hash` (0ms reload) or calls `adapter` | SwiftUI `.onOpenURL` parses `dotwork://` → `AttentionController`; native Back pill | Clickable link launches Designer |

---

## 6. Architectural Walls & Litmus Test Suite (`PF1–PF9`)

### Walls Verification (`AGENTS.md`)
- Zero `.pc` grammar changes; zero changes to `dotwork-runtime`, `paperclip`, `paperclip-html`, or `paperclip-lsp`.
- All Web Studio CSS strictly in `libs/ui/src/styles/`; zero cross-designer or deep `src/` imports; zero browser-only fields in Rust or `stage-protocol`.

### Litmus Tests (`PF1–PF9`)
| # | Test | Assertion |
|---|---|---|
| **PF1** | **Delegated MCP isolation (`E6`)** | Craig (`p:craig`, `sess-1`) + Alex (`p:alex`, `sess-2`) connected. Claude (`on_behalf_of: p:craig`) emits `intent: Show`. Server stamps `targetSessionId = sess-1`; Alex receives only `Ambient` with `target_*` stripped. |
| **PF2** | **Thread-scoped shared agent** | Alex asks in `pin-1`, Craig idle on `sess-1`. Shared agent points with `threadId: "pin-1"`. Server stamps `targetSessionId = sess-2` (Alex only). |
| **PF3** | **Multi-device active-window selection (`E15`)** | Craig has Mac (`sess-mac`, active 2s ago) and iPad (`sess-ipad`, idle 90s). Claude emits `Show` → targets `sess-mac` only. Craig touches iPad → next `Show` targets `sess-ipad` only. |
| **PF4** | **Self cross-device handoff vs. cross-peer rejection** | Craig's Mac sending `Show` to Craig's own iPad (`sess-ipad`) succeeds; Craig's Mac sending `Show` to Alex (`sess-2`) is downgraded to `Ambient`. |
| **PF5** | **No live window open** | 0 UI sessions connected → synchronous reply returns `liveTargetWindows: 0` + valid `focusUrl` and `deepLink`. |
| **PF6** | **Dual JSON ⇄ URI round-trip** | `encodeAttentionParams` / `parseAttentionParams` losslessly round-trip all 5 `TargetRef` kinds + `preview` + `select` + `caption` across both `#hash` and `dotwork://` formats. |
| **PF7** | **Imported component multi-instance (`E9`)** | `html-host` `measureRects()` populates `instanceRects`; resolving `Badge` with 3 instances returns exact bounds + `instanceCount: 3`. |
| **PF8** | **Smart framing, Cmd-Tab & `← Back` (`E2`, `E3`, `E8`, `E10`)** | Deadband returns `shouldMove: false`; 8×8 icon clamps `z <= 1.5`; unfocused window holds `armed_unseen` until `focus`; `← Back` restores prior state with zero `rev` bump. |
| **PF9** | **`FollowArbiter` dwell, hysteresis & yield (`E1`, `E4`, `E5`)** | 750ms doc dwell, 1500ms speaker lock, burst-to-tour folding, `isUserBusy` suppression, frame-0 yield on user touch. |

---

## 7. Phased Worktree Implementation Plan

```bash
git worktree add ../dotwork-spatial-pointing -b feat/spatial-pointing-auto-follow
```

1. **Wave 1 — Server Attention Presence & Dual URI Codec (`dotwork-server`):**
   - Add `TargetRef`, `PreviewFrame`, `AttentionStop`, `PointerIntent`, `PresencePointer` on `VolatilePresenceFrame`; add `last_active_at_ms` on `ParticipantSession`; add `presence.point` with 5-line fail-closed scope rule + fan-out privacy strip; retire unscoped `emit_stage_focus_with_path`; wire `session_point` & backward-compatible `session_select` returning `{ liveTargetWindows, targetSessionId, focusUrl, deepLink }`; expose `studioUrl`/`deepLinkBase`/`pairedPrincipalId` in `session_brief`/`session_observe`. Green **`PF1–PF5`**.
2. **Wave 2 — Pure Attention Core & Instance Rects (`@dotwork/html-host`, `@dotwork/stage-protocol`, `@dotwork/studio`):**
   - `instanceRects` in `patcher.ts`; `attentionUri.ts` (dual `#hash` + `dotwork://` codec), `smartFraming.ts`, `followArbiter.ts`, `attentionController.ts` + `SurfaceAttentionAdapter` interface, `WorkspaceChannelClient.point()`, and `backStack`. Green **`PF6–PF9`**.
3. **Wave 3 — Web/Desktop Adapter, Visual Affordances & Chat Parity (`@dotwork/ui`, `@dotwork/studio`, `designer.rs`):**
   - `WebStudioAttentionAdapter` (with slim-embed vs. full-desktop behavior), visibility-aware halo/ripple + caption + `1 of N` switcher, `1 / N` tour stepper, off-screen edge chevron + quiet nudge pill, `← Back` chip, Layers (`data-layer-id`) & Inspector row pulse, Presence bar `Auto-Follow` toggle, `#hash` + `dotwork://` interception in `<ThreadView />`, and `designer.rs` parity.
4. **Gate:** `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`.
