# Architecture — Chat-Native Taste Memory & Paperclip Portal Frames (`/** @frame */ namespace`)

> **Status:** Minimal Occam's-Razor Architecture Spec (Step 4 of Design Homework).  
> **Companion UX Homework:** [`docs/project-scrapbook-homework.md`](./project-scrapbook-homework.md).  
> **Verified Clean-Room Storyboard:** [`libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc`](../libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc).

---

## 1. Core Insight (Occam's Razor: Two Orthogonal Primitives)

Everything in the locked UX — chat-native visual steering, dialectical calibration, Midjourney-style on-canvas variation trees (`↻`), multi-device Full-App previews (`⊞`), isolated preview tokens, and 1-click commit (`✓`) — reduces cleanly to **two small, composable primitives** with zero new top-level Studio modes and zero architectural wall violations:

1. **Project-Scoped Taste Memory (`.dotproj/taste/`)** — Plain, git-friendly JSON + content-addressed media inside the project directory, completely invisible to compilers and production bundles, readable by Studio Chat and external MCP agents.
2. **Additive Paperclip Portal Frames (`/** @frame */ namespace`)** — A purely additive extension to `NamespaceDecl` in `paperclip` that lets a `namespace` hold scoped preview `tokens` alongside child `@frame` components/elements, giving Dotwork Studio both **Variation Trees** and **Breadcrumb Multi-Device Portals** using the exact same live `.pc` renderer it already runs.

No separate moodboard engine. No raster-to-code re-implementation step. No new `dotwork-*` dependencies inside `paperclip`.

---

## 2. Primitive 1 — Project-Scoped Taste Memory (`.dotproj/taste/`)

### 2.1 On-Disk Layout (Git-Friendly & Compiler-Isolated)

```text
<project>.dotproj/
├── project.json
├── pc/
│   ├── tokens.pc
│   └── VesperNotes.pc
└── taste/                         # Strictly excluded from compilation & exports
    ├── taste.json                 # Atomic notes + versioned Locked Direction
    ├── proposals.json             # Optional pending approval-gated AI/MCP proposals
    └── media/
        └── sha256-<hash>.<ext>    # Content-addressed images / motion contact strips
```

- **Why atomic + content-addressed:** Two teammates adding different notes or screenshots on separate branches merge cleanly in git without monolithic binary conflicts or duplicate media files.
- **Hard isolation boundary:** `dotwork-compiler`, `paperclip-html`, `paperclip-native`, and `.dotwork` bundle exporters never read `taste/`. Taste Memory can never leak into production builds or copyrighted asset bundles.
- **Wall compliance:** All file I/O lives in `dotwork-server` / `dotwork-cli` (never in `dotwork-runtime`, keeping `dotwork-runtime` 100% zero-I/O).

### 2.2 Minimal `taste.json` Contract

```json
{
  "version": 1,
  "activeRevision": 3,
  "influence": 72,
  "revisions": [
    {
      "rev": 3,
      "name": "Zen Washi",
      "createdAt": "2026-12-11T22:00:00Z",
      "summary": "Clean daylight paper with fine cotton grain, whisper hairlines, soft hand-finished corners, moss accents, and classic serif titles.",
      "guardrails": [
        "No 0px boxy 90s borders or harsh color-blocking",
        "No glossy gradients or competing neon badges"
      ],
      "anchorNoteIds": ["note_dusk_pergola", "note_washi_capture"],
      "sourceTokenSnapshot": "tokens.pc#rev3"
    }
  ],
  "notes": [
    {
      "id": "note_dusk_pergola",
      "polarity": "positive",
      "inDirection": true,
      "tags": ["match-vibe", "color-mood", "surface"],
      "title": "Dusk pergola & paper grain",
      "caption": "Warm cedar highlights, muted moss accents, calm daylight surface — never literal color-blocking.",
      "media": "media/sha256-a6954de3.jpg",
      "crop": null,
      "createdAt": "2026-12-11T21:10:00Z"
    },
    {
      "id": "note_avoid_glossy",
      "polarity": "anti",
      "inDirection": true,
      "tags": ["avoid"],
      "title": "Avoid: Glossy SaaS cards",
      "caption": "Too shiny, too many borders and competing pills.",
      "media": "media/sha256-91cd02ef.png",
      "crop": null,
      "createdAt": "2026-12-11T21:14:00Z"
    }
  ]
}
```

- **1-Click Revert:** `revisions[]` is append-only; reverting simply activates a prior `rev` (appending a new pointer or moving `activeRevision`) without destroying history.
- **Turn-Only Pause:** Stored strictly in transient composer UI state (`pausedForTurn: boolean`), never written to `taste.json`.
- **Anti-Reference Quarantine:** `polarity: "anti"` notes are serialized into a dedicated `AVOID / DO-NOT-MATCH` prompt section and excluded from positive visual anchors to prevent "Pink Elephant" leakage.
- **Motion References:** Dropped GIFs/short videos generate a compact contact strip (`media/sha256-<hash>-strip.jpg`) + duration/pacing metadata so both multimodal and still-image external agents receive honest motion cues.

### 2.3 Deterministic Steering Precedence

