# Architecture — Unified `Committed ↔ Draft` Stream Mux & Universal Graph History

> **Status:** Locked Minimal Architecture (Single-pipe `Committed ↔ Draft` stream mux over a complete op-log + O(1) Merkle tree store, targeting every renderer identically — HTML, GPU/Brushwork/Lottie, iOS SwiftUI, Android/Kotlin Compose, VMs, and remote streamed clients).  
> **Grounded in:** [change-reel-homework.md](change-reel-homework.md), [multi-target-preview-architecture.md](multi-target-preview-architecture.md), [SURFACE_STREAM_PROTOCOL.md](SURFACE_STREAM_PROTOCOL.md), `workspace_store.rs`, `workspace_reactors.rs`, and `paperclip::doc_diff`.

---

## 1. The Single Unifying Principle

Every renderer in Dotwork — whether it is an in-browser HTML/CSS Shadow DOM, a WebGPU/Metal/Brushwork/Lottie canvas, a local iOS SwiftUI or Android Compose emulator, a VM, or a remote streamed/WebRTC client window — **already consumes one thing: incremental patches computed by diffing the currently displayed graph against the next graph.**

Therefore, **History Mode is NOT a separate viewer, NOT a separate renderer, and NOT a separate UI.**

It is simply a **Stream Mux** sitting between the **Graph Store** and the **exact same Renderer(s)** people are already looking at:

```
             ┌──────────────────────────────┐     ┌──────────────────────────────┐
             │     Committed Graph (HEAD)   │     │     Draft Graph (Beat T)     │
             │  • Live edits, AI, fs-watch  │     │  • O(1) tree_sha256 from log │
             │  • Writes disk & live Undo   │     │  • Optional parallel overlay │
             └──────────────┬───────────────┘     └──────────────┬───────────────┘
                            │                                    │
                            └─────────────────┬──────────────────┘
                                              ▼
                                 ┌─────────────────────────┐
                                 │    Active Source Mux    │  Swap: Committed ↔ Draft(T)
                                 │  (zero live mutation!)  │  Scrub: Draft(Tₐ) → Draft(Tᵦ)
                                 └────────────┬────────────┘
                                              │  diff(DisplayedTree → TargetTree)
                                              ▼
                                 ┌─────────────────────────┐
                                 │  Universal Patch Pipe   │  (Cached per target_id +
                                 │  (same diff/patch flow  │   content hash; 0 redundant
                                 │   all renderers use!)   │   recompiles on repeat/scrub)
                                 └────────────┬────────────┘
                                              │
                 ┌────────────────────────────┼────────────────────────────┐
                 ▼                            ▼                            ▼
       Browser StageHost            Native Target Runner          Remote / VM / Streamed
     (HTML / GPU / Lottie /       (iOS SwiftUI / Android         (WebRTC / SurfaceStream
      Brushwork — same host)       Compose — same stream)         client — same stream)
                 │                            │                            │
                 └────────────────────────────┼────────────────────────────┘
                                              ▼
                          Exact Same Stage UI, Hover & PinOverlay
                   • Top/bottom bars tuck away → bottom scrubber expands
                   • Blink-Compare = flip mux Draft(T) ↔ Committed
                   • Pin (sourceId) → AI Bring-Back onto Committed
                   • Commit → Lineage + Compat Check → Forward Tx on Committed
```

