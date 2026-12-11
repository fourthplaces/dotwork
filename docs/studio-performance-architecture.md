# Architecture Design — Snappy Studio Performance, Functional Purity & Path-Scoped Memoization

> **Status:** Minimal Occam's-Razor Architecture (Step 4 of Design-First Process)  
> **Homework Reference:** [studio-performance-homework.md](./studio-performance-homework.md)  
> **Core Principle:** Restore the complete functional-purity chain that makes React + Immer + Paperclip fast — **path-scoped Immer reconciliation → WeakMap-keyed pure selector memoization → narrow subscriptions & leaf composers → batched host facts & lazy style reads** — with zero hacks, zero dual-state desync, and automated render-count guardrails.

---

## 1. The 6 Minimal Primitives

Every performance bottleneck identified in the homework maps to one of **six small, composable primitives**. Nothing else is introduced unless it directly earns its weight against a homework flow or invariant.

```mermaid
flowchart LR
  A["Incoming Snapshots\n(WS / Host / LiveView)"] --> P1["1. reconcileDraft()\nPath-scoped Immer patching"]
  P1 --> S["DotworkState\n(Untouched paths keep ===)"]
  S --> P2["2. memoize() Selectors\nWeakMap-keyed pure derivation"]
  P2 --> P3["3. 120fps Camera Pipeline\nrAF coalesce + isolated transform"]
  P2 --> P4["4. Leaf Composers + Hover Guard\n0 parent renders while typing/hovering"]
  H["HtmlStageHost / PatchSurface"] --> P5["5. Batched Facts + Lazy getComputedStyle\n+ Async Presence PNG"]
  P5 --> P1
  P3 --> P6["6. React.memo Boundaries\n+ Purity & Render-Count Tests"]
  P4 --> P6
```

---

### Primitive 1: `reconcileDraft(draft, next)` — Path-Scoped Immer Structural Sharing

**Location:** `libs/studio/src/app/reconcile.ts` (~75 lines, zero dependencies)

Original Paperclip Designer ran `fast-json-patch.compare` + `applyPatch` inside Immer `produce()` so incoming server snapshots only mutated the exact leaf paths that changed. We achieve the same guarantee in a single pure pass with zero extra dependencies:

```ts
export function reconcileDraft<T>(draft: T, next: T): T
```

**Semantics:**
- If `Object.is(draft, next)` → return `draft` unchanged (zero draft write).
- If both are plain objects:
  - Delete keys present in `draft` that are absent in `next`.
  - For each key `k` in `next`:
    - If `Object.is(draft[k], next[k])` → skip (zero draft write).
    - Otherwise recursively reconcile `draft[k]` with `next[k]`, assigning only if the reconciled result is not `Object.is` identical to `draft[k]`.
  - If **zero keys changed**, Immer marks the object untouched and preserves `prevObj === nextObj` all the way up to the root `DotworkState`!
- If both are arrays:
  - Optional keyed mode (`reconcileKeyedArray(draft, next, getKey)`) for entity/pin/message/collaborator lists, and positional reconciliation for ordered arrays.
  - Reuses the exact existing item object whenever an item is structurally identical; if length and every index are `Object.is` identical, writes nothing to the draft so `prevArr === nextArr`.

**Where it applies (replacing wholesale overwrites in reducers):**
- `stage/reducer.ts`: `stage/rectsCaptured`, `stage/nodeRectsCaptured`, `stage/instanceRectsCaptured`, `stage/pcInterfaceSynced`, `stage/pcInspectedSynced`, `stage/computedSynced`, `stage/inspectorUpdated`, `stage/playtestSynced`, `stage/layersSynced`, `stage/pcDiagnosticsSynced`.
- `session/reducer.ts`: `session/pcTreeUpdated`, `session/pcPagesLoaded`, `session/collaboratorsUpdated`, `session/stagingUpdated`, `session/doodleStrokesReplaced`.
- `notes/reducer.ts`: `notes/roomSynced` (keyed by `note.id`, preserving untouched `NoteItem` and `reply` references!).

**Payoff:**
- Editing 1 button's background color in `.pc` mutates only that node's rect + inspected style path. All other 199 rects, sibling nodes, untouched pins, and untouched collaborators keep their exact JS references (`===`).
- Syncing an unchanged snapshot (common on LiveView reconnects or no-op frames) produces `nextState === prevState` — **zero React work**.

---

### Primitive 2: Pure WeakMap-Chained `memoize()` & Staged Selectors

**Location:** `libs/studio/src/app/memo.ts` (~70 lines, zero dependencies, CSP-safe — no `new Function`)