Every AI turn (Studio Chat or external MCP agent) resolves context in strict priority order:
1. **Current turn prompt & explicit turn attachments** (plus `pausedForTurn` override).
2. **Locked `.pc` layers (`🔒`) & explicit `tokens.pc` constraints.**
3. **Project Taste Memory** (`revisions[activeRevision]` + `inDirection: true` notes, weighted by `influence`).
4. **Target/framework defaults.**

### 2.4 Dialectical Calibration Pipeline

When a creator drops an abstract reference or requests direction calibration:
1. **Split:** Generate 2–3 distinct candidate takes as live `.pc` frames on the canvas (see Primitive 2).
2. **Gut Reaction & Taste Diff:** Translate user feedback into explicit **Cut / Keep / Shift** edits on a candidate brief.
3. **Blind Multi-Screen Proof (`⊞ Full App`):** Render true-to-device screens (`Desktop 1440×900`, `Settings 1280×800`, `iOS 390×844`) from the candidate brief + scoped preview tokens without copying source reference pixels.
4. **Lock (`✓`):** Append a new `TasteRevision`, optionally sync preview tokens into `tokens.pc` with user confirmation, and archive unchosen takes.

### 2.5 MCP & External Agent Parity (`dotwork-server`)

Expose two narrow, read-and-propose MCP tools (no silent writes):
- `dotwork_taste_read`: Returns active `TasteRevision`, `influence`, `inDirection` notes (split into positive vs. `avoid`), and media paths/contact strips.
- `dotwork_taste_propose`: Appends an approval-gated proposal to `taste/proposals.json` (checked against `baseRevision` so stale proposals flag themselves cleanly instead of clobbering manual edits). Studio surfaces pending proposals quietly inside the `✦` Chat stream.

---

## 3. Primitive 2 — Additive Paperclip Portal Frames (`/** @frame */ namespace`)

### 3.1 Paperclip AST Extension (`libs/rust/paperclip/src/ast.rs`)

