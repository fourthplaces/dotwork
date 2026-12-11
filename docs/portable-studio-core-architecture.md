# Architecture — Portable Designer Interaction Core (`dotwork-designer-core`) for Web, Native Apple (Metal/SwiftUI), and Minimal Surfaces

> **Status:** Approved Architecture v2.1 (Signed off by GPT 6.3 Astra with 6 surgical Phase 1 amendments applied — ready for Phase 1A execution)
> **Follows:** [`portable-studio-core-homework.md`](file:///Users/craig/Developer/fourthplaces/dotwork/docs/portable-studio-core-homework.md)
> **Core Principle:** **Build portable designer semantics; resist building a new application framework around them.** Three explicit authorities (**Interaction Core**, **Surface Hosts**, **Workspace Service**), synchronous deterministic interaction transitions, engine-owned picking & live geometry, and an early native Metal feasibility proof before broad migration.

---

## 1. The Three Explicit Authorities

Instead of collapsing interaction logic, renderer picking, replicated state transport, and distributed workspace sync into one Rust megacrate, Dotwork cleanly separates **three authorities** beneath any thin UI skin:

```text
          Web Studio (React)  |  Native Apple (SwiftUI)  |  Embedded HMR Bar
                                       │
                  input, focus, IME, native menus, presentation
                                       ▼
                ┌─────────────────────────────────────────────┐
                │   1. Portable Interaction Core (Sync Rust)  │
                │         `dotwork-designer-core`             │
                │  - Canonical `NodeRef` identity & scopes    │
                │  - Selection, marquee & Escape unwind rules │
                │  - Gesture/tool statechart & edit sessions  │
                │  - Document-aware cancellation policy       │
                └──────────────┬───────────────┬──────────────┘
           interaction intents │               │ document intents
                               ▼               ▼
    ┌────────────────────────────────┐   ┌────────────────────────────────────┐
    │      2. Surface Hosts          │   │       3. Workspace Service         │
    │ (`StageHost` +                 │   │ (`paperclip` + `dotwork-server` /  │
    │  `StageInteractionHost`)       │   │  local workspace service)          │
    │ - Layout, rendering & clock    │   │ - Canonical `.pc`/`.dotproj` AST   │
    │ - Picking (`hitTest`/`Box`)    │   │ - Revisions, mutations, conflicts  │
    │ - Rotated mount transforms     │   │ - Compilation & engine discovery   │
    │ - Live geometry & overlays     │   │ - Authoritative undo/redo history  │
    │ - Temp host overrides+rollback │   │ - Layer projection & inspection    │
    └──────────────┬─────────────────┘   └────────────────┬───────────────────┘
    resolved facts │                                      │ versioned results
                   └──────────────────┬───────────────────┘
                                      ▼
                         Portable Interaction Core
```

### Why This Split Eliminates Backflips

| Authority | Owns | Explicitly Does **NOT** Own |
|---|---|---|
| **Pure UI Shell** (`UI = f(state)` — React / SwiftUI / HMR) | Pure view projection from selectors/state + emitting `ui/*` events; native OS presentation, focus/IME, accessibility, drawing `OverlayPrimitive[]` | Any side effects, any `StageHost` / Metal / `WKWebView` / network references, selection/scope/cancellation policy, picking math |
| **Portable Interaction Core** (`dotwork-designer-core`) | Pure deterministic synchronous transitions `(state, event) -> nextState`: canonical identity equivalence, selection/marquee policy, component & mount scopes, tool statechart, Escape unwinding, edit-session lifecycle (`Begin`/`Preview`/`Commit`/`Cancel`) | Any side effects, renderer layout/DOM/GPU picking, replicated JSON-patch framework, competing document undo stack, disk/network I/O |
| **Side-Effect Engines & Surface Hosts** (`stage/engine.ts` / `StageEngine.swift` + `StageHost` / `StageInteractionHost`) | **All** host side effects: pixel rendering, engine-specific picking (`hitTest`, `hitTestBox`), rotated-mount affine inversion, live 60–120Hz `observeSelection` overlays, temporary visual overrides + rollback, simulation clock, dispatching domain result events (`stage/*`) back into the machine | Pure UI presentation, cross-document selection policy, workspace persistence |
| **Workspace Service** (`dotwork-server` / local Rust service) | Canonical source graph, revisions (`baseRev`, `baseEpoch`, `txGroupId`), conflict reconciliation (`reconciler.rs`), authoritative undo/redo, compilation, heavy async inspection & layer projection | Synchronous frame-by-frame gesture/selection state |

---

## 2. Core Primitives & Contracts

### Primitive 1 — Synchronous Pure Transitions (Zero Second Store, Zero Premature Patch Framework)

Rather than introducing a custom `Tx` → `StateOp` replicated mirror runtime (which collides with `dotwork-server/src/reconciler.rs`'s invertible `StateOp` and risks intermediate-state reentrancy in `@fourthplaces/machine`), `dotwork-designer-core` starts as **synchronous, deterministic pure Rust transitions**:

```rust
pub fn transition_selection(
    current: &SelectionState,
    event: SelectionEvent,
    ctx: &SelectionContext,
) -> SelectionTransitionResult;
```

- **On Web (Phase 1):** Called **synchronously inside the existing `@fourthplaces/machine` domain reducer transaction** via `dotwork-designer-wasm`. Existing engines (`stage/engine.ts`), memoized selectors (`performancePurity.test.ts`), and Room/History panels observe **one atomic state transition** with zero second store and zero intermediate-state bugs.
- **On Apple:** Swift calls the exact same transitions synchronously through `DotworkDesignerFFI.xcframework` inside a typed `@Observable` store.
- **When to upgrade to a retained Rust handle:** Only if profiling later proves state transfer across WASM/FFI exceeds our `< 1ms` p99 transition budget—and only for the specific hot domain measured, behind versioned projections.

#### Strict Sync vs. Async Execution Rule
Synchronous WASM and Web Worker execution are **not** interchangeable consistency models (a Worker queue introduces races such as `pointerDown` → `Escape` arriving before the Worker replies). Therefore:

| Must Stay Synchronous | Must Run Asynchronous (Worker / Background `Task`) |
|---|---|
| Gesture arbitration & tool statechart | `.pc` parsing, typechecking & graph loading |
| Selection, marquee & scope transitions | `dotwork-compiler` (`naga` / `oxc`) compilation & bundling |
| Strict 1-layer-per-press Escape resolution | Workspace indexing & large search index builds |
| Shortcut eligibility & spring-loaded hold tracking | Heavy environment-aware inspection (`pcSyncEngine` full key: doc entry, virtId, variants, env, treeRev, historyPos) |
| Camera coordinate math & edit-session intent | Disk persistence & `dotwork-server` network sync |

And input streams distinguish two delivery semantics:
- **Latest-value coalescing:** Camera pan/zoom, pointer hover, collaborator cursors.
- **Ordered bounded samples:** Apple Pencil/brush strokes, pointer-down/up gesture boundaries (matching `DotworkGpuScriptHost.swift:247–283`).

---

### Primitive 2 — Canonical Identity, Explicit Coordinate Spaces & Engine-Owned Picking

#### A. Full `NodeRef` Identity & Lossless `SelectionState` Interop (Never Collapsed to Bare String IDs)
`dotwork-designer-core` mirrors the **exact** `NodeRef` contract in [`libs/stage-protocol/src/interaction.ts:9–30`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/stage-protocol/src/interaction.ts#L9-L30):
- **`NodeRef`:** `targetId: String`, `surfaceId: SurfaceId`, `mountPath: Vec<String>`, `runtimeId: String`, `virtId: Option<String>`, `sourceId: Option<String>`, `sourceFile: Option<String>`, `instancePath: Option<Vec<String>>`, `componentRef: Option<ComponentRef>`, `slotName: Option<String>`, `slotState: Option<SlotState>`, `ownerVirtId: Option<String>`. (There is **no** flat `mountId`; nested `<Mount>` boundaries are strictly `mountPath[]`.)
- **Lossless interop with existing [`SelectionState`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/studio/src/domains/selection/state.ts#L53-L72):** Existing Web state stores `entityId: string | null`, `entityIds: string[]`, and one nullable `selectedRef: NodeRef | null` alongside `scopeStack` (component & mount scopes + return targets + call-site args), `marqueeOrigin`, `focusedEntityId`, `hoveredEntityId`, `pinId`, and `draftPin`. Phase 1 explicitly defines canonical identity equality (`runtimeId` / `virtId` / `sourceId` + `mountPath` + `instancePath`), lossless round-trip mapping between `NodeRef` and legacy string IDs, and **remapping `marqueeOrigin` during live document updates** so concurrent edits/deletions never corrupt an active marquee or resurrect deleted nodes.
- Preserving `instancePath`, `mountPath`, and slot/component metadata guarantees edits inside a repeated component instance rewrite to instance-scoped overrides instead of accidentally mutating the shared component definition.

#### B. Full 5-Tuple Async Hit-Test Fencing
Async surface hit-tests (such as `marqueeController.ts:170`, which currently fences only by `requestSeq`) must be validated against a **5-tuple fence** before committing:
`(docGeneration, surfaceId, gestureGeneration, layoutRevision, requestSeq)` — preventing a delayed response from an earlier pointer-up from surviving a subsequent pointer-down or document switch.

#### C. Preserve Existing 3-Layer Renderer Protocol Distinction
Do **not** collapse in-process hosts into iframe wire messaging:
- **`StageHost`** — in-process renderer lifecycle, playback, scenes, cues, drivers.
- **`StageInteractionHost`** — engine-owned picking (`hitTest`, `hitTestBox`), rotated-mount transform inversion (e.g., `html-host/interaction.ts:660–708`), quads/polylines/rect `OverlayPrimitive`s, `observeSelection` live tracking, and drop resolution.
- **`CanvasBridge`** — strictly the wire protocol for isolated out-of-process / cross-origin surfaces (iframes, remote simulators, isolated `WKWebView`).

Engines continue to determine **what was hit**; Rust owns **the policy interpreting the hit** (replace vs. Shift-toggle, scope drill-in/out, marquee add/shrink, drag initiation, cancellation).

#### D. Explicit Coordinate Space Conversion Chain
Every `Point`, `Box`, `OverlayPrimitive`, and `PointerSample` declares its coordinate space explicitly; the **Editor Camera** is strictly separate from any **Engine Internal Camera**:

```text
Device pixels  ←(device scale)→  Viewport logical coords
               ←(editor camera)→ Document world coords
               ←(frame + mount transforms)→ Engine-local coords
               ←(engine projection / internal camera)→ Rendered content
```

---

### Primitive 3 — Explicit Reversible Edit Session Lifecycle & Document-Aware Cancellation

Cancelling a drag, slider scrub, or hover-peek cannot merely clear an in-memory Rust struct—host renderers already applied temporary CSS properties, mounted child params, or Metal uniform overrides. Every ephemeral edit follows a strict lifecycle:

```text
BeginEdit(edit_id, base_rev, target: NodeRef, original_snapshot)
  ├─ PreviewEdit(edit_id, seq, value)*   → emits host intent: ApplyHostPreview(...)
  ├─ CommitEdit(edit_id, final_value)    → emits workspace intent: CommitMutation(...)
  │     └─ Accepted | Rejected | Conflict → emits ClearHostPreview(edit_id)
  └─ CancelEdit(edit_id)                 → emits ClearHostPreview(edit_id) + restores latest valid truth
```

- **Document-aware cancellation:** Cancelling an active marquee or edit **never blindly restores a stale pre-gesture snapshot** (which resurrects nodes deleted concurrently—a real bug reproduced in `selection/reducer.ts:602–647`). Instead, `cancellation.rs` reconciles the restored intent against the **latest valid document/entity set** and preserves any concurrent remote edits to other fields.
- **Authoritative Single-Layer Escape Arbitration (Wall 8 Compliant):**
  Because six domain reducers currently consume `ui/escapePressed` (plus shell/History interception in [`DotworkStudio.tsx:1598`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/studio/src/DotworkStudio.tsx#L1598)), Escape cannot live exclusively inside the selection reducer without violating Wall 8 (one writer per slice). Instead, `cancellation::decide_escape(&pre_event_snapshot)` computes **one authoritative `EscapeDecision` against immutable pre-event state**, and each owning reducer applies *only* its matching decision within the same `@fourthplaces/machine` transaction:
  1. `CancelActiveGestureOrPreview` (dragging, resizing, marquee, text editing, hover-peek)
  2. `CloseBlockingModal` (`newProject`, `doodle`, `commandPalette` — matches [`reducer.test.ts:168–203`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/studio/test/reducer.test.ts#L168-L203))
  3. `CloseFloatingPopoverOrShell` (design popover, context menu, History shell exit)
  4. `CloseDockLens` (e.g. `animate` dock lens — fixes reproduced popover + dock-lens double-dismissal bug)
  5. `CancelCommentPlacement` (`canvas.placingComment`)
  6. `ClearDraftPin` (`selection.draftPin`)
  7. `ExitFocusOrPopScope` (`selection.focusedEntityId` → Component Workshop / mount scope pop)
  8. `ClearSelection` (`selection.entityIds` / `entityId` / `selectedRef`)

---

### Primitive 4 — Capability-Negotiated Apple Authoring Surfaces (Zero-Compromise Metal + Isolated WebKit)

Do **not** route surfaces by a brittle 2-variant `MetalNative | WebDom` enum (since `paperclip/src/schema.rs` defines 4 runtime kinds and `paperclip-html` declares `NativeUi`). Route by **negotiated renderer capabilities & available artifacts**, with authoring adapters living **outside** pure consumer `DotworkPlayer` (preserving Wall 15b):

| Apple Renderer Path | Existing Runtime Handle | Honest Authoring Capability Tier |
|---|---|---|
| **Brushwork** (`dotwork/brushwork`) | `DotworkBrushworkHandle` (`cabi.rs:830`) + `DotworkBrushworkMetalEngine` | **Entity-pickable Metal authoring:** dedicated authoring adapter exposes evaluated entity bounds + stable entity IDs across animation frames + live param preview/cancel + Metal overlay tracking. |
| **Skins** (`dotwork/skin`) | `DotworkPlayerHandle` (`cabi.rs:23`) + `DotworkMetalRenderer` + `DotworkSession` | **Surface-level Metal authoring:** full-surface selection + live param/role/scene overrides (with direct numeric FFI fast-path added alongside existing JSON param calls). Does *not* fabricate per-entity rects where a shader graph has none. |
| **Portable GPU** (`custom/*`) | `DotworkGpuScriptHost` (JSC) + `DotworkPortableGpuRenderer` | **Opt-in script authoring:** scripts optionally emit `NodeRect`/hit-test metadata; bounded pointer samples stay distinct from coalesced simulation frames. |
| **SwiftUI UI** (`target swiftui`) | Evaluated Paperclip IR → native SwiftUI live view (`PcSwiftUISurface`) + static Swift 6 export | **Live native SwiftUI authoring on iOS/iPadOS** (no on-device `swiftc` needed): renders real SwiftUI controls + embedded `DotworkView` Metal surfaces and reports bounds via SwiftUI preferences. |
| **HTML Websites** (`target html`) | Isolated `DotworkDesignerWebSurface` (`WKWebView` target, never linked into `DotworkPlayer`) | **Lazy WebDom authoring:** hosts `@dotwork/html-host` with explicit contracts for offline asset/font resolution, native pinch vs. DOM scroll/selection arbitration, revision-fenced `CanvasBridge` messages, focus/IME ownership, and a bounded warm-park / teardown pool. |

*(Note: macOS Brushwork & Portable GPU render loops currently tick on 60Hz timers at `DotworkView.swift:546, 891`; upgrading native authoring surfaces to display-link / ProMotion 120Hz pacing is an explicit native milestone rather than an unverified assumption.)*

---

### Primitive 5 — Honest Workspace Capabilities & Existing Rust Reuse

Do **not** duplicate Rust intelligence that already exists, and do **not** hand-wave offline-to-paired distributed sync:

1. **Reuse existing Rust document & reconciler infrastructure:**
   - Layer-tree projection (`paperclip/src/tree.rs:112–124`, `dotwork-server/src/sessions/pc_live.rs:1973–2006`) and environment-aware inspection (`pc_live.rs:2557–2591`) already live in Rust.
   - Provenance remains at full fidelity (`protocol.ts:796–815`: provenance stacks, computed fidelity, animated values, inactive declarations, clamping, reset previews)—never regressed to a 6-state flat enum.
   - Authoritative revisioned mutations (`baseRev`, `baseEpoch`, `txGroupId`), actor leases, conflict resolution, and self-scoped undo/redo live in the Workspace Service (`dotwork-server/src/reconciler.rs`, `channel_routes.rs:742–795`), **not** as a competing undo stack inside `dotwork-designer-core`.
2. **Explicit Workspace Capability Tiers:**
   - **Source Authoring** (`.dotproj` / `.pc` full graph + engine discovery + assets)
   - **Bundle Remixing** (editable `.dotwork` bundle params/scenes/roles)
   - **Playback Only** (`.dotwork` bundle without original `.pc` sources)
3. **Offline ↔ Paired Reconciliation (Dedicated Future Architecture):**
   - Local standalone editing (on-device `.dotproj`/`.dotwork`) and paired live editing (`dotwork-server`) operate cleanly as distinct session backends first.
   - Automatic offline-to-paired conflict reconciliation (durable pending op logs with stable op IDs, lost-ack recovery, expired-ancestor fallback, identity remapping across reconnect) will get its own dedicated RFC built atop `reconciler.rs` once Phase 1–2 prove the portable interaction core.

---

## 3. Architectural Walls & Crate Boundaries

| Crate / Target | Dependencies | Enforced Wall (`scripts/check-walls.mjs`) |
|---|---|---|
| `libs/rust/dotwork-designer-core` | Phase 1: `serde` + `std` only (zero `paperclip` graph or `dotwork-runtime` until concretely required) | Pure, zero I/O (`std::fs`, `std::net`, `std::process`, `tokio`, `wgpu` forbidden) |
| `libs/rust/dotwork-designer-wasm` | `dotwork-designer-core`, `wasm-bindgen` | Strictly separate from `dotwork-wasm` so `pkg-player` stays **< 1 MB raw** (`build-rust-wasm.sh:132–139`) |
| `libs/rust/dotwork-designer-ffi` | `dotwork-designer-core` (+ optional authoring adapter feature) | Zero `wgpu`, zero `WebKit`; clean C-ABI for `DotworkDesignerFFI.xcframework` |
| `libs/swift/Sources/DotworkDesigner` | `DotworkDesignerFFI`, `DotworkPlayer` | Pure SwiftUI + Metal; zero `WebKit` |
| `libs/swift/Sources/DotworkDesignerWebSurface` | `DotworkDesigner`, `WebKit` | Isolated strictly to `target html`; never imported by `DotworkPlayer` (Wall 15b) |

- `paperclip`, `paperclip-html`, and `paperclip-lsp` stay **100% Dotwork-agnostic** (Wall 18).
- Existing domain ownership rules (Walls 6–12 in `@dotwork/studio`) remain intact: `dotwork-designer-core` executes inside the owning domain reducer rather than introducing a catch-all cross-slice writer.

---

## 4. Measurable Acceptance Gates

| Metric | Target Gate |
|---|---|
| Synchronous Rust interaction transition (incl. WASM/FFI overhead) | **p99 < 1 ms** |
| Interactive frame budget (camera pan/zoom, marquee, drag, live scrub) | **≤ 16.67 ms** @ 60Hz / **≤ 8.33 ms** @ 120Hz |
| Camera-only updates | **0** unrelated layer or inspector invalidations |
| Slider / drag gesture | **1** committed workspace transaction on release |
| Cancelled gesture / hover-peek | **0** committed transactions; host visual override cleanly reverted; deleted nodes never resurrected |
| Stale asynchronous inspection / hit responses | **0** accepted stale results across rapid doc/selection switches |
| Document-switch stress (Metal ↔ HTML) | Bounded retained surface & GPU memory pool (no unbounded leaks) |
| Portable behavioral parity | **100%** identical semantic outputs across recorded trace fixtures in Rust & Web |

---

## 5. Phased Execution Plan (Lean Proof First, Early Native Metal Validation)

### Phase 1 — Scoped Selection, Marquee, Cancellation & Early Native Metal Feasibility

Explicitly **excludes** command palette, full camera migration, inspector port, persistence, and offline-to-paired sync so we prove the hardest boundaries cleanly and quickly.

- **Phase 1A — Language-Neutral Behavioral Trace Fixtures & Corrected Oracle:**
  - Extract canonical trace fixtures from existing suites (`marqueeSelection.test.ts`, `marqueeController.test.ts`, `mixedEngineScope.test.ts`, `componentWorkshop.test.ts`, `performancePurity.test.ts`).
  - Mark the two reproduced bugs as **explicit corrected expectations** (so shadow comparison distinguishes intentional fixes from parity regressions):
    1. Single `Escape` closing both a design popover and dock lens (governed by the single authoritative 8-step `EscapeDecision` table above).
    2. Cancelling an additive marquee resurrecting a concurrently deleted entity (reconciling `marqueeOrigin` against live valid nodes).
  - Include explicit fixtures for `pointer-up → new pointer-down → delayed old hit response` (5-tuple fence), single select, Shift-toggle, repeated component instances sharing `sourceId`, nested `<Mount>` (`mountPath[]`), component scope entry/exit, additive marquee grow/shrink, mid-gesture deletion/remapping, blur/pointer cancellation, and strict 1-layer Escape unwind.
- **Phase 1B — Minimal `dotwork-designer-core` + `dotwork-designer-wasm`:**
  - `src/{lib.rs, identity.rs, selection.rs, gesture.rs, cancellation.rs}` + `tests/traces.rs` (`serde` + `std` only).
  - Preserves exact `NodeRef` (`targetId`, `surfaceId`, `mountPath[]`, `runtimeId`, `virtId`, `sourceId`, `sourceFile`, `instancePath`, `componentRef`, slot metadata) and lossless `SelectionState` interop; consumes engine-resolved hits/boxes without duplicating renderer picking.
- **Phase 1C — Zero-Second-Store Web Integration (Shadow Comparison → Cutover):**
  - Keep `StageHost`, `StageInteractionHost`, `StageGeometryChannel`, `@fourthplaces/machine`, and memoized selectors intact.
  - Execute Rust synchronously inside the existing `@fourthplaces/machine` transaction in **shadow comparison mode first** (allowing explicit corrected-oracle exceptions for the 2 fixed bugs, with safe instant rollback); compute one pre-event `EscapeDecision` so all 6 owning reducers stay Wall 8 compliant; upgrade `marqueeController.ts` to the 5-tuple async hit-test fence; then cut over once parity + corrected traces pass.
- **Phase 1D — Real Rendering Diversity on Web (Including Rotated Marquee Fix):**
  - Verify against **(1) dense HTML** (overlapping components, repeated instances, slots, rotated mounts, embedded child engine) and **(2) playing Brushwork** (moving entities, live tracking selection overlays) with **zero per-frame full-geometry serialization through WASM**.
  - Add an explicit **45°-rotated marquee fixture** and fix [`libs/html-host/src/interaction.ts:1064`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/html-host/src/interaction.ts#L1064) (which currently inverse-transforms only 2 opposite corners, collapsing a 45°-rotated square into a line in child coords) cleanly inside the HTML host by inverse-transforming all 4 marquee corners.
- **Phase 1E — Early Native Apple Metal Feasibility Harness (Explicit Brushwork Runtime Work Included):**
  - Explicitly schedule the required runtime work in `dotwork-runtime` & `dotwork-player-ffi`:
    - Retain stable entity IDs on `EntityDef` ([`brushwork.rs:85`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/rust/dotwork-runtime/src/brushwork.rs#L85)) and extract same-frame evaluated entity bounds alongside frame buffers ([`cabi.rs:925`](file:///Users/craig/Developer/fourthplaces/dotwork/libs/rust/dotwork-player-ffi/src/cabi.rs#L925)) while preserving zero-allocation frame stepping.
    - Expose a minimal designer FFI bridge + one reversible temporary parameter override hook.
  - Build a tiny dev-only macOS Metal harness (no full SwiftUI Studio, no native inspector, no offline sync) that opens a real Brushwork bundle, tracks one moving entity with stable identity across animation frames, draws a native selection overlay, applies & cleanly cancels a temporary parameter override, calls the **exact same `dotwork-designer-core` transitions** used by Web, and measures frame pacing & input-to-presentation latency.
- **Phase 1 Exit Criteria:** All 9 gates green (deterministic trace parity, both reproduced bugs fixed, zero duplicate selection state, zero extra machine events, Room/History/Inspector intact, zero full-geometry WASM serialization during animation, native moving-entity Metal proof passing, `pnpm check:all` green).

### Phase 2 — Edit Sessions, Command Semantics & Shared Projections
- Add explicit `BeginEdit` / `PreviewEdit` / `CommitEdit` / `CancelEdit` lifecycle with host-override rollback across HTML, mounted engines, and Metal.
- Unify command eligibility, spring-loaded hold tracking, and fuzzy search ranking (covering both `commands/registry.ts` and `quickFindIndex.ts`).
- Consolidate duplicated TS projections (`pcLayerTree.ts` reconciliation glue, `pcInspector.ts`, `pcColorTokens.ts`) atop existing Rust `paperclip` / `pc_live` services while preserving full `protocol.ts` provenance stacks.

### Phase 3 — Native Apple Designer App (SwiftUI `.pc` + Hybrid Stage)
- Package `DotworkDesignerFFI.xcframework` (`ios-arm64`, `ios-arm64-simulator`, `macos-arm64`) + native Brushwork/Skin/Portable-GPU authoring adapters (display-link 120Hz pacing + direct numeric param FFI).
- Build thin SwiftUI `.pc` studio views implementing Layer 2 `props.pc` contracts over shared [tokens.pc](file:///Users/craig/Developer/fourthplaces/dotwork/libs/ui/src/studio-ui.dotproj/pc/tokens.pc).
- Wire the capability-negotiated Hybrid Stage: pure-Metal `DotworkView` + live native `PcSwiftUISurface` (`target swiftui`) + isolated `DotworkDesignerWebSurface` (`target html` with offline assets, gesture arbitration, and bounded warm-park pool).
- Connect paired live `dotwork-server` workspace backend + standalone local `.dotproj`/`.dotwork` editing.

### Phase 4 — Offline Reconciliation RFC, Secondary Panels & Minimal Surfaces
- Author dedicated offline-to-paired reconciliation architecture atop `dotwork-server/src/reconciler.rs`.
- Incrementally share secondary panels (`notes`, `historyReel`, `modals`) and spin up minimal skins (e.g., embedded HMR Live Design Bar) directly over the proven interaction core.
