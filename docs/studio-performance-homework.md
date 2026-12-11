# Design Homework — Snappy Studio Performance, Functional Purity & Path-Scoped Memoization

> **Status:** Design Homework (Step 2 of Design-First Process — Zero Solutioning)  
> **Reference Prior Art Audited:** Original Paperclip Designer (`libs/js-common/src/utils/memo.ts`, `libs/designer/src/domains/api/reducer.ts`, `libs/designer/src/state/pc.ts`, `libs/designer/src/ui/logic/Editor/Canvas/`) vs. Dotwork Studio (`libs/studio/src`, `libs/ui/src`, `libs/html-host/src`)  
> **Scope:** Making every interactive surface in Dotwork Design Studio — zooming/panning, hovering/tapping elements, opening the Direct AI ("magic") bar, placing & typing comments, typing in chat & inspector fields, scrubbing sliders, and receiving live patches/collaborator updates — feel **native-snappy (60–120fps, <16ms input-to-paint)** while preserving **strict functional purity, Immer structural sharing, and path-scoped memoization**.

---

## 1. Problem & Non-Goals

### The Real User Job
When a designer works on the Design Studio screen — even on a completely empty or small canvas — every physical interaction must feel immediate, crisp, and effortless:

1. **Camera gestures (pinch-zoom, scroll-wheel zoom, pan, double-tap fit):**  
   Zooming in and out should track trackpad fingers at native display refresh rate (60–120Hz) with zero hitching, regardless of how many panels, layers, inspector controls, or chat messages are open.
2. **Pointer targeting & selection (hovering, tapping, Shift-clicking, marquee, drilling in):**  
   Moving the pointer across the canvas or tapping an element must highlight and select it in one frame, without stalling while unrelated panels recompute or background telemetry/screenshots run on the main thread.
3. **Typing in any text field (Direct AI "magic" bar, comment pin draft, thread reply, right-panel chat composer, inspector inputs):**  
   Every keystroke must echo immediately (<8ms) without triggering panel-wide re-renders, DOM event-listener churn, or per-keystroke network/store storms.
4. **Live editing & incremental DOM patching (style edits, dragging/resizing, AI patches, multiplayer updates):**  
   Only the exact DOM nodes and UI subtrees whose underlying data actually changed should re-compute or re-render. Untouched subtrees — both inside the rendered canvas DOM and inside Studio's own chrome — must stay completely idle.

### Why It Feels Sluggish Today (Observed Baseline Audit)
Even though Dotwork uses Immer for state transitions and has an atomic Rust `diff_html` → Shadow DOM `HtmlPatchSurface` patcher for the rendered canvas, **the functional-purity + memoization chain is broken in five places**:

1. **Whole-snapshot replacement inside Immer breaks path-level structural sharing:**  
   In original Paperclip Designer, incoming snapshots (e.g., `graph.dependencies`) were diffed and patched *into* the Immer draft so untouched paths kept identical object references (`===`). In Dotwork, incoming server/host snapshots (`stage/rectsCaptured`, `stage/nodeRectsCaptured`, `stage/instanceRectsCaptured`, `stage/pcInterfaceSynced`, `stage/pcInspectedSynced`, `stage/computedSynced`, `session/pcTreeUpdated`, `session/collaboratorsUpdated`, `notes/roomSynced`, `stage/inspectorUpdated`) blindly overwrite entire subtrees with freshly deserialized objects/arrays — invalidating every downstream reference even when 99% of the tree is unchanged.
2. **Unmemoized derived selectors break shallow equality on every dispatch:**  
   Selectors like `selectActiveBranch`, `selectActiveOverrides`, `selectEntityRows`, `selectInspectorSections`, `selectSelectedBox`, `selectActiveScope`, and `selectPeerSelectionBoxes` allocate fresh nested objects/arrays on every call. Because `useDotwork` runs every mounted selector on every store update and compares top-level fields with `shallowEqual`, **every single wheel/pinch zoom tick (`ui/canvasPanned`) fails equality and re-renders `Stage`, `ToolsLayer`, `StageBottomBar`/`StageChrome`, `StageTopBar`, `RightPanel` + `RightDesignerPanel` + `InspectorView` + `PcPropertiesPanel`, and `LeftPanel`.**