### Why This Is the Sharpest, Fastest, Cleanest Possible Design
1. **One Renderer, One Patch Pipe:** Studio never branches on target type or maintains a second "history viewer". Whether viewing HTML, Metal shaders, iOS SwiftUI, Kotlin Compose, or a remote VM stream, switching into History Mode simply flips the mux from `Committed → Draft(T)`, diffs `Displayed → Draft(T)`, and pipes patches straight into the active renderer(s). Exiting flips back `Draft(T) → Committed`, diffs those two graphs, and patches the renderer cleanly back to Live (automatically picking up any edits that landed on `Committed` while you were scrubbing!).
2. **Zero Live Corruption:** While the mux points at `Draft(T)`, the `Committed` graph remains completely untouched in the background (still able to receive agent/external edits quietly, pulsing `Live updated (+N)` at the right edge of the scrubber without yanking your playhead).
3. **Target-Specific Speed Optimizations Stay Encapsulated Inside Each Target's Patch Adapter (Zero Leak Into Studio Core):**
   - **HTML / CSS (`paperclip-html`):** Pre-computed / cached bidirectional `HtmlPatch[]` (`fwd`/`rev`, skipping `emit_react_tsx`) replayed locally inside `HtmlStageHost` at **< 0.3 ms/beat (120fps)**, falling back to `diff(Displayed → Target)` on arbitrary jumps.
   - **GPU / Skin / Brushwork / Lottie (`RenderHost` / `DotworkPlayer`):** Content-addressed uniform/param/scene patch swap at **< 1–5 ms/beat** inside the same running canvas.
   - **Heavy Native / VM / Streamed Targets (iOS SwiftUI, Android Compose, Flutter, Godot):** The target runner itself caches its settled `0x02 LosslessPng` + `sourceId` `rects` keyed by `(target_id, entry_path, tree_sha256)` right inside the shared `BlobStore`. When the patch pipe delivers `diff(prev_tree → next_tree)` during a fast scrub, the runner serves the cached frame + `rects` **over the exact same stream in < 1 ms** (zero `swiftc`/Gradle storms!), and only runs a live native rebuild when explicitly interacting or on a cold uncached beat (with latest-wins cancellation).

---

## 2. The 3 Core Primitives

### Primitive 1 — Complete Lossless Operation Log + O(1) Merkle Keyframes (`GraphHistoryStore`)

**Where:** `libs/rust/dotwork-server/src/workspace_store.rs` (+ `history_store.rs`).

Records **every** change across the entire dependency graph (`pc/*`, `code/*`, `engines/*`, `shaders/*`, `assets/*`, `ProjectMetaState`) as both an explicit chronological operation log **and** an O(1) immutable tree keyframe:

```rust
pub enum HistoryOp {
    Add    { path: String, after: DocRef },
    Edit   { path: String, before: DocRef, after: DocRef },
    Move   { from: String, to: String, before: DocRef, after: DocRef },
    Delete { path: String, before: DocRef },
}

pub struct HistoryBeat {
    pub id: String,                     // monotonic "b-000042"
    pub parent_id: Option<String>,      // preserves post-undo branch lineage
    pub rev: u64,
    pub at_ms: u64,
    pub author: String,                 // "user", "Claude", "Codex", "Designer", "fs-watch"
    pub by: String,                     // "user" | "ai" | "external"
    pub kind: BeatKind,                 // Edit | AiTurn | Bookmark | Restore | ExternalJump
    pub label: String,
    pub bookmarked: bool,
    pub bookmark_note: Option<String>,
    pub render_ok: bool,                // false on parse errors -> hidden from default playback
    pub ops: Vec<HistoryOp>,            // COMPLETE lossless log: adds, edits, moves, deletes
    pub meta_before: ProjectMetaState,
    pub meta_after: ProjectMetaState,
    pub tree_sha256: String,            // O(1) Merkle keyframe -> trees/<sha256> (path -> DocRef)
}
```

- **Why BOTH `ops` + `tree_sha256`:**
  - `ops` preserves exact provenance and `Move { from, to }` rename lineage.
  - `tree_sha256` (referencing immutable files in the deduplicated SHA-256 `BlobStore`) gives **O(1) random-access seek**, trivial `BTreeMap` diffs between *any* two graphs `(A, B)`, zero-copy `impl FileLoader for TreeView<'_>`, and safe compaction of unbookmarked minor beats (delete beat row + mark-and-sweep unreferenced blobs — zero delta-folding bugs!).
- **Git-clean local persistence:** Stored outside tracked git files (`~/.dotwork/history/<sha256(project_root)>/` with `blobs/`, `trees/`, `journal.jsonl`, `notes.jsonl`).
- **Coalescing & Undo:** Human drag/typing bursts coalesce via `coalesce_key` into one settled beat; normal `Cmd+Z` / `Cmd+Shift+Z` moves `Committed` cleanly without ever truncating `journal.jsonl`.

