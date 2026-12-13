# Architecture — Universal Creative Engine Exploration & Synthesis Seam

The [Brushwork architecture and consolidation plan](brushwork-architecture.md) follows a selected candidate through editing, playback and export.

> **Homework Doc:** [creative-engine-pipeline-homework.md](./creative-engine-pipeline-homework.md)
> **Independent Audit:** Incorporates GPT Astra 6.3's repo seam audit (5 P0 findings + 2-verb reduction + 3-axis capability separation + native iOS Metal bundle unification).
> **Architectural Walls Preserved:** Zero `.pc` grammar changes (Wall 1); `dotwork-runtime` stays pure zero-I/O/GPU (Wall 2); `paperclip` / `paperclip-html` / `paperclip-lsp` stay 100% `dotwork-*`-free (Wall 3); zero cross-designer imports (Wall 4); zero `src/` deep imports (Wall 5); `DotworkPlayer` stays zero-WebKit (Wall 15b); target-agnostic Studio & UI shell extended to exploration orchestration (Wall 20).

---

## 1. Core Thesis: Three Separate Contracts, Two Engine Verbs, Zero Leakage

The product experience has five familiar user moments (*Seed → Explore N → Roll / Drill / Tune → Polish → Promote*), and Chat acts as an ongoing multi-turn creative dialogue with engine-raised knobs. **Do not turn those five product moments into five leaky engine RPCs.**

Instead, split authority across **three independently evolvable contracts**:

| Contract | Owner | Responsibility | Knows NOTHING About |
|---|---|---|---|
| **1. Exploration (`CreativeEngine`)** | Each Engine (built-in Rust, schema-driven agent executor, or remote worker) | Turns immutable seeds + steering + branch turn history + opaque checkpoints into streamed `N` candidates, raised chat knobs, reflections, and verifiable stage locks. | Studio UI chrome (`quick_replies`, drawers, reducers), live workspace commits, Undo stacks, local disk paths, provider API keys, or where the client renders. |
| **2. Rendering (`RenderEnginePlugin` / `DotworkPlayer`)** | Platform Renderer (Web WebGL2/WebGPU/DOM, Apple Metal/SwiftUI, Android GLES) | Plays, scrubs, orbits, hit-tests, and applies `live` knob tweaks to a single candidate artifact at 60fps. | How the candidate was generated, exploration trees, AI prompts, or server job queues. |
| **3. Exploration & Workspace Host (`ExplorationService`)** | `dotwork-server` (in-process on Desktop or remote cloud server) | Owns the durable Exploration Tree, immutable candidate revisions, `BlobStore` / artifact storage, bounded concurrent job scheduling, cancellation & generation fencing, Taste Memory storage, auth/budgets, and atomic **Promotion + 1-click Undo**. | Brushwork masks/slices, HTML ASTs, Lottie keyframes, 3D meshes, or what any opaque engine checkpoint contains. |

```mermaid
flowchart TB
    subgraph Clients["Clients (Zero Engine Internals · Wall 20)"]
        DESK["Desktop Studio\n(Stage Split + Chat Knobs + Taste Memory)"]
        IOS["iOS / Mobile App\n(Doodle Pad + Swipe Gallery + Tap & Speak)"]
        EXT["CLI / MCP / External Agents"]
    end

    DESK & IOS & EXT --> PROTO["Non-Blocking Exploration Protocol\n(exploration.describe | start | cancel | retry | get | promote)\n+ Fenced Event Stream + Content-Addressed ArtifactRef"]

    subgraph Host["Exploration & Workspace Host (Local or Remote Cloud)"]
        PROTO --> SVC["ExplorationService\n(Lineage Tree · Revisions · Job Queue · Fencing · Auth)"]
        SVC --> STORE["Isolated Variant Store\n(GraphHistoryStore Takes + Scoped Artifacts)"]
        SVC --> TASTE["Project Taste Memory\n(Immutable Snapshots + Approval-Gated Writes)"]
        SVC --> PROMO["Workspace Promotion Tx\n(Reconciler + Single Atomic Undo)"]
        SVC --> CAPS["HostCapabilities Bridge\n(artifacts · inference · images · vision · validation · capture · cancel · budget)"]
    end

    SVC -->|"2 Verbs: describe() & explore()"| REG["CreativeEngine Registry\n(Keyed by canonical targetId + executor version)"]

    subgraph Engines["Encapsulated Engines (Own Their Entire Internal Pipeline)"]
        BW["Brushwork\n(doodle → N studies → quick GPU → lazy slice/rig → craft)"]
        HTML["HTML / CSS\n(Shotgun agent + Taste → N live .pc UIs → structural lock)"]
        LOTTIE["Lottie\n(doodle + arrows → N Bodymovin takes → artwork/motion lock)"]
        CUSTOM["Any Future / Custom Engine\n(Doodle-to-3D · Shaders · engines/<name> · Remote Workers)"]
    end

    REG --> BW & HTML & LOTTIE & CUSTOM
    BW & HTML & LOTTIE & CUSTOM -.->|"Opt-in only"| CAPS
    STORE -->|"Negotiated OutputProfile\n(e.g. brushwork-gpu Metal, HTML/CSS, Lottie)"| Clients
```