3. **Zero memoization boundaries on hand-written UI components + unstable props defeating leaf memoization:**  
   Auto-generated `.pc.tsx` leaf atoms are memoized, but zero hand-written views/panels are memoized, and containers pass freshly allocated objects (`root={{ ... }}`, `style={{ ... }}`), arrays, and inline closures on every render.
4. **High-frequency transient interactions share state/render scopes with heavy static trees:**  
   - Draft typing state lives at the top of 1,300–1,900 line components (`StageChrome`, `RightDesignerPanel`, `PinOverlayLayer`, `ThreadView`).
   - In `StageChrome`, typing re-runs a global `window.addEventListener('keydown')` effect on every character.
   - In `RightDesignerPanel`, every keystroke dispatches `ui/typingChanged` through the global machine and triggers an outbound typing request.
   - In `ToolsLayer`, every `mousemove` rAF calls `setHoverOverlays([])` / `setHoverOverlays(newArray)` even when the hovered target (or empty canvas) has not changed.
   - In `StageShell`, raw wheel/pinch events synchronously dispatch through the global machine and call `getBoundingClientRect()` on every event, while ~20+ heavy `backdrop-filter: blur(18–24px)` surfaces float over the transforming canvas.
5. **Unbatched layout reads & synchronous click-frame side effects:**  
   - `HtmlPatchSurface.measureNodeRects()` calls `getBoundingClientRect()` and `getComputedStyle()` on *every* `[data-pc-node-id]` element (whereas Paperclip explicitly avoided eager full-tree `getComputedStyle` on layout capture), and runs synchronously during `previewControl`.
   - `HtmlStageHost` emits 3–6 sequential unbatched dispatches per layout/selection update.
   - Clicking an element synchronously runs `flushPresenceSync` → `buildStudioFocus` (recomputing all inspector sections) and periodically calls synchronous `canvas.toDataURL('image/png')` on the main thread.

### Explicit Non-Goals (v1)
- **Not abandoning unidirectional immutable state or functional purity:** Reducers and selectors must remain pure, deterministic, and testable. We must *not* introduce ad-hoc mutable caches, imperative global backdoors that desync UI from state, or hand-rolled dirty flags scattered across components.
- **Not rewriting Studio away from React or `.pc` components:** The goal is to make Dotwork's existing React + `@fourthplaces/machine` + Paperclip `.pc` architecture fast by restoring structural sharing, pure memoization, and clean component/subscription boundaries.
- **Not optimizing server-side Rust compilation in this pass:** Rust `paperclip-html` diffing is already atomic and fast; this homework focuses on Studio client responsiveness, state/selector purity, and host-to-Studio update cadence.
- **Not degrading visual polish unnecessarily:** Glass surfaces, smooth multiplayer follow-camera transitions, and live previews should stay crisp; any compositor optimization must preserve visual fidelity.

---

## 2. Required User Affordances & Responsiveness Budgets

Every affordance below is expressed as what the user perceives and can verify:

### A. Camera & Navigation Snappiness
1. **Fluid 60–120fps Zoom & Pan:** Trackpad pinch-zoom, Ctrl/Cmd+wheel zoom, two-finger pan, touch pinch/pan, and zoom step buttons respond within a single display frame (≤16.6ms at 60Hz, ≤8.3ms at 120Hz) with zero dropped frames, even with Left Panel, Right Panel, and comment threads open.
2. **Zero Sidebar/Panel Churn During Camera Motion:** Panning or zooming the canvas never visibly lags or causes inspector controls, layer rows, top bar, or chat history to re-render or flicker — only the camera transform, zoom percentage readout, and canvas-anchored overlays update.
3. **Instant Hover Without Phantom Work:** Moving the cursor across empty canvas or staying within the same element triggers zero redundant UI work; crossing an element boundary updates only the lightweight hover outline in ≤1 frame.

### B. Selection & Direct Manipulation Snappiness
4. **Immediate Click-to-Select:** Tapping an element shows the selection box and updates the active layer highlight on the very next frame; secondary inspector/computed details populate cleanly without blocking pointer responsiveness or freezing the canvas.
5. **Smooth 60fps Drag, Resize & Slider Scrubbing:** Dragging an element, resizing handles, or scrubbing a style/GPU slider updates visually at 60fps without synchronous full-DOM style recalcs or re-rendering unrelated panels.
6. **Instant Mode / Tool Switching:** Tapping the Direct AI ("magic") button, Comment Pin tool, Doodle pen, or Design/Preview toggle opens and focuses immediately without sluggish transition frames.