---

### Primitive 2 — `ActiveSource` Stream Mux & Universal Patch Projection

**Where:** `libs/rust/dotwork-server/src/workspace_reactors.rs`, `surface_runner.rs`, and `libs/studio/src/domains/stage/`.

1. **Pure Read-Only Projection:** Split `ReactorContext` into `reader: &dyn WorkspaceReader` (implemented zero-copy on `TreeView<'_>`) + `derived_sink: Option<&mut WorkspaceDocumentStore>` (`Some` for `Committed`, `None` for `Draft`).
2. **One Mux State per View:**
   ```ts
   type ActiveGraphSource =
     | { kind: 'committed' }
     | { kind: 'draft'; beatId: string; overlay?: Record<string, DocRef> };
   ```
   - **Scrubbing `Beat A → Beat B`:** Diff `DisplayedTree → Tree(B)` and emit patches down the exact same renderer pipe!
   - **Swapping `Draft(T) ↔ Committed` (Exit or Blink-Compare):** Diff `DisplayedTree → Tree(HEAD)` and emit patches down the exact same renderer pipe!
   - **Parallel Draft Editing:** Any optional edits made inside History Mode write solely into `overlay` over `Tree(T)` and patch the stage through the exact same pipe without touching `Committed` or disk!
3. **Target-Internal Fast Paths (Transparent to Studio):**
   - **Browser-patchable targets (`html`, `skin`, `brushwork`, `lottie`, `custom/*`):** Stateless content-addressed compile cache serves windowed bidirectional `PatchTape` (`fwd`/`rev`, skipping `emit_react_tsx`) so stepping adjacent beats runs locally in **< 0.3 ms**; arbitrary jumps (`Draft(T) ↔ Committed`) diff cleanly in one patch.
   - **Streamed/Native/VM targets (`swiftui`, `compose`, remote runners):** Target runner caches settled `(LosslessPng, rects)` in `BlobStore` keyed by `(target_id, entry, tree_sha256)` so fast scrubs emit cached frames + `sourceId` rects over the **same stream** in **< 1 ms** without triggering rebuild storms; on-demand live builds run only when requested or on uncached structural edits (latest-wins cancellation).

---

### Primitive 3 — Lineage-Aware Commit Projector, Element Time Machine & Native Stage Pins

**Where:** `libs/rust/dotwork-server/src/sessions/history_commit.rs`, `paperclip::mutate` (`DetachInstance`), `paperclip::graph_mutate` (`DetachAndInline`, `ImpactReport`), `room.rs`, `mcp.rs`, `libs/ui/src/views/stage/StageChrome.tsx`, `PinOverlayLayer.tsx`.

1. **Stage-Native Chrome Transition & Tap-to-Time-Machine Scoping:**
   - Top bar **History** button collapses normal editing bars and expands the bottom bar outward (`stage-bars.pc` / `StageChrome.tsx`) into the scrubber (`Play/Pause`, speed, scope, bookmarks, `Compare`, `Pin`, `Prepare Commit`), with a quiet `Live updated (+N) · Jump to Live` indicator if `Committed` advances in the background.
   - **Scoped Element Time Machine (`Scope = Canvas | Element(sourceId)`):** While in History Mode, tapping any UI element (e.g., a `<Button />` instance) narrows the scrubber to **only the beats where that element's transitive dependency cone changed** (the instance itself + its upstream component + referenced tokens/mixins).
     - Scrubbing in **Element Scope** splices that element's detached/resolved subtree from `Tree(T)` directly into `Tree(HEAD)` at `sourceId` and pipes the diff straight through the **exact same `Active Source Mux`** — so that one button time-travels live in place while the rest of the screen stays at `HEAD`! (On heavy native targets, fast scrubbing composites Beat `T`'s cached `LosslessPng` cropped to `rects[sourceId]` over `HEAD` at 120fps.)