Inspired directly by Paperclip's `libs/js-common/src/utils/memo.ts`, using nested `WeakMap` chains for object arguments (garbage-collected automatically when old Immer states are discarded) and a small bounded cache (`Map` with cap, e.g. 256 entries, or symbol-wrapped primitive keys) for primitive/nullable arguments (`string | number | boolean | null | undefined`):

```ts
export function memoize<Args extends readonly unknown[], R>(
  fn: (...args: Args) => R,
  options?: { maxPrimitiveKeys?: number },
): (...args: Args) => R
```

**Why WeakMap-chained memoization over exact sub-slices beats `reselect`'s 1-slot cache:**
- Even if two components call a memoized helper with different arguments (e.g. `resolvePcNodeByRuntimeId(pcTree, idA)` and `resolvePcNodeByRuntimeId(pcTree, idB)`), both hit the `WeakMap` keyed on `pcTree` instead of thrashing a 1-entry cache!
- When `pcTree` is replaced by a new Immer reference, old `pcTree` entries are garbage-collected automatically — zero memory leaks.
- **100% pure:** `memoized(a, b)` depends *only* on `(a, b)`.

**Staged refactoring of `libs/studio/src/app/selectors.ts`:**
Every derived selector extracts only its minimal true input slices from `DotworkState` and delegates to a `memoize(...)` pure function:

| Selector | Exact Input Slices (never touches `canvas.transform`!) | Key Improvement |
|---|---|---|
| `selectActiveOverrides` | `(activeProject, overridesByProject[pid])` | Stable `===` object ref across all zoom/selection/chat ticks |
| `selectActiveBranch` | `(activeOverrides)` | Fixes the #1 re-render bug (`Stage`, `StageTopBar`, `StageBottomBar`, `RightPanel`) |
| `selectEntityRows` | `(baseBook, sceneIndex, activeOverrides, rects, runtimePaintings, entities, selectedId, hoveredId, focusedId)` | Reuses unchanged `EntityRow` refs; 0 work on zoom/chat/typing |
| `selectInspectorSections` | Staged pipeline: `memoTokenSwatches(pcInterface)` → `memoBaseSections(...)` → `memoMountSections(...)` → `memoPcSections(...)` → `memoStyleSections(..., registryVersion)` → `memoEnriched(...)` → `memoLiveOverrides(...)` | **0ms O(1) hit** on every zoom/pan/hover/chat tick; only recomputes the exact stage whose input changed; `getRegistryVersion()` prevents stale cache on custom-engine HMR |
| `selectSelectedBox` | `(selectedEntity, activeOverrides, sceneIndex, rects, nodeRects, canvasFrames, activeFrameId, canvasSize, activeProject, pcTree, selectedRef, runtimeLayers, pcInspectedNode, entityId)` | Stable `===` ref when selection & rects didn't move |
| `selectExtraSelectedBoxes` | `(entityIds, ...)` | Returns shared `EMPTY_ARRAY` when `length <= 1` |
| `selectHighlightedBox` | `(hoveredId, ...)` | Returns `null` immediately with 0 allocation when not hovering |
| `selectActiveScope` | `(activeProject, pinId, notesItems, showCompleted, entities, focusedEntity, selectedEntity)` | Stable `===` ref for `RightPanel` on zoom/typing |
| `selectScopedNotes` / `selectVisiblePins` | `(activeProject, notesItems, showCompleted, activeScope / activePcPath)` | Stable `===` array ref on zoom/hover/selection changes |
| `selectPeerSelectionBoxes` | `(activeProject, activeBeaconAuthorId, collaborators, rects, pcInterface, entities, canvasSize, activePcPath)` | Stable `===` ref when peers haven't changed |

Also add a monotonic `registryVersion` counter to `libs/studio/src/app/inspector.ts` (`getRegistryVersion()`, incremented inside `registerInspectorAdapter`, `registerEnginePluginMeta`, `registerPcStyleSchema`) so custom-engine HMR always busts `selectInspectorSections` cleanly.

---

### Primitive 3: 120fps Camera Pipeline — rAF Coalescing + Isolated `transform` Subscription + GPU Hygiene

Keep `DotworkState.canvas.transform` as the **single canonical pure source of truth** (zero dual-state desync), while eliminating 99% of the per-frame work during zoom/pan:

1. **rAF-coalesced wheel & pinch in `StageShell.tsx`:**
   - Cache the shell's `DOMRect` via `ResizeObserver` (updating on resize/scroll) instead of calling `el.getBoundingClientRect()` synchronously on every wheel/gesture event.
   - Accumulate raw `wheel` `(dx, dy)` and multiply `gesturechange` `zoomFactor` in a ref, flushing **at most once per `requestAnimationFrame`** (1 `ui/canvasPanned` dispatch per display vsync instead of 2–4 per frame on 120Hz trackpads).
   - Flush/cancel cleanly on gesture end or unmount so `⌘0` / clicks never race with a queued delta.
2. **Unsubscribe all heavy containers from `canvas.transform`:**
   - **`StageBottomBar` (`Stage.tsx:1976`):** Remove `const transform = useDotwork((s) => s.canvas.transform)` from `StageBottomBar`. Instead, pass a tiny `<StageZoomControls />` container (or zoom readout slot) that subscribes **only** to `Math.round(s.canvas.transform.z * 100)`. Panning causes **0** renders even of `<StageZoomControls />`; zooming re-renders only that tiny 3-button pill!
   - **`Stage` (`Stage.tsx:294`):** Remove `useDotwork((s) => s.canvas.transform)` from the 2,344-line `Stage` component!
     - Extract a thin `StageCameraHost` wrapper that subscribes to `s.canvas.transform` and passes it **only** to `StageShell`'s transform style (`translate3d(${x}px, ${y}px, 0) scale(${z})`), `CanvasBoardLayer` (when multi-canvas), and the lightweight memoized `ToolsLayer` overlay.
     - For `manipulatorCtx` / `multiMoveCtx` / `onSurfaceClick` (which only read `transform` during an active drag/click, never during render), read `machine.getState().canvas.transform` lazily inside the event handler (or via a `transformRef`) so `Stage` itself performs **0 React renders** during pan/zoom!
   - **`SessionOverlays.tsx:1146`:** Check whether `StageOverlays` only needs `canvasTransform` when an active beacon/popover is mounted — split the transform-dependent beacon overlay into its own tiny subscriber so when no beacon is active, `StageOverlays` performs **0 renders** on zoom/pan!
3. **GPU / WKWebView compositor hygiene (`stage.css`):**
   - Add `will-change: transform;` and `contain: layout style;` on `.dw-render-layer` and `.dw-board-stage` so the canvas stays promoted on its own GPU layer.
   - Add `transform: translateZ(0);` / `contain: layout style paint;` on floating sidebars and dock shells to isolate their paint layers.
   - Toggle a transient `data-camera-moving="true"` attribute directly on `.dw-stage-shell` (via ref + 140ms settle timer in `StageShell`, **zero React state**) so we can optionally tune/freeze expensive repaints or transitions while actively pinching if profiling in WKWebView shows glass-blur compositor saturation.

---

### Primitive 4: Isolated Leaf Composers, Edge-Triggered Typing & Stable Hover Guard

Decouple every text input and hover state from giant parent trees:

1. **Direct AI ("Magic") Input (`StageChrome.tsx`):**
   - Extract `<DirectPromptDrawer>` as a `React.memo` leaf that owns `const [directDraft, setDirectDraft] = useState('')` internally.
   - Keep `directDraftRef.current = directDraft` for the `Escape` handler so the global `window.addEventListener('keydown')` effect **never tears down and re-attaches on every keystroke**.
   - Result: typing in the magic bar re-renders only `<DirectPromptDrawer>` (~15 DOM nodes), **0** renders of `StageChrome`, **0** global listener churn.
2. **Draft Comment Pin (`PinOverlayLayer.tsx`):**
   - Extract `<DraftPinComposer>` as a `React.memo` leaf that owns `pinText` internally.
   - Wrap each existing pin (`<PinMarkerAndPopover>`) in `React.memo`.
   - Result: typing a new comment re-renders **only** `<DraftPinComposer>`, **0** renders of existing pins or open thread popovers.
3. **Thread Replies (`ThreadView.tsx`):**
   - Extract `<ThreadReplyComposer>` as a `React.memo` leaf that owns `draft` internally, and wrap the message/step list in `React.memo(<ThreadMessageList>)`.
   - Result: typing in a 30-reply thread re-renders **only** `<ThreadReplyComposer>`, **0** renders of existing messages or rich blocks.
4. **Right Panel Chat (`RightDesignerPanel.tsx`):**
   - Extract `<ChatComposer>` as a `React.memo` leaf that owns `draft` internally, and wrap `<ChatMessageList>` in `React.memo`.
   - Result: typing in chat never re-renders the 1,897-line `RightDesignerPanel` or re-runs `renderCleanProse` markdown regexes on past messages.