### C. Zero-Lag Typing Everywhere
7. **Snappy Direct AI ("Magic") Input:** Typing in the bottom dock Direct AI bar feels like a native OS text field — zero lag per keystroke, instant `Escape` / `Enter` handling, and zero re-rendering of the rest of the dock or canvas.
8. **Snappy Comment Placement & Thread Typing:** Clicking to place a comment pin and typing in the draft bubble or an existing thread popover echoes instantaneously without re-rendering other pins, canvas overlays, or sidebars.
9. **Snappy Chat & Inspector Typing:** Typing in the Right Panel Chat composer or any Inspector text/number/style input echoes instantaneously, without re-parsing past chat messages or spamming outbound typing events on every character.

### D. Pure, Predictable Incremental Updates & Observability
10. **Path-Scoped Immutability & Purity Guarantee:** Every state update modifies only the exact object path that changed; every untouched branch preserves reference identity (`prev.branch === next.branch`). Every derived selector is a pure function of its minimal input slices and returns the exact same reference (`===`) when its inputs are unchanged.
11. **Minimal DOM Mutation Guarantee:** On live `.pc` edits, inspector tweaks, or AI patches, only changed canvas DOM nodes/CSS rules mutate (never wholesale teardown) and only Studio UI subtrees whose inputs changed re-render.
12. **Repeatable Verification / Telemetry:** Developers can measure and assert render counts, selector hit rates, and interaction frame times (zoom burst, rapid typing, element tapping, live patch bursts) via deterministic automated checks — not guesswork.

---

## 3. End-to-End User Flows

### Flow 1: Rapid Trackpad Pinch-Zoom & Pan on Design Studio
1. User opens a `.pc` project in Design Studio with Left Panel (Layers), Right Panel (Design Inspector + Properties), Top Bar, and Bottom Dock open, plus 5 comment pins on canvas.
2. User pinches to zoom in from 75% → 250% and pans rapidly across artboards over 2 seconds (~120–240 raw wheel/gesture events).
3. **Expected behavior:**
   - Canvas artboards and selection/pin overlays track the gesture smoothly at display refresh rate.
   - Left Panel, Right Panel (Inspector, Properties, Chat), Top Bar, and unrelated dock sections perform **0 React renders** during the entire gesture.
   - Zoom % pill updates cleanly without causing the whole bottom dock to rebuild.
   - Presence viewport sync to server happens lazily *after* the gesture settles (never blocking mid-gesture frames).
4. **Recovery / interruption:** User hits `⌘0` (zoom reset) or clicks an element mid-inertia; the pending gesture settles cleanly with no stale camera jump.

### Flow 2: Tapping the Direct AI ("Magic") Button & Typing a Prompt
1. User taps an element on the canvas, then clicks the Direct AI (`✦`) button (or presses `⌘J`).
2. Direct AI drawer expands and focuses the input immediately.
3. User types a 60-character prompt rapidly (~10 chars/sec) and presses `Enter` (or `Escape` to cancel).
4. **Expected behavior:**
   - Opening the drawer does not re-render Left Panel, Right Panel, or Canvas DOM.
   - Each keystroke re-renders **only** the tiny text-input / submit-button leaf — **0** global store dispatches, **0** `window` keydown listener re-attachments, **0** re-renders of Stage, Canvas, Pins, or Sidebars.
   - Submitting sends one clean event; pressing `Escape` closes cleanly whether the field is empty or non-empty.

### Flow 3: Adding a Comment Pin & Typing a Multi-Line Comment
1. User taps Comment mode (`C` or pin button), hovers over elements to pick an anchor, clicks an element to drop a draft pin, types a comment, and presses `Enter`.
2. User then opens an existing comment thread with 20 replies and types a reply.
3. **Expected behavior:**
   - Hovering over the same element while moving the mouse does not re-render the overlay layer; moving to a new element updates only the hover target outline.
   - Clicking to place the draft pin opens the composer bubble immediately without waiting for network presence sync or PNG screenshots.
   - Typing in the draft pin bubble re-renders **only** that draft composer — **0** re-renders of other pin markers or open threads.
   - Typing in an existing thread popover re-renders **only** the reply composer — **0** re-renders of the 20 existing message bubbles or rich blocks, and typing indicators are edge-triggered/throttled (sent once on start, renewed on TTL, cleared on blur/empty/submit).