---

## 2. The 2-Verb Universal Engine Contract (`CreativeEngine`)

Every engine — built-in (`dotwork/brushwork`, `html`, `dotwork/skin`), first-party custom (`custom/lottie`), or any future third-party engine (`custom/doodle-3d`, `engines/<name>/`, external agent worker) — implements **two verbs** over one versioned protocol (canonical Rust structs + generated TypeScript & Swift types):

```ts
export interface CreativeEngine {
  /** Declarative negotiation: inputs, output profiles, N bounds, default chat knobs, availability. */
  describe(ctx: DescribeContext): EngineOffer;

  /** Stream N isolated candidates (or continue/upgrade 1 candidate to a higher immutable revision). */
  explore(
    req: ExploreRequest,
    host: HostCapabilities,
  ): AsyncIterable<EngineEvent>;
}
```

### 2.1 Why 2 Verbs Beat 5 (Clean Product-to-Engine Mapping)

| User Action (Desktop or Mobile) | Exact Call Through the Seam |
|---|---|
| **Create / Fan Out (`N` options)** | `explore({ intent: "generate", count: N, inputs, fidelity: "preview" })` |
| **Roll (`Subtle / Balanced / Wild`)** | `explore({ intent: "generate", count: N, inputs, steering: { drift, referencePull, selection }, nonce: newNonce })` |
| **More like this (Drill in)** | `explore({ intent: "generate", count: N, base: pickedCandidateRef, steering: { drift }, ... })` |
| **Lock Stage ("Keep illustration" / "Keep layout")** | `explore({ intent: "generate", count: N, base: pickedCandidateRef, steering: { lockCheckpoint: offer.ref }, ... })` |
| **Combine siblings ("#2's trees + #3's sky")** | `explore({ intent: "generate", count: N, inputs: [..., ref(cand2), ref(cand3)], instruction })` |
| **Enhance (Lazy deep slicing / 3D rig / polish)** | `explore({ intent: "continue", count: 1, base: pickedCandidateRef, fidelity: "full" })` → emits new immutable `candidateRevision` |
| **Tap & Speak / Chat refinement** | `explore({ intent: "generate", count: 1, base: activeCandidateRef, steering: { selection }, instruction, turnHistory })` |
| **Live knob drag in Chat (e.g. Wind / Grain / Tempo)** | Direct client renderer param update (`effect: "live"`) — zero server round-trip! |
| **Compare / Favorite / Backtrack Lineage** | Pure Host/Client operation over immutable revisions — zero engine call |
| **Use this / Apply to Live Stage** | `exploration.promote(explorationId, candidateId, candidateRevision)` — Host-only atomic Workspace commit + 1-click Undo |
| **Save to Taste** | Separate Host approval-gated Taste Memory transaction — never silently mutated by an engine |

