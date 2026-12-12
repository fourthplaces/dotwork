# Architecture — Chat-Native Taste Memory, Variation Trees & Multi-Device Portal Navigation

> **Status:** Aligned Occam's-Razor Architecture Spec (Reconciled against landed `dotwork-designer-core`, `DotworkNativeDesigner`, and `dotwork-server::exploration` seams + Principal Architect review by GPT-6.3-Astra).  
> **Companion UX Homework:** [`docs/project-scrapbook-homework.md`](./project-scrapbook-homework.md).  
> **Verified Clean-Room Storyboard:** [`libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc`](../libs/ui/src/studio-cleanroom.dotproj/pc/w10-taste-memory-flows.pc).

---

## 1. Core Architectural Principle (Five Existing Boundaries, Zero Grammar Churn)

Everything in the locked UX — Chat-Native Taste Memory, dialectical calibration, Midjourney-style on-canvas Variation Trees (`↻` / `⊞` / `✓`), Multi-Device `⊞ Full App` Breadcrumb Portals (`Desktop 1440×900`, `Settings 1280×800`, `iOS 390×844`) with isolated live token previews, and atomic commit (`✓`) — plugs cleanly into **five existing Dotwork boundaries with ZERO Paperclip grammar changes required for v1**:

| Boundary | Owns | Must NEVER Own |
|---|---|---|
| **Universal Exploration** (`dotwork-server::exploration`) | Candidate lineage (`parent_candidate_id`, `parent_revision`), immutable revisions, branch-scoped runs, preview manifests, reflection diffs, clarifiers | Live workspace mutation, Paperclip grammar, concrete Studio UI |
| **Workspace History DAG** (`GraphHistoryStore` / `explore/*` Takes) | Isolated multi-file candidate trees (`pc/tokens.pc`, `pc/VesperNotes.pc`, `pc/ExportPrefs.pc`), immutable `TreeView` preview compilation, atomic undoable promotion | Public Change Reel pollution or production export leakage |
| **Paperclip** (`paperclip` / `paperclip-html` / `paperclip-native`) | Authored `.pc` documents, `@frame` artboards, tokens, semantic graph, target codegen | Exploration lineage, candidate state, or `dotwork-*` dependencies |
| **Portable Designer Core** (`dotwork-designer-core`) | `EditingScopeKind::Portal` stack, breadcrumb derivation, camera save/restore contracts, `Esc` unwinding (`PopPortalScope`), authoritative `transition_exploration` | Server I/O, filesystem, GPU/WebKit, or target-ID branching |
| **Project Taste Memory** (`.dotproj/taste/`) | Durable, git-mergeable atomic notes, immutable direction revisions (1-click Revert), `Avoid` guardrails, `Influence`, content-addressed media, approval-gated proposals | Production build assets or unapproved silent rewrites |

> **Why we explicitly do NOT extend `NamespaceDecl` for v1:**  
> `dotwork-server/src/sessions/exploration.rs` already isolates multi-file candidate patches inside private `explore/<exp>/<candidate>-r<rev>` DAG Takes without ever touching live `.pc` files on disk, and `sessions/history.rs` (`history_compile_beat` / `compile_history_tree_view`) already compiles `PcGraph` against an immutable `TreeView`. Encoding exploration trees into `NamespaceDecl` inside live `.pc` files would duplicate exploration lineage, conflate language visibility (`is_public`) with workspace production eligibility, and require invasive parser/formatter/LSP/codegen changes. If framed `/** @frame */ namespace` becomes useful later for *authored production documents*, it should ship as an independent Paperclip feature completely decoupled from exploration.

---

## 2. Unified Subsystem Designs

### 2.1 Exploration Lineage, Multi-Device Preview Manifest & Live Scoped Token Overlays