2. **Two-Phase `Prepare Commit` Pipeline (`prepare_commit` → Visual Blast-Radius Preview → `apply_commit`):**
   - Clicking **Prepare Commit** never writes to disk yet. It evaluates the exact upstream delta between `Tree(T)` and `Committed` using Paperclip's `ImpactReport` + `doc_diff` and returns `{ candidate_tree_sha256, affected_views[], compatibility }` so Studio opens a **Visual Blast-Radius Preview** showing every spidering screen that would change (`Committed` vs. `CandidateTree`, rendered via the exact same mux!), paired with **3 deterministic, zero-AI mechanical strategies**:
     - **Strategy A — Update Upstream (`Component / Tokens / View`):** Applies the changes to the upstream component/token/file (with `HistoryOp::Move` rename lineage + optional dependency closure) — after visually verifying all spidering screens in the Prepare Preview.
     - **Strategy B — Detach This Instance (`Isolate to Just This Node`):** Reuses Paperclip's existing `DetachInstance` + `DetachAndInline` (`paperclip/src/mutate.rs`, `graph_mutate.rs`): expands `Tree(T)`'s component definition with `HEAD`'s current instance props/text preserved (toggleable to Beat `T`'s exact props), **selectively inlines only tokens/child components that diverged from `HEAD`** (keeping unchanged refs & rewriting import aliases cleanly), and grafts that single isolated subtree onto `Committed` at `sourceId` — **zero upstream spidering!**
     - **Strategy C — Fork Component / Variant (`Keep Reusable Without Spidering`):** Extracts the historical component from `Tree(T)` as a sibling component (or variant) and rebinds **only this instance** in `Committed` — preserving component-level props & programmatic variants without touching any other callers.
   - **Full-Graph Commit (`scope: "graph"`):** Diffs `Committed → Draft(T)` (every add, edit, move, delete + `ProjectMetaState`) and applies it as a single forward `WorkspaceTransaction` (`1× Cmd+Z` Undo; zero history erased).
3. **Beat-Anchored Native Stage Pins (`historyAnchor`):**
   - One optional field on existing `PinAnchor`: `historyAnchor?: { beatId, secondaryBeatIds?, path? }`.
   - Uses the exact same `PinOverlayLayer`, doodles, and element hit-testing (live DOM / engine on browser renderers; `sourceId` `rects` on streamed native/VM renderers).
   - **`Save Note`** anchors the pin to `beatId`; **`Bring This Back`** flips the mux back to `Committed` and dispatches `HistoryRemixPayload` (pinned `sourceId` + exact `Draft(T) ↔ Committed` diff + `Move`/`doc_diff` rename hints) to built-in Designer or external agents via read-only `dotwork_history_*` MCP tools.

---

## 3. Pressure-Test Audit Across All 7 Real Render Targets

Auditing every actual host/runner in the codebase confirms the **unified `Committed ↔ Draft` Stream Mux holds across all targets**, **but** exposes 7 concrete gaps in today's render hosts that must be fixed so History Mode has zero stale-state bleed, zero 404s, zero WebGL thrashing, and zero native compile storms:

| Render Target / Host | Actual Code Today | What Breaks Under Naive Scrubbing | Concrete Fix Required |
|---|---|---|---|
| **1. `HtmlStageHost`** (`libs/html-host`) | Supports `applyPayload`, `applyPatches`, and `updateMountedArtifacts`. | Rapid scrubbing across `<Mount>` add/remove beats can thrash WebGL contexts (`mountManager.ts`); `applyPatches` requires exact base parity. | Cache compiled mount artifacts by content hash, pool/grace-dispose `<Mount>` hosts during scrub, and keep `fallbackPayload` hydration on base mismatch. |
| **2. `SkinStageHost`** (`libs/render-host`, `dotwork/skin`) | `applyPayload` (lines 450–459) **only** applies `meta.initialParams`. | Does **not** switch `moduleId`, hot-swap WGSL shader changes, reset removed params (stale params from Beat #12 bleed into Beat #3!), or update role colors / media slots. | Make `applyPayload` idempotently reconcile full state (reset omitted params/roles to defaults, cache compiled shader pipelines by `shader_sha256`, load slots via `/api/blobs/<sha256>`). |
| **3. `ParticleHost`** (`libs/particle-host`, `dotwork/brushwork`) | `applyPayload` calls `setBook`; host keeps local `pendingParamOverrides` / `pendingRoleOverrides`. | Local overrides bleed across beats; `setBook` re-decodes unchanged backplate PNGs and resets `settleSteps: 24` simulation; live-path `imageUrl` 404s if an asset was deleted/replaced. | Clear/reconcile local overrides on `applyPayload`, cache decoded WebGL backplate textures by `blob_sha256`, serve media via `/api/blobs/<sha256>`, and step deterministically to settled frame when scrubbing. |
| **4. `defineWebEngine`** (`libs/code-runtime`, `custom/lottie`, 2D/3D JS) | `applyPayload` (line 1327) merges payload with persistent local `drivers` / `variants` / `params`. | Stale `drivers`/`variants`/`params` bleed across beats; if `engines/<name>/engine.ts` or `behavior.ts` changed between beats, old scene data runs against new JS code; live-path `.lottie`/`.json` URLs 404. | Reset beat-scoped overrides on `applyPayload`, address assets by `blob_sha256`, and detect engine-code hash changes (reloading bundle from `?tree=<tree_sha256>` or falling back to cached `SurfaceSnap`). |
| **5. `defineGpuEngine`** (`libs/code-runtime`, `portable-gpu`) | `applyPayload` updates `scene` fast (~1ms), but `resolvedPasses` (WGSL→GLSL) are bound only at `mountCanvas` (lines 610–623). | Scrubbing across beats that edited `.wgsl` shaders renders stale shader code. | Cache compiled WebGL2 programs inside `glRunner` keyed by `pass_shader_sha256` and hot-swap passes cleanly inside `applyPayload`. |
| **6. `WebSurfaceHost`** (`libs/code-runtime`, `Surface::Web` iframe Stories/Apps) | Iframe URL (`/sessions/:id/surface/:entry`) always reads Live `HEAD`; `applyPayload` posts over `CanvasBridge`. | Beats that changed Story/controller `.ts` files or static assets serve `HEAD` instead of Beat `T`; external Vite/Next dev servers read real disk (cannot project virtual `Draft(T)` without mutating disk). | Add `?tree=<tree_sha256>` on Dotwork-owned `/surface/*` (`oxc` bundles served from `TreeView(T)`); for host-owned external dev servers (Vite/Next), use cached settle PNG + `CanvasBridge` `rects` while scrubbing. |
| **7. `NativeSurfaceHost` + `surface_runner.rs`** (`swiftui`, `compose`, Flutter, Godot, remote VMs) | `applyPayload` (line 2211) calls `connectStream()`; `runners/swiftui.rs:135` reads sibling `.swift` files via `std::fs`; `MAX_ACTIVE_RUNNERS = 4`; shared `ControlBaton`. | Rapid scrubbing triggers 15 reconnects + `swiftc`/Gradle storms and evicts the runner pool; companion `.swift`/`.kt` files read `HEAD` from disk; viewport/colorScheme mismatch when Beat `T` was captured on iPhone Dark and scrubbed on iPad Light; global mux would hijack other viewers. | **(a)** Make `ActiveSource` mux **strictly per-viewer** inside `surface_runner.rs` WS proxy; **(b)** intercept & cache `0x02 LosslessPng` + `rects` keyed by `(tree_sha256, component, w, h, colorScheme)` in `BlobStore` and inject over the *same* WS during scrub (leaving live runner untouched!); **(c)** read companion `.swift`/`.kt` files from `TreeView(tree_sha256)` in `prepare`; **(d)** on preset/theme mismatch, display closest cached preset with label + on-demand `Render Live`. |

### The 5 Universal Contracts Every Render Target Must Satisfy
Any current or future Dotwork renderer automatically supports History Mode cleanly if it obeys these 5 rules:
1. **Idempotent Full-State Apply:** `applyPayload` / `applyPatches` leaves zero stale overrides from the previously displayed beat.
2. **Content-Addressed Media & Companion Reads:** Historical beats load assets and companion code via `TreeView(tree_sha256)` / `/api/blobs/<sha256>` — never `std::fs` or mutable live paths.
3. **Content-Hash Resource Caching:** GPU shaders, decoded textures, and `<Mount>` child artifacts cache by `sha256` (zero context thrashing on scrub).
4. **Per-Viewer Stream Mux + Transparent Proxy Frame Injection:** Never mutate shared session state or steal `ControlBaton` from other viewers; heavy/external runtimes inject cached `(LosslessPng, rects)` down the viewer's existing stream while keeping live runners warm.
5. **Honest Fallback on Engine/Preset Drift:** When a beat's external toolchain code or device preset/theme differs from the current session, display the best cached frame honestly labeled with an opt-in **Render Live** escalation — never distort pixels or stall scrubbing with surprise 3-second compiles.

### 3.5 Kitchen-Sink Safeguards & Bounded Compiler-Driven AI Auto-Repair

To handle every real-world wrinkle cleanly without surprising the user or breaking mechanical determinism, **Prepare Commit** runs a 4-stage pipeline strictly **in memory on `CandidateTree`** (never on live disk, and **never during scrubbing**):

1. **Mechanical Graft First (0 AI, ~1–5 ms):** Apply `Upstream`, `Detach`, or `Fork` using `paperclip::mutate` / `graph_mutate` (preserving `HEAD`'s current text/props by default on Detach, selectively inlining *only* diverged/deleted tokens & children, and pulling referenced non-`.pc` assets/shaders/Lottie blobs from `Tree(T)`).
2. **Full Verification Gate:** Validate `CandidateTree` against:
   - `paperclip` resolver, typechecker, schema validator, and `ImpactReport`;
   - Target interface check (ensuring generated props/events still satisfy companion `.ts` / `.swift` / `.kt` Stories when present);
   - `reconciler.rs` `FieldLock` checks (never silently overwriting locked layers/tokens).
   - **Fast path:** If 0 errors and 0 lock conflicts → ready immediately with **zero AI latency and zero AI cost**.
3. **Bounded Automatic AI Post-Cleanup (Only When Diagnostics Remain):**
   - Runs **in memory on `CandidateTree` only** (never touches live files), scoped strictly to files named in diagnostics + the target cone, mechanically rejecting any AI patch that violates `FieldLock`s.
   - **Visual fidelity invariant:** Mechanical value preservation (exact colors/spacing/assets from `Tree(T)`) always runs *before* AI so AI fixes structural/interface mismatches (missing props, renamed slots, variant wiring) rather than silently re-styling away what the user loved.
   - Capped at **max 2 repair passes** (cancellable, offline-safe fallback to showing diagnostics + `"Commit with warnings"`).
4. **Visual Verify + Single Atomic Forward Commit:**
   - Prepare Commit renders the final cleaned `CandidateTree` via the `Active Source Mux` with an honest 1-line badge whenever AI smoothed wrinkles (e.g., `"Auto-adapted 2 props · Inspect diff"`).
   - Clicking **Commit** merges through `reconciler.rs` (`base_rev < current_rev` commutative path merge so disjoint background peer/agent edits never collide, while overlapping changes prompt cleanly) and lands mechanical graft + AI cleanup together as **ONE atomic forward beat (`1× Cmd+Z` Undo)**.
   - **Element lineage resilience:** Element-scoped Time Machine matches targets across beats via (1) exact `sourceId`, (2) component + named-element semantic path (`paperclip::doc_diff`), and (3) clean `"Lineage starts at Beat #N · Switch to Canvas"` fallback if raw text rewrites replaced the tree.

---

## 4. Decoupled Playground, Engine Inversion of Control & Cross-Engine Pressure-Test Matrix

### 4.1 The 3-Pillar Boundary (Zero AI Inside Studio Core or Engines)

```mermaid
flowchart LR
    subgraph Engines["1. Pure Isolated Engines (Zero AI Keys · Zero Chat UI)"]
        E["engines/<name>/schema.json + engine.ts<br/>declares: elements · args/knobs · needs ·<br/>stages · playbook · deterministic actions"]
    end

    subgraph Core["2. Dotwork Studio Core (100% AI-Free Kernel)"]
        DAG["GraphHistoryStore DAG<br/>(main + zero-copy Takes · LCA · merge_parents)"]
        COMP["prepare_composition +<br/>$0 check_take_overlap + ImpactGallery"]
        MUX["UniversalMux + Manifest Registry +<br/>Room Channels (collab-guard · live-view)"]
    end

    subgraph Playground["3. Decoupled AI Playground (Model Pool & Harnesses)"]
        PG["Humans · Codex · Claude · Mothership · Image/Seg Tools<br/>(reads manifests · asks user in Room · fulfills needs ·<br/>works on isolated Takes · verifies via UniversalMux)"]
    end

    E -- "declares schema, needs, stages & actions" --> MUX
    MUX <--> PG
    PG -- "commits stage outputs & edits into Takes" --> DAG
    DAG --> COMP
    DAG --> MUX
    COMP --> MUX
```

**Core invariants:**
1. **Studio Core stays 100% AI-free & participant-neutral:** Humans, Codex, Claude, and Mothership agents are identical `Principal`s (`channel.rs` + `collab-guard` cascade revocation). Studio never holds API keys, LLM SDKs, or CLI process spawners.
2. **Reverse-Spawn for Harness Pools:** A connected harness (Codex, Claude, Mothership) can optionally advertise a `HarnessProvider` capability. To spawn a parallel worker, Studio mints an isolated zero-copy Take (`take/<id>`) + scoped `ChannelGrant` and sends `spawn_request(take, grant, brief)` — the harness spawns inside the user's real setup and connects back as a normal `Principal`.
3. **Engine Capability Inversion (`schema.json` + Manifest):** Engines stay pure, sandboxed, and portable across Web/Metal/Swift. An engine declares **4 things** — (a) `elements` + `args` (knobs), (b) `needs` (required asset slots/inputs), (c) declarative `stages` + `playbook` (*"how to get the best output, and what choices like `style` to ask the user"*), and (d) deterministic local `actions` (`validate`, `sample_palette`, `pack`). The **Playground** fulfills generative needs using whatever models/tools are in its pool, asks the user consistently through the Room/Stage, and commits every stage as an immutable beat in `GraphHistoryStore`.
4. **Zero-Duplicate Communication & `$0` Brakes:** Parallel agents coordinate through Dotwork's existing `room.rs` + `channel.rs` + `live-view` (aligned with Mothership's `living-room-harmony-architecture.md`: explicit `to` targeting, `blind_wave` for independent explorations, 1-hop `WakeIntent` cap, and `$0` `check_take_overlap` so agents only tap each other when their visual blast radii actually intersect).

### 4.2 Universal Cross-Engine Pressure-Test Matrix

Every current and user-defined engine plugs into the exact same **4 primitives** (`DAG Takes`, `UniversalMux`, `ImpactGallery`, `Manifest -> Playground`):

| Engine Family | Declarative Knobs & Needs (`schema.json` / Manifest) | Multi-Stage / AI Fulfillment (Owned by Playground) | Isolated Preview & Time Machine | Multi-Agent Parallel Takes & Overlap Check |
|---|---|---|---|---|
| **`target html` (+ `<Mount>`)** | Components, props, variants, `--dw-*` tokens, slots, responsive triggers | Coding agent (Codex/Claude) edits `.pc`, tokens, or mounted child scenes | `<0.3ms` bidirectional `HtmlPatch` tape + single-component CSS-preserving frame | Exact N-hop AST + token `check_take_overlap` & 3-hop `ImpactGallery` |
| **`target swiftui` / `target compose`** | Native view props, states, companion `.swift`/`.kt` controllers, device presets (`width`, `height`, `colorScheme`) | Coding agent updates `.pc` + companion Swift/Kotlin controllers in Take | `compile_swiftui`/`compile_compose` from `TreeView` (zero `std::fs`), cached `(LosslessPng, rects)` proxy injection, honest `OnDemandBuildRequired` on candidate merges | Cross-file multi-hop `ImpactGallery` + zero `swiftc`/Gradle storms on scrub |
| **`target dotwork/skin` (WGSL / Metal / WebGL2)** | Uniform params (`turbulence`, `bloom`), color roles, media slots, `.wgsl` shader passes | Shader agent writes `.wgsl` + tunes params; image tool fills texture slots | `lower_skin(&graph, Some(comp))` + `shader_sha256` pipeline cache + `/api/blobs/<sha>` | Shared `.wgsl` / role token overlap caught at `$0`; idempotent param reset |
| **`target dotwork/brushwork`** | `Book / Scene / Entity / Flow` knobs + declarative stage needs (`doodle → sketch → illustration → layers → brushwork`) | Playground asks user `style`/`mood`, dispatches image-gen + layer segmentation, commits each stage as an immutable beat | Scrub `Doodle ↔ Sketch ↔ Illustration ↔ Layers ↔ Brushwork` at 60fps with **zero re-inference** (all PNGs in `BlobStore`); fork 3 styles off the same `Sketch` beat | `lower_book(&graph, Some(comp))` + `/api/blobs/<sha>` backplate caching + override reset |
| **`target custom/*` (Lottie, Rive, 2D/3D Web/GPU)** | Custom `engines/<name>/schema.json` (`elements`, `args`, `needs`, `actions`, `playbook`) | Playground reads `aiManifest` automatically — zero Studio changes needed to drive brand-new custom engines | `HotSceneSwap` when only scene/assets change; `ReloadEngineBundle` when `engine.ts`/`shaders/*` change | Isolated component projection + `$0` engine-code/scene overlap detection |
| **User-Defined Custom Engine (Author Creates New Engine in Chat)** | User + AI scaffold `engines/<custom>/schema.json` + `engine.ts` inside a Take, declaring custom knobs, stage needs, and controls | Studio hot-registers `engines/*/schema.json` via `build_schema_registry_for_view(view)` — immediately exposing all knobs to Inspector, MCP, and Playground | Same `CustomEngineTargetAdapter` + `UniversalMux` + `ImpactGallery` work on beat #1 without touching Rust or Studio core | Multiple agents can evolve the engine code (`Take A`) and sample scenes (`Take B`) simultaneously and compose cleanly via `prepare_composition` |

---

## 5. Phased Implementation Plan

1. **Slice 1 — `GraphHistoryStore` (`dotwork-server`):** Append-only `journal.jsonl` (`Add`/`Edit`/`Move`/`Delete`) + O(1) `tree_sha256` Merkle keyframes + zero-copy `FileLoader for TreeView<'_>` + git-clean local persistence & compaction tests.
2. **Slice 2 — `ActiveSource` Stream Mux & Patch Adapters (`dotwork-server` + `@dotwork/studio`):** Read-only `ReactorContext`, stateless content-addressed compile cache + bidirectional HTML `PatchTape`, and `tree_sha256`-keyed settle frame/rects caching inside native `surface_runner.rs` / `native_preview.rs`.
3. **Slice 3 — Stage-Native History Mode Chrome (`libs/ui` + `Stage.tsx`):** Top bar **History** toggle, expanding bottom Scrubber Bar (`stage-bars.pc` / `StageChrome.tsx`), Play/Pause/Speed, Bookmarks, Blink/Split Compare, and `Live updated (+N)` badge.
4. **Slice 4 — Lineage & Compatibility Commit (`plan_draft_commit` / `commit_draft`):** `HistoryOp::Move` lineage walk + tentative merged tree + `paperclip::doc_diff` + `ImpactReport` + dependency closure for View-Scoped and Full-Graph forward commits.
5. **Slice 5 — Beat-Anchored Native Pins, Selective AI Bring-Back & MCP Parity:** Extend `PinOverlayLayer` with `historyAnchor`, dispatch `HistoryRemixPayload`, and add `dotwork_history_*` MCP tools.