> **Why `intent: "generate" | "continue"` is non-negotiable:** `continue` preserves `candidateId` and produces a newer immutable `candidateRevision` (`r1` study → `r2` quick live → `r3` deep sliced). The client holds `displayedRevision` separately from `latestRevision`, making **zero progressive rug-pulls** automatic by construction.

---

### 2.2 Core Data Contracts (Chat Dialogue, Raised Knobs & Opaque Checkpoints)

#### Engine Offer (Pre-Run Negotiation & Global Chat Knobs)
```ts
export interface EngineOffer {
  targetId: string;                 // e.g. "dotwork/brushwork", "html", "custom/lottie", "custom/3d"
  executorVersion: string;          // e.g. "brushwork-v2"
  label: string;                    // Plain-English name for UI
  acceptedInputs: InputKind[];      // "doodle" | "motion_arrows" | "image" | "text" | "selection" | "taste" | "candidate"
  outputProfiles: OutputProfile[];  // e.g. "dotwork.brushwork.gpu.v1", "dotwork.html.pc.v1", "dotwork.lottie.v1"
  count: { default: number; min: number; max: number };
  steering: {
    supportsDrift: boolean;
    supportsReferencePull: boolean;
    supportsSelectionScope: boolean;
    supportsMultiParentBlend: boolean;
  };
  /** Engine-owned knobs raised into Chat / Explore bar before or during rolling. */
  controls: EngineControlSpec[];
  availability: 'available' | 'degraded' | 'unavailable';
  limitations?: string[];           // Plain-English notes when degraded (e.g. "Running local ink wash — image model offline")
}
```

#### Declarative Chat Knobs (`EngineControlSpec` — Reuses Dotwork's Lego Control System)
```ts
export interface EngineControlSpec {
  id: string;                       // Engine-scoped key (e.g. "windSpeed", "paperGrain", "easingFeel")
  label: string;                    // Human label shown in Chat ("Wind", "Paper grain", "Easing")
  kind: 'slider' | 'pills' | 'toggle' | 'color' | 'select';
  /**
   * "live"   -> scrubs the currently displayed candidate at 60fps via the platform renderer (no reroll).
   * "reroll" -> feeds into ExploreRequest.controls on the next Roll / Chat turn.
   */
  effect: 'live' | 'reroll';
  /** Optional renderer binding path for "live" controls (e.g. token or engine param name). */
  liveBinding?: string;
  defaultValue: JsonValue;
  min?: number;
  max?: number;
  step?: number;
  options?: Array<{ value: string; label: string }>;
  group?: string;
}
```
Notice how this gives **every engine** — HTML, Brushwork, Lottie, 3D, or any future community engine — first-class tactile knobs right inside the Chat window (just like `W10_07` in `DW Scrapbook`!), while Studio's Chat component remains **100% target-agnostic (Wall 20)**.

#### Explore Request (Multi-Turn Chat Context + Steering + Opaque Locks)
```ts
export interface ExploreRequest {
  /** Immutable, content-addressed inputs (doodle snapshot, motion strokes, dropped images, sibling candidates). */
  inputs: InputRef[];
  /** Optional parent candidate when drilling in ("More like this"), continuing, or refining. */
  base?: CandidateRef;
  /** User's natural language or transcribed voice direction for this turn. */
  instruction?: string;
  /** Bounded branch-scoped conversational memory (prior user notes + engine reflections on this branch). */
  turnHistory: BranchTurn[];
  /** Immutable snapshot of Project Taste Memory (if active and not muted for this turn). */
  taste?: TasteSnapshotRef;

  /** Configurable option count N (validated against EngineOffer.count). */
  count: number;
  /** Fresh caller/host nonce so Roll always explores distinct variance. */
  nonce: string;
  intent: 'generate' | 'continue';
  fidelity: 'preview' | 'full';

  steering?: {
    drift?: number;                 // 0.0 (Subtle) .. 0.5 (Balanced) .. 1.0 (Wild)
    referencePull?: number;         // 0.0 (Hint) .. 1.0 (Literal)
    selection?: SelectionRef;       // Spatial point/region, lifted layer ID, or .pc node/component selection
    lockCheckpoint?: CheckpointRef; // Opaque engine-issued preservation boundary
  };

  /** Current values of engine-declared "reroll" controls raised in Chat. */
  controls?: Record<string, JsonValue>;
  /** Ordered playback formats the requesting client can actually render natively. */
  outputProfiles: OutputProfile[];
}
```