```text
Exploration
└── Candidate 2 @ r1  (private Take: explore/<exp>/cand-2-r1)
    ├── Candidate 2a @ r1
    ├── Candidate 2b @ r1  (private Take: explore/<exp>/cand-2b-r1)
    │   ├── pc/tokens.pc           # isolated candidate tokens (main tokens.pc untouched)
    │   ├── pc/VesperNotes.pc      # Desktop 1440×900 + iOS 390×844 frames
    │   ├── pc/ExportPrefs.pc      # Settings 1280×800 stress-test screen
    │   └── previewManifest        # target-neutral view list (doc, frame, logical size, role)
    └── Candidate 2c @ r1
```

- **Target-Neutral Preview Manifest:** Each immutable candidate revision may carry a compact `previewManifest` declaring its views (`id`, `label`, `documentPath`, `frameId`, `logicalSize: { width, height }`, `role: "primary" | "stress_test"`, `playbackRequirements`). Existing Paperclip `@frame` declarations inside the candidate's isolated Take documents are sufficient — zero `.pc` syntax changes.
- **Mapping the Locked `↻` / `⊞` / `✓` Controls:**

| User Action | Where It Lives | Engine / Host Operation |
|---|---|---|
| **Card `↻`** | Variation Tree (Root) | `StartExplorationRequest { intent: "generate", count: 3, base: { candidateId, revision } }` forked from the inspected candidate's private Take (never live `main`), fenced to that branch so concurrent sibling rolls survive. |
| **Card `⊞`** | Variation Tree (Root) | Pushes `EditingScopeKind::Portal` in `dotwork-designer-core`; lazily materializes missing multi-device views (e.g. Desktop + Settings + iOS) into a new immutable revision of that candidate if not yet present. |
| **Portal Steering** | Inside `⊞ Full App` Chat | Live scrubbing applies an ephemeral in-memory token overlay over the candidate's immutable `TreeView` so Desktop, Settings, and iOS update in lockstep without mutating live workspace state. Accepted chat turns materialize a new immutable revision (`r+1`). |
| **Portal `↻`** | Top Breadcrumb Control Bar | Generates a fresh whole-direction sibling candidate (e.g., `2d`) and switches the active `PortalScope` explicitly. |
| **`✓` (Commit)** | Candidate card OR Breadcrumb Bar | Runs **Promotion Plan** via `SessionStore::exploration_promote` (Section 2.4). |
| **`Esc` / Parent Breadcrumb** | Inside `⊞ Full App` | `PopPortalScope` in `dotwork-designer-core` — restores exact parent viewport & selection. |

- **Consolidate Third Variation Path:** Converge `session_propose_variations` (`dotwork-server/src/mcp.rs:2304` → `variations.propose` / `staging.proposals`) onto Universal Exploration so Chat, MCP, and canvas share one variation model.

---

### 2.2 Portable Portal Navigation in `dotwork-designer-core` (Web + Native macOS Parity)

No Web-only `portalPath`. Extend [`libs/rust/dotwork-designer-core/src/selection.rs`](../libs/rust/dotwork-designer-core/src/selection.rs) and [`cancellation.rs`](../libs/rust/dotwork-designer-core/src/cancellation.rs) directly so **Web/Tauri Studio** (`dotwork-designer-wasm`) and **Native macOS SwiftUI/Metal** (`dotwork-designer-ffi` → `DotworkDesigner` / `DotworkNativeDesigner`) execute identical transitions:

```rust
pub enum EditingScopeKind {
    Document,
    Mount,
    Component,
    Portal, // NEW
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalScope {
    pub exploration_id: String,
    pub candidate_id: String,
    pub revision: u32,
    pub return_viewport: ViewportSnapshot, // portable renderer-independent camera
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_selection: Option<NodeRef>,
}
```