5. **Edge-Triggered + TTL-Renewed Typing Presence (`useTypingPresence` helper):**
   - Instead of calling `send({ type: 'ui/typingChanged', typing: true })` on **every single keystroke**, use a tiny hook that:
     - Fires `onTypingChange(true)` **once** when transitioning empty → non-empty,
     - Renews at most once every **2,000ms** (well inside the Rust server's 3.5s TTL) while actively typing,
     - Fires `onTypingChange(false)` on clear, submit, blur, or 2.5s idle.
   - Cuts typing machine dispatches and network RPCs by **~95%**.
6. **Stable Hover Guard (`ToolsLayer.tsx`):**
   - Use a shared `const EMPTY_OVERLAYS: OverlayPrimitive[] = []`.
   - Track `lastHoverSigRef` (`runtimeId + mode + rounded box`). When moving the mouse across empty canvas or inside the same element, skip `setHoverOverlays` completely (**0 re-renders**).

---

### Primitive 5: Batched Host Facts, Lazy `getComputedStyle` & Non-Blocking Click Side Effects

1. **Batch `HtmlStageHost` facts into 1 atomic dispatch per pass:**
   - Replace the 3 sequential dispatches in `emitRectsForSurface` (`nodeRectsUpdated`, `instanceRectsUpdated`, `rectsUpdated`) with a single `geometryUpdated` fact (`{ nodeRects, rects, instanceRects }`) handled atomically in `stage/reducer.ts` via `reconcileDraft`.
   - Replace the 3 sequential dispatches in `emitComputedForIds` (`inspectorUpdated`, `computedBatchUpdated`, `computedUpdated`) with a single `computedBatchUpdated` (carrying `sections` optionally) handled atomically in `stage/reducer.ts` via `reconcileDraft`.
   - Change `htmlStageHost.ts:595` (`previewControl`) from synchronous `emitRectsAll()` to `scheduleEmitRectsAll()` (1 rAF coalesced).
2. **Eliminate full-DOM `getComputedStyle` from `HtmlPatchSurface.measureNodeRects()`:**
   - Stop calling `win.getComputedStyle(el)` for every `[data-pc-node-id]` element on every layout pass.
   - **Geometric fast-path for rotated OBB recovery:** Only call `win.getComputedStyle(el).transform` when `el.offsetWidth > 0 && el.offsetHeight > 0` AND the measured AABB differs from unrotated offset size (`Math.abs(r.width / scaleX - el.offsetWidth) > 1.5 || Math.abs(r.height / scaleY - el.offsetHeight) > 1.5`) — skipping `getComputedStyle` for ~99.5% of nodes while keeping pixel-identical rotated selection handles!
   - **Lazy `padding` / `margin` on Option-hover:** In `libs/html-host/src/interaction.ts`, compute `padding` and `margin` on demand for the single `from` element inside `measure()` (only when Option/Alt is held).
3. **Unblock the click frame in `session/engine.ts` & `DotworkStudio.tsx`:**
   - On `ui/entitySelected` / `ui/entitySelectionRemoved`, schedule presence sync with a short 40ms debounce (or `requestIdleCallback` / `setTimeout(0)`) instead of synchronously running `buildStudioFocus()` + `toDataURL()` inside the click dispatch.
   - Replace synchronous `candidate.toDataURL('image/png')` in `DotworkStudio.tsx:726` with async `captureCanvasPngAsync(candidate)` (`canvas.toBlob`), so presence screenshots never stall the main thread.
   - In `session/engine.ts:185`, ignore pure local ephemeral events (or `ui/typingChanged`) from rescheduling `buildStudioFocus` unnecessarily.

---

### Primitive 6: `React.memo` Panel Boundaries & Automated Purity / Render-Count Guardrails

1. **`React.memo` on major presentational views** (`LeftEntitiesPanel`, `RightDesignerPanel`, `InspectorView`, `PcPropertiesPanel`, `ToolsLayer`, `PinOverlayLayer`, `OverlayRenderer`, `StageChrome`, `StageShell`) paired with memoized callbacks/props in containers (`Stage.tsx`, `LeftPanel.tsx`, `RightPanel.tsx`, `App.tsx`) so React actually bails out cleanly.
2. **Deterministic automated verification (`libs/studio/test/performancePurity.test.ts`):**
   - **Structural-sharing tests:** Reconciling 1 changed rect in a 200-rect map preserves `===` on the other 199 rects; re-syncing identical `pcTree`/`pcInterface`/`collaborators`/`roomSynced` yields `nextState === prevState`.
   - **Pure selector memoization tests:** 100 `ui/canvasPanned` dispatches produce `Object.is` identical snapshots and 0 recomputations for `selectActiveBranch`, `selectEntityRows`, `selectInspectorSections`, `selectActiveScope`, `selectVisiblePins`, `selectPeerSelectionBoxes`.
   - **Custom-engine HMR invalidation test:** Incrementing `registerPcStyleSchema` / `registerEnginePluginMeta` invalidates `selectInspectorSections` cleanly.
   - **React render-count tests (via `React.Profiler` or render counters):**
     - 60 zoom/pan ticks → **0 renders** of `RightPanel`, `LeftPanel`, `StageTopBar`, and non-zoom `StageChrome` body.
     - 20 keystrokes in Direct AI / Draft Pin / Thread / Chat → **0 renders** of parent lists/panels and **≤1** `ui/typingChanged` dispatch.
     - 50 mousemove frames over empty canvas or same element → **0** `ToolsLayer` re-renders.

---

## 2. Traceability Matrix (Homework → Primitive)

| Homework Flow / Edge Case / Invariant | Mechanism That Handles It |
|---|---|
| **Flow 1:** Rapid 60–120Hz pinch-zoom & pan | Primitive 2 (memoized selectors) + Primitive 3 (rAF coalescing, unsubscribed containers, `<StageZoomControls />`, `will-change: transform`) |
| **Flow 2:** Magic / Direct AI button & typing | Primitive 4 (`DirectPromptDrawer` leaf + `draftRef` stable keydown listener) |
| **Flow 3:** Placing & typing comments / threads | Primitive 4 (`DraftPinComposer`, `ThreadReplyComposer`, `React.memo` pins/messages, edge-triggered typing) + Primitive 1 (`notes/roomSynced` reconciliation) |
| **Flow 4:** Rapid element tapping across 200+ nodes | Primitive 5 (batched host facts, deferred presence sync, async `toBlob` PNG, lazy `getComputedStyle`) + Primitive 2 (staged `selectInspectorSections`) |
| **Flow 5:** Live scrubbing & incremental `.pc` patches | Primitive 1 (`reconcileDraft` preserves untouched rects/nodes) + Primitive 5 (rAF `previewControl` rects, lazy `getComputedStyle`) |
| **Flow 6:** Multiplayer 60Hz cursors & streaming `chat_delta` | Primitive 1 (keyed reconciliation of `collaborators` & `notes.items`) + Primitive 2 (selectors isolated from unrelated slices) |
| **Edge Case 5:** Stale cache on custom engine HMR | Primitive 2 (`getRegistryVersion()` passed as explicit pure input to `selectInspectorSections`) |
| **Edge Case 6:** Memo cache memory leaks | Primitive 2 (WeakMap keys for objects auto-GC; bounded primitive key map; camera coords never memo-cached) |
| **Invariant 1–3:** Functional purity + Immer path identity + `Object.is` selectors | Primitive 1 (`reconcileDraft`) + Primitive 2 (`memoize`) + Primitive 6 (automated unit assertions) |
| **Invariant 8:** Zero architectural wall violations | All primitives stay strictly inside their existing package boundaries (`libs/studio`, `libs/ui`, `libs/html-host`); verified with `pnpm check:all` |

---

## 3. Recommended Execution Order (Phased, Testable Waves)

1. **Wave 1 — Functional Purity Foundation (`reconcileDraft` + `memoize` + `selectors.ts` + `inspector.ts`):**  
   Immediate massive win across every interaction; verified by purity & structural-sharing unit tests.
2. **Wave 2 — 120fps Camera Isolation (`StageShell` rAF coalescing + decoupled `transform` in `Stage` / `StageBottomBar` / `SessionOverlays` + `stage.css` GPU promotion):**  
   Makes zooming & panning buttery smooth with 0 sidebar/panel renders.
3. **Wave 3 — Zero-Lag Typing & Hover (`DirectPromptDrawer`, `DraftPinComposer`, `ThreadReplyComposer`, `ChatComposer`, edge-triggered typing presence, `ToolsLayer` stable hover guard):**  
   Makes the magic button, comments, threads, and chat feel native-instant.
4. **Wave 4 — Host & Click-Frame Pipeline (batched geometry/computed facts, lazy `getComputedStyle` in `measureNodeRects`, rAF `previewControl`, deferred presence sync + async `toBlob` PNG):**  
   Eliminates click/scrub stalls on dense `.pc` pages.
5. **Wave 5 — `React.memo` Panel Boundaries + Render-Count Verification Suite + `pnpm check:all` Gate.**