#### Candidate, Opaque Checkpoints & Streamed Dialogue Events
```ts
export interface CheckpointOffer {
  ref: CheckpointRef;               // Opaque content-addressed handle owned by the engine
  label: string;                    // e.g. "Keep illustration", "Keep layout", "Keep visual style", "Keep artwork"
  description?: string;
}

export interface Candidate {
  id: string;
  revision: number;                 // Strictly monotonic immutable revision (1, 2, 3...)
  targetId: string;
  label: string;                    // Crisp human label ("2 · Warm Storybook Gouache", "2 · Warm Cedar")
  readiness: 'study' | 'preview' | 'ready';

  /** Negotiated, content-addressed output artifacts (poster, study, playable GPU/HTML/Lottie bundle). */
  artifacts: ArtifactRef[];
  /** Selectable preservation boundaries available FROM THIS CANDIDATE (works for non-linear graphs!). */
  checkpoints: CheckpointOffer[];
  /** Candidate-specific knobs raised into Chat when this candidate is focused/opened. */
  controls?: EngineControlSpec[];
  /** Opaque engine state needed to `continue` (enhance) or branch from this candidate. */
  continuation: CheckpointRef;
  /** Isolated document take reference (e.g. GraphHistoryStore Take) when backed by `.pc` files. */
  draftTakeRef?: string;
}

export type EngineEvent =
  | { type: 'progress'; slot?: number; label: string; detail?: string; fraction?: number }
  /** Conversational back-and-forth returned to Chat (interpretation whisper, Taste Diff, motion read). */
  | { type: 'reflection'; summary: string; interpretation?: string; diff?: { cut?: string[]; keep?: string[]; shift?: string[] }; editableInterpretation?: boolean }
  /** Optional 1-tap creative clarifier shown in Chat only when genuinely ambiguous. */
  | { type: 'clarifier'; id: string; question: string; options: string[] }
  /** One ready/upgraded candidate in slot `slot` — streams independently of slower/failed siblings. */
  | { type: 'candidate'; slot: number; candidate: Candidate }
  /** Optional approval-gated Taste Memory delta proposed by the engine (applied ONLY if user approves). */
  | { type: 'tasteProposal'; summary: string; delta: TasteDelta }
  /** Isolated per-slot error — never fails healthy siblings. */
  | { type: 'failed'; slot: number; code: string; message: string; retryable: boolean }
  | { type: 'complete' };
```

---

## 3. Three Independent Capability Axes (The Clean Bridge)

To eliminate the bidirectional leaks found in the repo audit, **Capabilities** are split cleanly into three separate axes:

### Axis 1 — Engine Creative Affordances (`EngineOffer`)
- What the engine accepts (`doodle`, `motion_arrows`, `selection`, `taste`), what knobs it raises, and what preservation boundaries (`CheckpointOffer`) each candidate offers.
- **Zero engine-specific booleans on the universal contract:** Remove `supportsLayerSlicing` from universal routing logic. Brushwork simply emits *"Slicing depth layers…"* as human progress and offers *"Keep illustration & depth"* as a `CheckpointOffer`.

### Axis 2 — Injected Host Execution Services (`HostCapabilities`)
Every engine opts into *only* the host services it needs — zero provider names (`coreml_available`, `has_gemini`), zero local paths, zero `SessionStore`:

```ts
export interface HostCapabilities {
  /** Scoped content-addressed read/write for this run's inputs, intermediate checkpoints, and outputs. */
  artifacts: ScopedArtifactStore;
  /** Optional structured LLM / vision-JSON inference (used by Brushwork planning, HTML agent, Lottie). */
  inference?: StructuredInferenceService;
  /** Optional sketch/reference-conditioned raster image generation (used by Brushwork, 3D concept studies). */
  images?: ImageGenerationService;
  /**
   * Optional semantic vision operations negotiated by OUTPUT GUARANTEES (not vendor names):
   * - `subjectCutout`: foreground alpha cutout + mask
   * - `layerDecomposition`: `{ maxLayers, supportsIndependentLayers, supportsDepthOrder }`
   */
  vision?: VisionService;
  /** Optional Paperclip/engine off-screen compile, lint, and structural lock validation. */
  validation?: DraftValidationService;
  /** Optional headless render capture for self-critique or poster generation. */
  capture?: RenderCaptureService;
  /** Cooperative cancellation propagated through HTTP/model calls and worker tasks. */
  cancellation: CancellationSignal;
  /** Per-run concurrency, wall-clock deadline, and spend guardrails. */
  budget: ExecutionBudget;
}
```
- **Why this cleanly handles Desktop offline vs. macOS local vs. Linux cloud:**
  - On macOS Desktop, `vision.layerDecomposition` may back onto local CoreML/Qwen.
  - On a Linux cloud server powering the online iOS app, `vision.layerDecomposition` backs onto an approved cloud decomposition provider (or honestly reports `supportsIndependentLayers: false` so Brushwork degrades cleanly without Studio branching on OS/provider names).
  - Offline Desktop with no keys reports `images: None`, `inference: None`, and Brushwork falls back to deterministic calligraphic ink-and-wash while advertising `availability: "degraded"` with a plain-English note.

### Axis 3 — Client Playback Capabilities (`OutputProfile`)
Every client declares what it can genuinely render natively:

| Client Surface | Advertised `outputProfiles` |
|---|---|
| **Desktop / Web Studio** | `dotwork.brushwork.gpu.v1`, `dotwork.skin.wgsl.v1`, `dotwork.html.pc.v1`, `dotwork.lottie.v1`, `dotwork.custom-web.v1`, `image.poster.v1` |
| **Native iOS App (`DotworkPlayer` — zero WebKit)** | `dotwork.brushwork.gpu.v1` (Metal passes + book!), `dotwork.skin.metal.v1`, `dotwork.lottie.native.v1`, `image.poster.v1` |
| **Native iOS App + Optional Isolated Web Preview** | Adds `dotwork.html.web.v1` explicitly as a separate web surface — **never** pretending raw HTML is native SwiftUI |

> **Critical P0 Fix Included Here:** Brushwork candidates targeting `dotwork.brushwork.gpu.v1` **must** compile through `dotwork-compiler::bundle_for_book` (which emits `portableGpu` Metal passes + embedded book + `brushwork-gpu`), NOT `sessions/export.rs::pack_brushwork_dotwork`'s legacy `brushwork-js` format that causes `DotworkView.swift:253` to silently fall back to a static poster. Candidate preview, promotion, and production export all share that single canonical bundle builder.

---

## 4. Encapsulation, Isolation & Remote / Online iOS Readiness

### 4.1 Zero-Mutation Exploration & Atomic Promotion
- **Isolated Variant Store (Host-owned):**
  - Exploration runs **never** call `promote_blob_to_source`, `apply_synthesized_output_with_label`, `upsert_ui_slices`, or live `workspace.commit()`.
  - Document-backed candidates (HTML `.pc`, Brushwork `.pc`, Lottie `.pc`) are written strictly to isolated `GraphHistoryStore` Takes (`create_take` + `commit_tx_on`), keeping live revision, Undo history, and production exports **100% untouched** across 10+ consecutive rolls.
  - Exploration Takes and private checkpoint blobs are explicitly excluded from normal `history_beats` enumeration and production exports.
- **Single Promotion Boundary (`exploration.promote`):**
  - Validates idempotency key, authorization grant, and workspace base epoch (rejecting or prompting reconcile on concurrent live edits).
  - Applies the immutable `candidateId@candidateRevision` through the existing draft verification & `SessionReconciler` path as **one atomic Undoable workspace transaction**.

### 4.2 Non-Blocking Remote Protocol (Fixes `channel_routes.rs` WS Starvation)
All clients (Desktop Studio, online iOS app, CLI, MCP, external agents) call the exact same Host service (`ExplorationService`):