- **Escape Unwinding (`cancellation.rs`):**
  - Add `top_scope_is_portal: bool` to `EscapeContext` and `SelectionUnwindAction::PopPortalScope`.
  - Preserve the strict **one-layer-per-Escape** invariant: active gestures, blocking modals, popovers, pins, and nested selections unwind first; at the portal boundary, a single `Esc` pops `PortalScope` and emits a camera-restore effect back to `return_viewport`.
  - Update [`NativeStudioReducer.swift:401`](../libs/swift/Sources/DotworkDesigner/NativeStudioReducer.swift#L401) so native macOS passes full scope context (including empty-selection portal scopes) into `decide_escape`.
- **Two Identity Traps Avoided Explicitly:**
  1. **`ScopePushed` deduplication:** Must key Portal scopes by `(exploration_id, candidate_id, revision)` — never just `instance_virt_id + source_file`, which collides across two candidates viewing `VesperNotes.pc`.
  2. **`ScopeRemapped` preservation:** Portal scopes reference candidate Take artifacts, not live document nodes, and must survive live document remaps untouched.
- **Single Authoritative Exploration Reducer:** Converge [`libs/studio/src/domains/exploration/index.ts`](../libs/studio/src/domains/exploration/index.ts) onto `dotwork-designer-core`'s exported `transition_exploration` (WASM + FFI) verified by shared serialized transition fixtures across Rust, WASM, and Swift.
- **Breadcrumb Bar Derivation:** The floating top pill derives directly from the active `EditingScope`: inside `Portal`, per-card corner actions hide and the top bar exposes `Project › ⊞ <label> | [↻] [✓] | Esc`.
- **Honest Native Surface Scope:** `DotworkNativeDesigner` (`libs/swift/Sources/DotworkNativeDesigner/main.swift`) currently hosts `BrushworkAuthoringAdapter` on Metal; Paperclip multi-device previews render on surfaces whose engine/client offers support that profile (Wall 15d & Wall 20 compliant), while `PortalScope` navigation itself works across every engine and client.

---

### 2.3 Single Durable Project Taste Authority (`.dotproj/taste/`)

Replace `ExplorationService`'s in-memory / `DOTWORK_EXPLORATION_DIR/taste/<workspace>.json` storage with a single server-owned **Project Taste Repository** stored inside `.dotproj/taste/` (strictly excluded from compilers and production exports):

```text
<project>.dotproj/taste/
├── taste.json             # schemaVersion, monotonic memoryVersion, activeRevisionId, influence (0–100)
├── notes/
│   └── <note-id>.json     # independently git-mergeable atomic notes (positive | avoid, tags, crop, mediaDigest)
├── revisions/
│   └── <rev-id>.json      # immutable locked direction snapshots (summary, guardrails, noteSnapshots)
└── media/
    └── sha256-<hash>.*    # content-addressed images & motion contact strips
```

- **Why per-file `notes/<id>.json` + `revisions/<id>.json`:** Two teammates adding notes or capturing screens on different git branches merge cleanly with zero array conflicts, and **1-click Revert** creates a new monotonic `memoryVersion` pointing at an earlier immutable `revisions/<rev-id>.json` (preserving historical note content and never losing history).
- **One Source of Truth Across Exploration, Studio & MCP:**
  - `TasteSnapshot` (used by `ExplorationService` & engines) becomes a **bounded, read-only projection** of `.dotproj/taste/` (capped positive visual anchors; `avoid` notes serialized strictly as written guardrails — never mixed into positive visual anchors).
  - `Influence` (`0–100`) stays orthogonal to exploration's `drift` and `referencePull`.
  - Turn-only pause flows exclusively through `StartExplorationRequest.muteTaste` (never persisted to `taste.json`).
  - Pending AI/MCP proposals (`TasteDelta`) live in a separate ephemeral/unapproved proposal queue carrying `(proposalId, baseMemoryVersion)` — never inside approved project memory. `approve_taste_delta` validates `proposalId` + `baseMemoryVersion` (rejecting stale approvals cleanly) and requires durable disk flush before emitting `taste_memory_updated`.
  - External MCP tools (`dotwork_taste_read`, `dotwork_taste_propose`) read the exact same projection and submit through the exact same approval queue.
  - One-time migration imports legacy `DOTWORK_EXPLORATION_DIR/taste/<workspace>.json` snapshots into `.dotproj/taste/` and disables duplicate snapshot writes for project-backed workspaces.

---

### 2.4 Atomic Multi-Screen Promotion Plan (`SessionStore::exploration_promote`)

Current `exploration_promote` (`libs/rust/dotwork-server/src/sessions/exploration.rs:601`) applies a candidate patch wholesale and updates one active entrypoint. For Multi-Device `⊞ Full App` previews (where stress-test screens like `ExportPrefs` may be preview-only), promotion must accept an explicit, previewed **Promotion Plan**:

```rust
pub struct PromotionPlan {
    pub exploration_id: String,
    pub candidate_id: String,
    pub candidate_revision: u32,
    pub promote_documents: Vec<String>,       // explicit production files to commit
    pub exclude_preview_only: Vec<String>,    // stress-test screens kept out of production
    pub sync_tokens: bool,                    // optional approved merge into tokens.pc
    pub approve_taste_revision: Option<TasteDelta>, // optional Taste Memory lock
    pub active_entrypoint: Option<String>,
    // Optimistic concurrency guards included in idempotency digest:
    pub expected_workspace_epoch: u64,
    pub expected_workspace_rev: u64,
    pub expected_tree_sha256: String,
    pub expected_taste_memory_version: u64,
}
```

- **Guarantees:**
  1. Preview-only stress-test screens never leak into production files merely because they were rendered in `⊞ Full App`.
  2. When `sync_tokens == false`, validate the resulting `.pc` dependency graph before committing so promoted screens never reference missing tokens.
  3. Commit production file changes, optional token sync, and coordinated taste revision through **one undoable workspace transaction** with full plan idempotency.
  4. Retain the exploration's immutable revisions behind a single quiet **History receipt** so `⌘Z` / Undo restores both prior production state and the recoverable exploration tree.

---

## 3. Critical Landed-Code Defects to Fix First (Wave 1)

Source-level audit of the newly landed exploration code surfaced 7 concrete P0/P1 defects that must be sealed before building UI on top:

| Severity | Location | Defect | Fix |
|---|---|---|---|
| **P0** | [`service.rs:824`](../libs/rust/dotwork-server/src/exploration/service.rs#L824) | `taste_snap.or_else(\|\| rec.taste_snapshot.clone())` lets a `muteTaste: true` turn or retry silently resurrect prior taste. | Freeze effective `Option<TasteSnapshot>` per run (including explicit `None`) and replay that exact context on retry. |
| **P0** | [`sessions/exploration.rs:407`](../libs/rust/dotwork-server/src/sessions/exploration.rs#L407) | `create_take(..., None)` forks current live `main` at result arrival, and child rolls receive original `rec.base_pc_files`. | Pin the initial base beat; fork child takes from the inspected parent candidate's private Take and resolve its full virtual document map. |
| **P0** | [`service.rs:719`](../libs/rust/dotwork-server/src/exploration/service.rs#L719) | Global generation cancellation cancels unrelated sibling rolls when branching two candidates (`1` and `2`). | Fence generation, progress, and cancellation per branch/run while preserving exploration-wide immutable candidate tracks. |
| **P0** | [`engines/html.rs:891`](../libs/rust/dotwork-server/src/exploration/engines/html.rs#L891) | Fallback screen generator embeds `Steered by {taste.summary}` directly into generated production UI content. | Remove taste provenance strings from generated content; add sentinel export leakage tests. |
| **P1** | `sessions/history.rs` / `history_engine` | `history_beats` filters private refs inconsistently and `summarize_active_takes` excludes only `main`. | Enforce `explore/*` private Take filtering uniformly across history enumeration, events, mutation, and export. |
| **P1** | `sessions/exploration.rs` | `record_event` persists candidate events before `draft_take_ref` is staged (failed staging can return `None`). | Publish preview readiness only after successful Take staging so reconnects reconstruct the exact revision and Take. |
| **P1** | `exploration/service.rs` | `approve_taste_delta` accepts raw `TasteDelta` without proposal ID/version, and `persist_taste` ignores write errors. | Require `(proposal_id, expected_memory_version)` and durable flush before emitting `taste_memory_updated`. |

---

## 4. Four-Wave Execution Plan

| Wave | Scope & Deliverables | Exit Criteria |
|---|---|---|
| **Wave 1 — Seal Exploration Foundations** | Fix all 7 P0/P1 defects above (pinned parent Takes, branch-local generation fencing, `muteTaste` freeze, HTML provenance leak removal, private Take filtering, durable staging before readiness, proposal-ID/versioned taste commits); converge `session_propose_variations` MCP path; converge TS `domains/exploration` onto portable `dotwork-designer-core::transition_exploration`. | Concurrent sibling rolls survive; preview/retry never touch live workspace; sentinel taste text never appears in generated `.pc`; shared Rust/WASM/Swift reducer fixtures pass. |
| **Wave 2 — Durable Project Taste Memory** | Implement `.dotproj/taste/` repository (`taste.json`, `notes/<id>.json`, `revisions/<id>.json`, `media/<sha256>.*`), legacy snapshot migration, approval queue, `dotwork_taste_read` / `dotwork_taste_propose` MCP tools, Taste Memory Drawer (`Influence`, `Capture screen`, 1-click `Revert`, `Avoid` quarantine), unified composer strip (turn-only pause), and `⌘/` Spotlight actions. | Reopen, revert, stale approval rejection, missing-media placeholder, anti-reference quarantine, git merge, and zero-export-leak tests pass. |
| **Wave 3 — Variation Tree (`↻`/`⊞`/`✓`) & Portable Portal Scope** | Add `EditingScopeKind::Portal` + `PortalScope` + `PopPortalScope` in `dotwork-designer-core` (updating `ScopePushed` dedup, `ScopeRemapped`, and `NativeStudioReducer.swift`); add `previewManifest` + isolated live token overlay over immutable `TreeView`; ship on-canvas `↻`/`⊞`/`✓` overlays, tidy-tree branch layout, and Breadcrumb Control Bar (`↻`/`✓`/`Esc`). | `W10_08 → W10_07` flow works end-to-end; identical `EscapeContext` / `PopPortalScope` fixtures pass across Rust, WASM, and Swift; live token edits update all device screens without touching `tokens.pc`. |
| **Wave 4 — Atomic Promotion Plan & Conversational Calibration** | Extend `exploration_promote` with `PromotionPlan` + coordinated taste/token/screen commit + History receipt recovery; wire conversational Split → Gut Diff → Blind Multi-Device Proof → Lock loop into Chat. | End-to-end promotion and `⌘Z` Undo restore exact prior production + exploration state; preview-only stress-test screens never enter production files or exports. |

Every wave exits 0 on `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all`.

---

## 5. Architecture Wall Compliance (`scripts/check-walls.mjs`)

- [x] **Wall 1 (`.pc` grammar):** Zero Paperclip grammar changes in v1.
- [x] **Wall 3 (`stage-protocol` & `paperclip` purity):** `stage-protocol` stays dependency-free; `paperclip` / `paperclip-html` / `paperclip-lsp` stay 100% free of `dotwork-*` dependencies.
- [x] **Wall 15 / 15c (`dotwork-runtime` & `dotwork-designer-core` purity):** Zero I/O, server, compilation, or GPU code in `dotwork-runtime` or `dotwork-designer-core` (`#![forbid(unsafe_code)]`).
- [x] **Wall 15d (Native Designer):** `DotworkNativeDesigner` stays SwiftUI/Metal; WebKit stays isolated in its dedicated surface.
- [x] **Wall 20 (Target-agnostic Studio):** Studio discovers multi-device preview capabilities strictly through engine offers and preview manifests — zero concrete target-ID branching.