### Flow 4: Tapping Elements Rapidly Across a Complex Page
1. User clicks element A → B → C → D in quick succession (~4 taps/sec) across a page with 200+ DOM elements.
2. **Expected behavior:**
   - Selection box snaps immediately on each tap; stale async `inspectPcNode` responses from A/B/C are ignored cleanly when D is already active.
   - Clicking does not freeze the main thread with synchronous PNG encoding or redundant full-tree inspector rebuilds.
   - Left Panel updates only the previously selected row and newly selected row (not all 200 rows).
   - Right Panel recomputes inspector sections **once** per selection change, reusing cached token swatches, style schemas, and untouched section data.

### Flow 5: Live Scrubbing / Typing in Inspector & Receiving Incremental Patches
1. User selects a card, scrubs a spacing/opacity slider or edits a style/text field, or an AI agent streams 10 incremental `.pc` patches over WebSocket.
2. **Expected behavior:**
   - Live preview mutates only the target DOM element/CSS variable with zero synchronous full-document `getComputedStyle` walk.
   - When authoritative server patches arrive (`HtmlPatch[]`, updated `pcTree`, updated `rects`), untouched artboards, untouched layers, untouched pins, and untouched inspector sections preserve exact object identity so only changed leaves re-render.
   - User's active text focus, cursor position, and scroll offset in Inspector/Chat/Pins are never lost when background updates arrive.

### Flow 6: Multiplayer Collaborator Presence & Streaming Agent Replies
1. A teammate moves their cursor at 30–60Hz or an AI agent streams tokens (`chat_delta`) into a thread while the user is zooming the canvas or typing in an inspector input.
2. **Expected behavior:**
   - Incoming collaborator cursor updates touch only the cursor/presence path — **0** re-renders of Right Panel Inspector, Left Panel Layers, or canvas DOM.
   - Incoming `chat_delta` tokens update only the streaming message in the active thread — **0** re-renders of unrelated messages, Stage, or Inspector.

---

## 4. Adversarial & Edge Scenarios

1. **Empty / Minimal Canvas Still Sluggish:**  
   Even with 1 empty frame and 0 pins, unmemoized selectors (`selectActiveBranch`, `selectInspectorSections`, `selectActiveScope`) currently force full-panel re-renders on every zoom tick. Any fix must make both empty *and* dense canvases equally fast.