| Command | Behavior |
|---|---|
| `exploration.describe` | Returns registered `EngineOffer`s negotiated against live `HostCapabilities` and client `outputProfiles`. |
| `exploration.start` | Validates auth/budget/idempotency key, allocates all `N` slots immediately, spawns background worker tasks (never awaiting inline inside `drive_workspace_channel`!), and returns `{ explorationId, runId, generation, slots }` in `< 20ms`. |
| `exploration.cancel` | Signals `CancellationSignal` for a run or specific slot; retains already-completed immutable revisions. |
| `exploration.retry` | Re-runs only a single failed `slot` (incrementing `attempt`) without touching healthy siblings. |
| `exploration.get` | Returns durable exploration snapshot (lineage tree, revisions, favorites, cursor) for seamless iPhone lock/reconnect recovery. |
| `exploration.promote` | Atomically commits one immutable `candidateId@revision` to the live workspace with 1-click Undo. |

Every streamed event travels in a **host-stamped fenced envelope**:
```json
{
  "protocolVersion": 1,
  "explorationId": "exp-42",
  "runId": "run-9",
  "generation": 4,
  "sequence": 27,
  "slot": 2,
  "attempt": 1,
  "candidateId": "cand-b",
  "candidateRevision": 3,
  "event": { "type": "candidate", "...": "..." }
}
```
- **Generation fencing:** If Roll #4 starts while Roll #3 is still in flight, late events with `generation < 4` never hijack the active view.
- **Content-addressed binary transport:** Streamed events carry compact `ArtifactRef` digests (`{ digest, mediaType, byteLength, role, format, formatVersion }`) — never giant inline base64 PNGs. Clients fetch & cache binaries over authenticated, digest-verified HTTP endpoints.
- **Cloud auth & isolation:** Remote deployments disable the anonymous local-owner fallback (`channel_routes.rs:187`), scope exploration ownership & artifact reads to authenticated `(tenant, principal, workspace)`, and bind worker event emission (`pipeline.progress` / `EngineEvent`) strictly to the worker's assigned `(runId, attempt)` grant.

### 4.3 Unifying Built-In, Schema-Driven & Future Custom Engines
How **any** new engine plugs into the exact same seam with zero Studio or Host changes:

| Engine Type | How It Plugs Into `CreativeEngine` Registry |
|---|---|
| **Built-in Native Rust Engines** (`dotwork/brushwork`, `html`, `dotwork/skin`) | Directly implement `CreativeEngine` in `dotwork-server/src/engines/<name>/` (cleanly separated from `sessions/`, `ingest.rs`, and Studio types). |
| **Schema-Driven Agent Custom Engines** (e.g. `custom/lottie`, `engines/<name>/schema.json`) | Declare `schema.json` (controls, accepted inputs, output profiles, prompt guide, structural validator rules, optional lockable checkpoint kinds). A single reusable **`SchemaAgentCreativeEngine`** executor binds automatically — running parallel isolated `N`-slot generation, compiler/schema validation, and repair through the exact same `CreativeEngine` trait! |
| **Trusted Remote / External Worker Engines** (e.g. future `custom/doodle-3d` GPU service or external MCP agent) | Register an out-of-process `RemoteCreativeEngine` adapter speaking the exact same 2-verb streaming protocol (`describe` + `explore`) with run-scoped `HostCapabilities` tokens. |
| **Render-Only Custom Engines** (e.g. `engines/marker/` shader) | Remain honestly render-only (`availability: "unavailable"` for exploration, or opt into `SchemaAgentCreativeEngine` when a `creative` block is declared in `schema.json`) — never inventing fake capabilities from a render schema. |

> **Schema Sync Fix:** Unify `libs/code-runtime/src/schemaKit.ts` with Rust's `EnginePipelineSpec` / `EngineOffer` schema (and deprecate the unused `RenderEnginePlugin.synthesis` hook in `libs/stage-protocol/src/engine.ts` in favor of the canonical exploration protocol).

---

## 5. Homework & Audit Traceability Matrix