`NamespaceDecl` today already supports scoped `tokens`, `variants`, `token_variants`, `styles`, `triggers`, `transitions`, and nested `namespaces` ([`ast.rs:1277-1300`](../libs/rust/paperclip/src/ast.rs#L1277-L1300)). Adding **three optional, serde-defaulted fields** enables Portal Frames with **zero breaking grammar changes** (Wall 1 compliant):

```rust
pub struct NamespaceDecl {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,              // NEW: carries /** @frame(...) @portal(...) */
    pub is_public: bool,
    pub name: String,
    // ...existing types, tokens, fonts, variants, token_variants, styles, triggers, transitions...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentDecl>,       // NEW: live portal components / device screens
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<Element>,                 // NEW: anonymous @frame elements inside a namespace
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<NamespaceDecl>,       // EXISTING: enables nested branches & portals!
    pub span: Span,
}
```

### 3.2 Concrete `.pc` Syntax Example

```pc
/**
 * @frame(x: 520, y: 560, width: 1280, height: 800)
 * @portal(label: "2b · Tactile Cedar", parent: "take_2_warm_cedar")
 */
namespace Take2b_TactileCedar {
  // Isolated preview tokens — editing these updates all 3 device screens in lockstep
  // while leaving root tokens.pc completely untouched until the user taps [✓].
  token surfacePaper = #F6F3EC
  token cedarTrim    = #DFC793
  token inkSlate     = #233750
  token hairline     = rgba(35, 55, 80, 0.12)

  /** @frame(x: 40, y: 40, width: 1440, height: 900) */
  component VesperNotesDesktop { /* ... */ }

  /** @frame(x: 40, y: 1020, width: 1280, height: 800) */
  component ExportPrefsDesktop { /* ... */ }

  /** @frame(x: 1560, y: 40, width: 390, height: 844) */
  component VesperNotesIOS { /* ... */ }
}
```

Look at why this is Occam's razor at its finest:
- **Isolated preview tokens come for free:** `NamespaceDecl` *already* scopes `token` declarations! Steering `"Soften the borders slightly"` inside `⊞ Full App` mutates `Take2b_TactileCedar.hairline` and instantly live-updates Desktop, Settings, and iOS together while `tokens.pc` stays 100% clean.
- **Compiler & export isolation comes for free:** Non-public (`is_public == false`) `@portal` namespaces are compiled for Studio live preview (when navigated into) and skipped by `paperclip-html` / `paperclip-native` production codegen unless promoted.
- **Zero `dotwork-*` leakage into `paperclip`:** `paperclip` only knows generic `/** @frame */ namespace` containers and doc tags — Studio interprets `@portal(...)` for breadcrumb UX (Wall 3 compliant).

### 3.3 Studio Portal Navigation & Breadcrumb State (`libs/studio`)

Add a minimal navigation stack to Studio's Stage state:

```ts
export interface PortalBreadcrumbEntry {
  namespaceId: string;
  label: string;          // e.g. "2b · Tactile Cedar"
  savedViewport: Viewport; // Restored seamlessly on Esc / pop-out
}

// Root stage: portalPath === []
// Inside ⊞ Full App: portalPath === [{ namespaceId: "Take2b_TactileCedar", ... }]
```

| User Action | Where It Appears | Exact Engine Operation |
|---|---|---|
| **`↻` (Roll)** on candidate card | Variation Tree (Root / Parent) | Generates 3 sibling `@portal` namespaces/components (`2a`, `2b`, `2c`) with `parent` metadata and auto-placed non-overlapping `@frame(x, y)` coordinates directly below the parent card. |
| **`⊞` (Full App)** on candidate card | Variation Tree (Root / Parent) | Lazily populates (or opens existing) true-to-device `@frame` screens inside that candidate's `namespace` (Desktop `1440×900`, Utility `1280×800`, iOS `390×844`) and pushes it onto `portalPath`. |
| **`↻` (Roll)** in Breadcrumb Bar | Inside `⊞ Full App` Portal | Re-rolls a sibling variation of the *whole* portal direction (updating scoped preview tokens + device screens or creating sibling `2d` and switching `portalPath`). |
| **`✓` (Keep / Commit)** | Candidate card OR Breadcrumb Bar | **Single atomic AST transaction:** (1) promotes chosen component(s) to root `public component` and optionally merges scoped preview `tokens` into `tokens.pc`; (2) snapshots & removes unchosen sibling `@portal` namespaces into the **Change Reel / History** store (so `⌘Z` or History restores the whole branch anytime); (3) offers/records a `TasteRevision` update; (4) pops `portalPath` to root. |
| **`Esc` / Parent Breadcrumb** | Inside `⊞ Full App` Portal | Pops `portalPath` and restores `savedViewport` cleanly. |

### 3.4 Collision-Free Branch Auto-Layout

When `↻` spawns children beneath a parent card `P(x, y, w, h)`:
- Place child row at `y' = P.y + P.h + BRANCH_GAP_Y`, centered horizontally on `P.x + P.w / 2`.
- Run a lightweight single-pass horizontal shift on sibling branch subtrees (standard tidy-tree bounding-box separation) so rolling `1` *and* `2`, or rolling `2b` a second generation deep, never overlaps adjacent columns on the infinite canvas.

---

## 4. Phased Implementation Plan

| Wave | Scope | Packages Touched | Verification |
|---|---|---|---|
| **Wave 1 — Additive Portal AST** | Add `doc`, `components`, `frames` to `NamespaceDecl`; parse + `pc-fmt` round-trip + semantic resolution; exclude non-public `@portal` namespaces from production codegen; unit + snapshot tests. | `libs/rust/paperclip`, `libs/rust/paperclip-html`, `libs/rust/paperclip-native`, `libs/rust/paperclip-lsp` | `RUSTC_WRAPPER='' pnpm check:fast` + `paperclip` parser/serializer tests |
| **Wave 2 — `.dotproj/taste/` & Taste Memory Drawer** | Persist `taste/taste.json` + content-addressed `media/` in `dotwork-server`; add `dotwork_taste_read` & `dotwork_taste_propose` MCP tools; ship Taste Memory Drawer, unified composer strip (with turn-only pause), and `⌘/` Spotlight taste actions using clean-room Kit. | `libs/rust/dotwork-server`, `libs/studio`, `libs/ui` | `pnpm check:fast` + unit tests for git mergeability, anti-ref quarantine, and export isolation |
| **Wave 3 — Variation Tree (`↻`/`⊞`/`✓`) & `portalPath` Breadcrumb** | Render corner `↻`/`⊞`/`✓` overlays on candidate cards; add `portalPath` breadcrumb navigation with top-bar `↻`/`✓`/`Esc`; implement atomic `✓` promotion + Change Reel sibling archiving + tidy-tree auto-layout. | `libs/studio`, `libs/ui`, `libs/rust/paperclip` (mutator) | `pnpm check:all` + live Studio e2e flow test |
| **Wave 4 — Dialectical Calibration & Multi-Device Generation** | Wire Split → Gut Diff → Blind Multi-Device Proof (`Desktop` + `Settings` + `iOS`) into the Chat agent loop using scoped preview tokens and `TasteRevision` locking. | `libs/rust/dotwork-server`, `libs/studio` | Full `pnpm check:all` + blind multi-screen consistency eval |

---

## 5. Architectural Wall Checklist (`scripts/check-walls.mjs`)

- [x] **Wall 1 (`.pc` grammar compatibility):** `NamespaceDecl` additions (`doc`, `components`, `frames`) are 100% additive; all existing `.pc` files parse and format identically.
- [x] **Wall 2 (`dotwork-runtime` purity):** Zero `std::fs`, `wgpu`, or `naga` added to `dotwork-runtime`; Taste Memory I/O lives exclusively in `dotwork-server` / `dotwork-cli`.
- [x] **Wall 3 (`paperclip` purity):** Zero `dotwork-*` dependencies added to `paperclip`, `paperclip-html`, or `paperclip-lsp`; `@portal` semantics live in Studio, while `paperclip` only provides generic framed namespaces.
- [x] **Wall 4 & 5 (Workspace & Designer boundaries):** All Studio UI built strictly from `@dotwork/ui` clean-room Kit tokens; zero deep imports across workspace internals.