2. **Large `.pc` Page (300–1,000+ DOM Elements, 20+ Artboards):**  
   - Full-DOM `getComputedStyle` inside `measureNodeRects()` scales linearly with DOM size and triggers forced style/layout recalculation (thrashing) on every layout pass or scrub tick.
   - Unreconciled `rects` / `nodeRects` / `pcTree` replacement invalidates all 1,000 layer rows and memo caches on every tiny edit (e.g., changing one button's background color).
3. **High-Frequency External Streams Colliding With Local Gestures:**  
   - A collaborator moving their mouse at 60Hz or an agent streaming `chat_delta` while the user is pinch-zooming or dragging a handle.
   - Incoming `pc_updated` / `roomSynced` events arriving while the user is mid-sentence in a comment bubble or inspector input (must never drop keystrokes, steal focus, or reset local draft state).
4. **Deep Component Instance & Multi-Selection Edge Cases:**  
   - Selecting 20 elements via marquee (Shift-select) and panning/zooming.
   - Entering Component Workshop (scoped variants, dimmed siblings) and verifying memoized selectors never serve stale data from the previous scope or previous active variant combo.
5. **Derived Selector Cache Traps (Purity & Staleness):**  
   - A selector that depends on a nested field or an ambient module registry (e.g. `engineRegistry` / `getInspectorAdapter` / `getPcStyleSchema` updated dynamically when a custom engine hot-reloads!). If memoized solely on `DotworkState` sub-slices without accounting for registry/schema version, hot-reloading a custom engine could serve stale inspector sections.
   - A selector that closes over mutable refs or `Date.now()` breaks purity and invalidates memoization guarantees.
6. **Memory Leaks in Memoization Caches:**  
   - Caching derived values keyed by ephemeral strings (like every `(x, y, z)` zoom coordinate or every keystroke string) in an unbounded `Map` will leak memory over a long session. Caches over object references must be garbage-collectible (weakly referenced) and primitive keys must be bounded (LRU or last-args) or avoided for high-cardinality values like camera coordinates.
7. **macOS WKWebView / Tauri Compositor Quirks:**  
   - Tauri on macOS uses WKWebView, which fires native `gesturestart`/`gesturechange`/`gestureend` alongside `wheel`, throttles `rAF` when occluded, and has disproportionately high GPU cost for stacked `backdrop-filter: blur(20px+)` layers over a live-scaling subtree.
8. **React 19 StrictMode Double-Invocation:**  
   - Pure selectors and reducers run twice in dev StrictMode; any memoization must be 100% pure and idempotent so double-invocation is a fast cache hit, never a side-effect bug.

---

## 5. Behavioral Quirks & Hard Invariants

1. **Invariant 1 — Functional Purity First (No Hidden Mutation):**  
   All state derivation remains pure functions of immutable inputs. Memoization is strictly a referential optimization over pure functions: `memoizedFn(a, b)` must always equal `rawFn(a, b)` for all inputs, with zero observable side effects.
2. **Invariant 2 — Path-Scoped Immutability (Structural Sharing Through Immer):**  
   Updating path `A.B.C` inside Immer must preserve `prev.X === next.X` for every untouched sibling/branch `X`, **including** when hydrating or syncing server snapshots (`pcTree`, `pcInterface`, `rects`, `nodeRects`, `collaborators`, `notes/roomSynced`). If an incoming snapshot is structurally equal to the existing branch at any subtree, the reducer must leave that subtree untouched so its object reference does not change.
3. **Invariant 3 — Referential Stability of Derived Selectors:**  
   Every selector passed to `useDotwork` / `useSelector` must return the **exact same reference (`Object.is`)** when none of its true input slices changed. A selector must never return a newly allocated nested object/array on unrelated state changes (e.g., `canvas.transform` changes must never invalidate `selectActiveBranch`, `selectEntityRows`, `selectInspectorSections`, `selectActiveScope`, or `selectVisiblePins`).
4. **Invariant 4 — Zero Unrelated Renders on Hot Paths:**  
   - **Zoom/Pan (`canvas.transform`):** `LeftPanel`, `RightPanel`, `StageTopBar`, and non-zoom parts of `StageBottomBar` must incur **0 re-renders**.
   - **Typing in any text input (Direct AI, Comment Draft, Thread Reply, Chat Composer, Inspector Input):** Only the local input/composer component re-renders (**0** renders of parent panels, message lists, pin lists, or Stage; **0** global listener re-binds; **0** per-keystroke network/machine dispatches).
   - **Hovering same target / empty canvas:** **0** React state updates in `ToolsLayer`.
5. **Invariant 5 — No Synchronous Main-Thread Blocking on Pointer/Click/Scrub Frames:**  
   - No synchronous `canvas.toDataURL` on click/zoom frames.
   - No synchronous full-tree `getComputedStyle` loop on layout/scrub frames (compute detailed styles lazily for selected/inspected nodes only).
   - No unbatched burst of 3–6 sequential store dispatches for a single host measurement/selection event.
6. **Invariant 6 — Focus, Draft & Caret Preservation:**  
   Background server patches, collaborator presence ticks, and history/room syncs must never blur an active input, jump the caret, or wipe uncommitted local draft text.
7. **Invariant 7 — Zero Stale Cache on Hot-Reload / File Switch / Mode Switch:**  
   Switching `.pc` files, toggling dark/light/component variants, entering/exiting Component Workshop, or hot-reloading a custom engine plugin must always invalidate or key-differentiate any memoized derivation cleanly.
8. **Invariant 8 — Architecture Walls Preserved:**  
   All changes must continue to respect `scripts/check-walls.mjs` (UI components in `@dotwork/ui` remain pure/presentational without store imports; containers in `@dotwork/studio` own store subscriptions; zero `dotwork-*` leaks into `paperclip*`).