| Requirement / Edge Case / P0 Finding | Exact Mechanism |
|---|---|
| **Configurable `N` (`1, 2, 3, 4, 6+`)** | `ExploreRequest.count` validated against `EngineOffer.count`; Host allocates `N` slots with bounded concurrency (`Semaphore`). |
| **P0 · Zero live mutation during exploration (Inv #1, #10)** | Isolated `GraphHistoryStore` Takes + scoped `ArtifactStore`; live workspace mutated **only** by `exploration.promote`. |
| **P0 · Brushwork `N` independent illustrations + lazy slicing** | Brushwork internal pipeline: `interpret → N × (illustrate + quickGpuPreview) → [on pick/continue] decompose(multi-layer) + rig + fullGpuBundle → [on lockCheckpoint] N × varyCraft`. |
| **P0 · HTML/CSS agentic UI + Taste Memory** | Reusable Shotgun parallel worker/repair core extracted behind `HtmlCreativeEngine` writing to isolated Takes; immutable `TasteSnapshot` input + approval-gated `tasteProposal`. |
| **Chat ↔ Engine dialogue & engine-raised knobs** | `EngineOffer.controls` + `Candidate.controls` (`effect: "live" | "reroll"`) + `EngineEvent::reflection` / `clarifier` + `ExploreRequest.turnHistory`. |
| **Stage-aware non-linear locking (E7, Inv #9)** | Engine-issued opaque `CheckpointOffer`s enforced verifiably (Brushwork exact illustration digest; HTML structural lock validation; Lottie artwork preservation). |
| **No progressive rug-pulls (E4, Inv #6)** | Stable `candidateId` + monotonic immutable `candidateRevision` (`r1` study → `r2` quick → `r3` enhanced); client tracks `displayedRevision` vs. `latestRevision`. |
| **Per-slot fault isolation & single-slot retry (E6, Inv #8)** | Independent slot futures emit per-slot `candidate` or `failed`; `exploration.retry(slot)` regenerates only that slot. |
| **Rapid rolling & reconnect recovery (E5, Flow 5)** | Non-blocking `exploration.start` + `generation` fencing + cooperative `CancellationSignal` + durable `exploration.get` snapshot. |
| **Selection-only HTML guardrail (E8)** | `SelectionRef` constrains HTML engine's edit operations + structural verifier rejects unauthorized edits to shared tokens or outside nodes. |
| **P0 · Native iOS Metal playback (Remote iOS)** | Canonical `dotwork-compiler::bundle_for_book` (`brushwork-gpu` + compiled Metal passes) for `dotwork.brushwork.gpu.v1` candidates, promotion, and exports. |
| **P0 · Linux cloud / offline graceful degradation (E10)** | Capability negotiation by semantic output guarantees (`HostCapabilities.vision` / `images` / `inference`), zero `coreml_available` checks in Studio or engines. |
| **Any future engine plugs in with zero core edits (E13, Wall 20)** | `CreativeEngine` registry + `SchemaAgentCreativeEngine` + `RemoteCreativeEngine` + extended Wall 20 check forbidding engine-ID branching in exploration orchestration. |

---

## 6. Four-Wave Incremental Delivery Plan & Acceptance Gates

Every wave keeps `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` green.

### Wave 1 — Isolated Exploration Host, 2-Verb Seam & Non-Blocking Protocol
- Introduce the canonical protocol types & traits in `dotwork-server/src/exploration/`:
  - `CreativeEngine` (`describe` + `explore`), `HostCapabilities`, `EngineOffer`, `EngineControlSpec`, `ExploreRequest`, `Candidate`, `CheckpointOffer`, `EngineEvent`, `ArtifactRef`.
  - `ExplorationService` + durable per-workspace `ExplorationStore` (lineage tree, immutable revisions, favorites, generation fencing, bounded slot scheduler, cooperative cancellation, idempotency keys).
  - Non-blocking `exploration.describe | start | cancel | retry | get | promote` wired across Channel WS, HTTP routes, and MCP — **without** breaking existing `pipeline.run` tests during migration.
  - Single atomic `exploration.promote` transaction through `GraphHistoryStore` + reconciler (1-click Undo; zero live mutation during exploration).
  - Deterministic mock single-stage & multi-stage test engines proving all core invariants (`N = 1, 3, 6`, 10 rolls with zero live workspace diff, slot-3 failure + single-slot retry, out-of-order generation fencing, `continue` revision upgrade without rug-pull, disconnect/reconnect snapshot restore, idempotent start & promote, stale-epoch promotion rejection).

### Wave 2 — Brushwork Vertical Slice Through the Seam (+ Native iOS Metal Bundle Parity)
- Use the [Brushwork motion and paint acceptance scenes](./brushwork-motion-and-paint.md) to check how an artist's arrows guide particles through a labelled sketch.
- Refactor Brushwork behind `BrushworkCreativeEngine` implementing `CreativeEngine`:
  - `doodle + motion arrows → interpret once → N independent illustrated studies → quick live brushwork-gpu preview` (no mandatory clarification gate).
  - Lazy `intent: "continue", fidelity: "full"` on a picked candidate: invokes semantic `host.vision.layerDecomposition` (actually consuming multi-layer outputs when available, degrading cleanly when only cutout or local ink-wash is available!), rigs depth/motion, emits immutable `r3` + opaque `CheckpointOffer`s (*"Keep illustration"*, *"Keep illustration & depth"*).
  - Branching with locked illustration checkpoint generates `N` distinct craft variations (verifiably reusing the exact illustration digest!) and raises live/reroll Chat knobs (*Medium*, *Stroke Density*, *Depth Parallax*, *Wind Speed*).
  - Package Brushwork playable artifacts via `dotwork-compiler::bundle_for_book` (`brushwork-gpu` with compiled Metal passes) so remote iOS `DotworkPlayer` renders live Metal frames (fixing the `brushwork-js` poster fallback!).

### Wave 3 — HTML / CSS Agentic Vertical Slice + Taste Memory & Chat Knobs
- Extract Shotgun's reusable parallel generation + compiler-repair runner behind `HtmlCreativeEngine` writing strictly to isolated `GraphHistoryStore` Takes:
  - Generates `N` isolated, interactive `.pc` HTML/CSS candidates steered by immutable `TasteSnapshot`, `drift`, `referencePull`, `turnHistory`, and raised Chat knobs (*Paper Grain*, *Corner Softness*, *Spacing Density*, *Warmth*).
  - Emits conversational `reflection` (Taste Diff: *Cut / Keep / Shift*) and approval-gated `tasteProposal` (*Save to Taste*).
  - Supports verifiable non-linear `CheckpointOffer`s (*"Keep layout · Vary visual style"* and *"Keep visual style · Vary layout"*) + strict `SelectionRef` scope enforcement rejecting unauthorized edits outside selection or to shared tokens.
  - Wire Desktop Studio's Chat + Stage split view & Mobile Mini Studio to `exploration.*` using strictly target-agnostic UI components (Wall 20).

### Wave 4 — Extensibility Proof (`custom/lottie` Conformance) & Wall Enforcement
- Bind `examples/paperclip/engines/lottie/schema.json` through `SchemaAgentCreativeEngine` (generating `N` Bodymovin Lottie candidates from doodle + motion arrows, raising *Tempo*, *Easing Feel*, *Loop Mode* Chat knobs, and offering *"Keep artwork"* / *"Keep choreography"* checkpoints).
- Extend `scripts/check-walls.mjs` (Wall 20) to verify zero engine-specific branching across exploration orchestration and Chat knob rendering.
- **Extensibility Gate:** Adding a brand-new engine with previously unknown controls and checkpoints requires **zero** edits to Studio's exploration reducer, option gallery, Chat knob renderer, promotion service, or channel protocol.

### Deliberate v1 Deferrals
- User-facing visual node-graph pipeline editors.
- Untrusted community JS execution inside cloud workers.
- Splitting individual stages across phone + cloud mid-run.
- Speculative eager enhancement of every unpicked card in a roll.
- Simultaneous multi-user editing of the same private exploration branch.
