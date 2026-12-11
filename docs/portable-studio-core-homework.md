# Design Homework — Portable Designer Core Across Web, Native Apple (Metal/SwiftUI), and Minimal Surfaces

> **Status:** Design Homework (Step 2 — Zero Solutioning; Ready for Checkpoint Review)
> **Scope:** Unifying Dotwork's designer behavior—the full core editing loop first (stage, camera, selection, layers, inspector, command palette, undo/redo, live sync), with secondary panels migrating incrementally behind the same seam—so Web, native Apple (iOS/iPadOS/macOS with Metal-first rendering), and future minimal shells (e.g., embedded HMR design bar, Windows/Android) all behave identically without sacrificing native 60–120Hz responsiveness or Metal directness.

---

## 1. Problem & Non-Goals

### The Real User Job
A designer using Dotwork should get the **exact same creative capabilities, mental model, shortcuts, selection semantics, and precision** regardless of which surface they open:

1. **Web / Desktop Studio stays effortlessly smooth under heavy load:**
   Editing large design systems, scrubbing live shaders/tokens, opening the command palette, or receiving rapid live updates from disk/collaborators never freezes the browser UI, drops frames during pan/zoom, or lags while typing.
2. **Native Apple (iOS / iPadOS / macOS) feels genuinely close to the metal—zero compromises:**
   - Every painterly, shader, skin, and portable visual canvas (*Brushwork*, *Watercolor*, *Currents*, *Dotwork Skins*, portable GPU scenes) renders directly at native display refresh rate (up to 120Hz ProMotion) with immediate touch, trackpad, and Apple Pencil responsiveness—no web chrome tax, no stutter, no blurry wrapper feel.
   - Website / HTML canvases still open and inspect cleanly inside a hybrid stage alongside native Metal canvases, without dragging the entire native app into a web shell.
   - Works both **standalone offline** (opening and editing local projects directly on-device) and **paired live** with a workspace host (live file watchers, multiplayer collaboration, AI tools).
3. **One capability built once lifts every studio and embedded surface:**
   Adding a designer capability—smarter selection snapping, a new command palette action, token autocomplete, provenance inspection, undo grouping, or multi-select alignment—automatically works across Web Studio, Native Apple, an embedded live/HMR floating design bar, and future desktop/mobile editors without re-implementing business rules in multiple UI codebases.
4. **Incremental, zero-disruption rollout:**
   The Web Studio migrates onto the shared designer core first and is battle-tested end-to-end before building the native SwiftUI shell—without freezing Web product development or forcing a risky big-bang rewrite of every secondary panel on day one.

### Explicit Non-Goals (Phase 1)
- **Not forcing identical visual chrome across platforms:** Desktop Web uses multi-rail IDE chrome; iOS/iPadOS uses native sheets, touch hit-targets, and system controls; an embedded HMR bar uses a minimal floating pill. Shared *capabilities and behavior* do not mean identical desktop layouts crammed onto a phone.
- **Not migrating every secondary panel on day one:** Room chat, History/Change Reel, AI dialogue drawers, and narrative/manuscript drawers continue working seamlessly during Phase 1 and migrate incrementally after the core editing loop is proven end-to-end on Web.
- **Not re-implementing native OS text/gesture physics inside the shared core:** Text caret blink/IME composition, native scroll momentum, rubber-banding, keyboard avoidance, and system sheet detents belong to each platform's native feel.
- **Not rendering arbitrary HTML/CSS websites directly through Metal:** Website canvases continue to require a real web layout/rendering engine; the hybrid stage isolates that strictly to HTML canvases while keeping Metal-capable engines 100% native.
- **Not breaking existing visual design files or target isolation:** Existing `.pc` and `.dotwork` projects continue opening cleanly with zero breaking syntax changes.

---

## 2. Required User Affordances

Every affordance below must work consistently across Web and Native Apple (and selectively on minimal surfaces like an embedded HMR overlay):

### A. Stage, Hybrid Canvas & Camera Navigation
1. **Fluid 60–120Hz Pan, Zoom & Fit:**
   Pinch-to-zoom (trackpad or two-finger touch), wheel zoom, Spacebar-drag pan, double-tap/hotkey fit-to-canvas (`⌘0`), zoom-to-selection, and crisp zoom-percentage readout—tracking fingers/cursor within a single display frame with zero UI panel flicker.
2. **Hybrid Canvas Rendering (Metal-Direct + Embedded Web):**
   - Metal-capable canvases (*Brushwork*, *Skins*, *Watercolor*, *Portable GPU*) render directly at native resolution and frame rate with instant parameter, seed, variant, play/pause, and brush/pointer interaction.
   - Website (`html`) canvases render faithfully in an embedded web surface inside the same stage coordinate space, sharing the exact same camera, selection overlays, hover outlines, and inspector workflow.
   - Switching tabs or documents between a Metal-native canvas and an HTML website canvas feels seamless, preserving per-document camera position and playback state.
3. **Live Playback & Engine Controls:**
   Play/pause, restart, seed reroll, timeline/marker scrubbing (for scrubbable engines), and calm/reduced-motion toggle—always reflecting the active canvas's real clock model (showing zero playback chrome for static documents).

### B. Pointer Interaction, Selection & Direct Manipulation
4. **Mutually Exclusive Canvas Gestures:**
   Selecting, dragging frames/elements, resizing via handles, marquee box-selection (including additive Shift-select, deep-select, and Spacebar-reposition while marqueeing), panning, inline text editing, freehand drawing/doodling, and external asset drop-hover never fight each other or get stuck in half-finished states.
5. **Rich Selection Semantics:**
   Single-click selection, Shift multi-select, double-click drill-in (and Component Workshop isolation), hover outline targeting without phantom updates on empty canvas, layer-tree ↔ canvas synchronized selection, and predictable parent/sibling keyboard navigation.
6. **Smooth Direct Drag, Resize & Live Scrubbing:**
   Dragging an element, resizing a box, or scrubbing an inspector slider updates the canvas live at display refresh rate, snaps cleanly to design tokens/guides where applicable, and commits **one** clean undoable change on release (never 120 undo entries per drag).
7. **Spring-Loaded Hold Actions & Predictable Escape Unwinding:**
   - Hold-to-act shortcuts (e.g., hold `Space` to pan, hold `I` to isolate selection) engage on press and cleanly release on key-up *or* window blur/app backgrounding.
   - Pressing `Escape` always unwinds **strictly one layer per press** in one authoritative priority order: (1) active pointer gesture / ephemeral preview → (2) open blocking modal → (3) open floating popover / shell overlay → (4) active dock lens → (5) canvas comment-placement mode → (6) draft comment pin → (7) active focus / Component Workshop / mount scope → (8) active canvas selection—never dismissing two layers on one press.

### C. Layers, Inspector, Provenance & Live Peek
8. **Synchronized Layer / Entity Tree:**
   Expand/collapse nodes, filter/search layers, select/multi-select, toggle visibility/lock, rename, reorder/reparent, and inspect virtual sub-layers for custom engines—updating only changed rows when edits happen.
9. **Dynamic Schema-Driven Inspector:**
   Displays contextual sections and controls for the active selection (layout, appearance, typography, variants, props, slots, custom engine shader/brush knobs), with provenance indicators (Default / Inherited / Token / Local / Overwritten), one-click reset, and token binding autocomplete.
10. **Zero-Pollution Hover-Peek:**
    Hovering a color swatch, font, theme, variant, or style preset previews the change live on the canvas immediately—without mutating the document, marking it dirty, broadcasting a committed edit, or polluting the undo stack—and reverts cleanly on mouse-out or cancel.
11. **Variant, Theme & Breakpoint Switching:**
    Switching document themes (`dark` / `light` / `compact`), toggling compound component variants (`a + b`), or previewing responsive breakpoints updates the canvas and inspector state immediately and consistently.

### D. Command Palette, Shortcuts & Global Actions
12. **Context-Aware Command Palette (`⌘K`) & Keymap:**
    Fuzzy-searching actions, documents, components, tokens, and views; filtering out unavailable commands based on current context (canvas vs. preview vs. selection vs. panel); displaying platform-appropriate shortcut glyphs (`⌘` on Apple, `Ctrl` on Windows/Linux); and executing commands uniformly whether triggered from the palette, keyboard shortcut, or native OS menu bar.
13. **Reliable Undo / Redo:**
    Coalesced undo/redo history for local edits (typing bursts, slider scrubs, drags collapse into meaningful steps), clearly displaying what will be undone/redone, and never corrupting state when external disk or collaborator edits arrive between undo steps.

### E. Workspace Modes, Offline/Online Continuity & Selective Skins
14. **Dual Workspace Continuity (Standalone Offline ↔ Paired Live):**
    - A user on iOS/iPadOS/macOS can open local projects, edit, scrub, undo/redo, and save with zero network connection.
    - Connecting to a paired live workspace host adds real-time disk watching, multiplayer cursors/selection/follow, and AI tools without changing how editing works.
    - Disconnecting mid-session degrades gracefully to local editing without losing unsaved work or freezing the UI, and reconnecting reconciles cleanly.
15. **Surface-Scoped Capabilities (Minimal Skins Stay Minimal):**
    An embedded HMR design bar or compact mobile sheet can attach to the exact same designer core and expose only a subset of affordances (e.g., element picker + token/variant inspector + quick undo) without paying for unused panels (layer tree, chat, modals, history) or receiving dead-weight updates.

---

## 3. End-to-End User Flows

### Flow 1: High-Frequency Pan, Zoom & Scrub on a Dense Project (Web & Native 120Hz)
1. User opens a dense project (300+ elements or a multi-pass Brushwork/GPU scene) with Layers, Inspector, and Top/Bottom bars visible.
2. User pinch-zooms rapidly from 50% → 300%, pans across artboards, and scrubs an inspector slider (e.g., spacing, blur, or brushwork pigment flow) continuously for 3 seconds.
3. **Expected outcome:**
   - Canvas tracks fingers/pointer at native 60–120Hz with zero visible lag or frame drops.
   - Untouched panels (layer rows, unrelated inspector sections, top bar, command palette) perform zero unnecessary work.
   - Releasing the slider commits exactly **one** undo step and one clean persistence/sync update; pressing `⌘Z` returns directly to the pre-scrub value.

### Flow 2: Command Palette Search & Execution Across Platforms
1. User is editing a selected component on canvas and presses `⌘K` (or taps the Quick Command button on iPad/iPhone).
2. User types `"dark"` or `"zoom fit"` rapidly at 10+ chars/sec and hits `Enter` (or taps a result).
3. **Expected outcome:**
   - Palette opens instantaneously and focuses the query field with zero dropped keystrokes or caret jumps.
   - Matching commands rank identically on Web and Swift, respecting active context (e.g., selection-only commands appear when an element is selected and hide when nothing is selected).
   - Executing the command closes the palette, applies the action cleanly, and returns keyboard focus to the canvas so subsequent shortcuts (`V`, `Space`, `⌘Z`) work immediately.

### Flow 3: Switching Between a Metal-Native Brushwork Canvas and an HTML Website Canvas (Swift)
1. User opens a project containing both a `dotwork/brushwork` living illustration and a `target html` landing page in the native Apple designer.
2. User edits the Brushwork canvas: paints/nudges strokes, scrubs wind/pigment knobs at 120Hz, rerolls seed, and toggles Play/Pause—all rendering directly to Metal with zero web overhead.
3. User switches to the HTML website document via the Layer/File switcher or Command Palette.
4. **Expected outcome:**
   - Stage cleanly transitions to the embedded web canvas surface while keeping the exact same native SwiftUI chrome, camera gestures, selection overlays, and inspector controls.
   - Switching back to the Brushwork document restores its exact camera viewport, selection, and playback state instantly with zero lingering web memory/GPU waste.

### Flow 4: Rapid Selection Switching & Live Hover-Peek
1. User clicks elements `A → B → C → D` rapidly (4–5 taps/sec) across a complex canvas, then opens a color or font picker and sweeps the pointer across 15 presets before clicking outside to cancel.
2. **Expected outcome:**
   - Selection box and layer highlight snap to `D` immediately; any slower async inspection results from `A`, `B`, or `C` are discarded cleanly and never overwrite `D`'s inspector.
   - Sweeping across the 15 presets previews each one live on `D` with zero flicker; cancelling restores `D`'s exact original appearance, leaves the document clean (no dirty dot), and adds zero entries to the undo stack.

### Flow 5: Offline Standalone Editing → Paired Live Reconnect
1. User opens a local project on iPad on a flight (no server, no Wi-Fi), edits tokens, rearranges layers, scrubs Brushwork parameters, and undoes/redoes several steps.
2. Later, user connects to a Mac running the workspace host (or a Wi-Fi drop recovers mid-session during live paired editing).
3. **Expected outcome:**
   - Offline editing feels 100% full-featured for core design, inspection, undo/redo, and Metal playback—no hanging spinners or modal connection-error walls.
   - On reconnect, the designer clearly shows live status, preserves local uncommitted drafts/focus, reconciles workspace changes predictably, and resumes live file/multiplayer sync without resetting camera or selection unnecessarily.

### Flow 6: Embedded HMR / Minimal Surface Editing
1. Developer activates an embedded live design bar inside a running app preview (narrow viewport, no sidebars, no file browser).
2. Developer taps an element in the running app, adjusts padding/color via token autocomplete, toggles a variant, and hits Undo.
3. **Expected outcome:**
   - Exact same selection, provenance, token matching, and undo behavior as full Studio.
   - Zero wasted computation for non-existent desktop panels (layers, chat, modals, history).

### Flow 7: Mid-Gesture Cancellation & Recovery
1. User is halfway through dragging an element (or holding `Space` to pan, or holding `I` to isolate), and either presses `Escape`, switches OS apps (`⌘Tab`), or receives an incoming phone call / iOS multitasking split resize.
2. **Expected outcome:**
   - The active gesture cancels cleanly; the element snaps back to its pre-drag position (no half-moved orphan state, no stuck pan/isolate mode), and the stage returns to `idle`.

---

## 4. Adversarial & Edge Scenarios

1. **Async Processing Colliding With Typing & Caret Position:**
   User types rapidly in the Command Palette, Layer search, or an Inspector numeric/text input while live updates (file watcher edits, collaborator cursors, or background computation results) stream in at 30–60Hz.
   - *Failure mode to prevent:* Caret jumping to the end of the field, dropped characters, input losing focus, or an incoming background update clobbering uncommitted text the user is mid-typing.
2. **Continuous Gesture Latency vs. Background Execution:**
   User drags a slider or pinches to zoom on Web (where heavy work runs off the main thread) or 120Hz iOS.
   - *Failure mode to prevent:* Visible 1–3 frame rubber-band lag behind the finger/cursor, jittery snapping back to an older coordinate when an older async update arrives after a newer gesture frame.
3. **Synchronous Browser Shortcut Interception:**
   User presses `⌘Z`, `⌘K`, `Space`, `Backspace`, or `Escape` in the Web designer.
   - *Failure mode to prevent:* Browser triggers native Back navigation, page scroll, or browser address-bar search because shortcut interception waited asynchronously on background state before deciding whether to consume the key event.
4. **Heavy Background Work Starving User Interaction:**
   User opens a huge `.pc` workspace (1,000+ nodes, dozens of files) or triggers a full shader/project recompile right before panning the canvas or opening `⌘K`.
   - *Failure mode to prevent:* UI freezing for 100–500ms, queued pointer moves piling up into a sluggish burst ("motion replay") after compilation finishes.
5. **Concurrent External Mutation During Active Local Drag / Edit:**
   While the user is dragging an element or editing a property, an AI agent or teammate (or external IDE saving a `.pc` file on disk) modifies a sibling element—or deletes the very element the user is dragging.
   - *Failure mode to prevent:* Silent corruption, dangling selection pointing at a deleted node, crash during drop commit, or wiping the user's untouched local selection when an unrelated file updates.
6. **Stale Race on Rapid Document / Target Switching:**
   User switches rapidly `Doc A (HTML) → Doc B (Metal Brushwork) → Doc C (HTML)` before Doc A finishes loading/measuring.
   - *Failure mode to prevent:* Doc A's delayed measurements, inspector schema, or surface frames painting onto Doc B or Doc C.
7. **Huge Scale & Unbounded Memory Growth:**
   User works in one continuous session for 2+ hours: 10,000+ pan/zoom frames, 500 undo steps, 100 hover-peeks, switching across 20 documents.
   - *Failure mode to prevent:* Unbounded history/cache growth, leaked Metal textures or retained web surfaces from closed tabs, or sluggishness creeping in over time.
8. **Window Blur / Backgrounding / Split-View Resize:**
   User holds a spring-loaded key (`Space` or `I`) and switches apps, or rotates an iPad / resizes a Stage Manager window mid-drag.
   - *Failure mode to prevent:* Stuck modifier/hold state, misaligned hit-testing coordinates between canvas and selection overlays after resize/DPR change.
9. **Web vs. Native Feature Parity Drift During Incremental Migration:**
   During Phase 1, the core editing loop runs on the new shared designer core while secondary panels (e.g., room chat, history reel) still run in the existing Web shell.
   - *Failure mode to prevent:* Split-brain state where selecting an element in the new core doesn't sync with a legacy secondary panel (e.g., pinning a comment to the selected node or jumping from History Reel back to Design mode).
10. **Strict Native Accessibility & Reduced Motion:**
    User has Reduce Motion, Increased Contrast, VoiceOver, or Dynamic Type enabled on iOS/macOS, or keyboard-only navigation on Web.
    - *Failure mode to prevent:* Hover-only affordances unreachable by touch/keyboard, animations ignoring reduced-motion preferences, or canvas overlays blocking accessible native controls.

---

## 5. Behavioral Quirks & Hard Invariants

1. **Invariant 1 — Single Behavioral Truth Across All Skins:**
   Every semantic designer rule (selection, marquee intersection, tool statechart transitions, Escape unwinding order, command availability/ranking, inspector provenance, undo coalescing) must produce identical results on Web, Native Apple, and minimal/embedded surfaces for the same input sequence.
2. **Invariant 2 — Zero Main-Thread UI Blocking:**
   Heavy parsing, compilation, workspace indexing, search ranking, and state computation must never block frame presentation, scrolling, typing, or 60–120Hz canvas gestures on either Web or Apple platforms.
3. **Invariant 3 — Zero Input Lag or Caret Jumps (Optimistic Local Continuity):**
   - Typing in any text field must echo instantaneously with zero caret jumps and zero lost keystrokes—background updates must never clobber an actively focused, dirty input.
   - Continuous pan/zoom/drag/scrub gestures must never wait on a full round-trip before updating on-screen visuals, and stale acknowledgments must never pull visuals backward ("rubber-banding").
4. **Invariant 4 — Fine-Grained Incremental UI Updates Only:**
   Updating a single property, camera transform, or selection target must update only the exact UI controls and canvas regions affected—never rebuilding whole panels, untouched layer rows, or unrelated surfaces.
5. **Invariant 5 — Coalesced Latest-Value Delivery vs. Ordered Sample Preservation:**
   - High-frequency latest-value inputs (camera pan/zoom, pointer hover, collaborator cursors) must coalesce cleanly so the UI renders the latest state per display frame rather than replaying stale backlogs.
   - Gesture-critical and stroke inputs (Apple Pencil/brush strokes, pointer-down/up boundaries) must preserve ordered, bounded samples so strokes never drop corners or miss transitions.
6. **Invariant 6 — Explicit, Reversible Edit Lifecycles (Reconciled Against Latest Truth):**
   Hover-peeks, in-flight drags, slider scrubs, and spring-loaded hold modes must never dirty the document, emit premature committed edits, or pollute the undo stack. Cancelling (via `Escape`, blur, or interrupt) must explicitly revert any temporary host-side visual overrides *and* reconcile prior intent against the **latest valid document**—never resurrecting an entity deleted concurrently or clobbering a remote edit that arrived mid-preview.
7. **Invariant 7 — Zero-Compromise Metal Directness & Bounded Resource Lifecycle on Apple:**
   Metal-native canvases (*Brushwork*, *Skins*, *Portable GPU*) must execute and render natively on Metal with zero WebKit dependency in their render or interaction loop; embedded web surfaces exist strictly for `target html` canvases and are never instantiated on Metal-only documents. Inactive surfaces follow an explicit bounded warm-park / teardown policy so repeated document switching stays within bounded memory and GPU budgets.
8. **Invariant 8 — Honest Workspace Capabilities & Offline Seam:**
   Core interaction, previewing, and Metal playback must never stall waiting on a network round-trip. The product must honestly distinguish **source authoring** (`.dotproj`/`.pc`), **bundle remixing**, and **playback-only** (`.dotwork`) capabilities, and treat offline-to-paired distributed conflict reconciliation as an explicit, durable transaction problem rather than silent overwrite.
9. **Invariant 9 — Synchronous Interaction Authority:**
   Platform-required synchronous decisions (browser `preventDefault()` on shortcuts, Escape layer unwinding, focus/gesture arbitration, spring-loaded holds) must execute against authoritative synchronous interaction state—never racing an asynchronous background queue.
10. **Invariant 10 — Zero Split-Brain During Phased Migration:**
    During incremental Web migration, selection, active document, mode, and camera must have **one** authoritative owner inside the same state transition—never two competing stores or intermediate-state reentrant dispatches.
11. **Invariant 11 — Measurable Gates & Preserved Architectural Walls:**
    Responsiveness claims must be backed by measurable acceptance gates (e.g., `< 1ms` p99 synchronous transition overhead, `16.67ms` @ 60Hz / `8.33ms` @ 120Hz frame budgets, zero unrelated layer/inspector invalidations on camera ticks, bounded surface retention under doc-switch stress) while strictly preserving `scripts/check-walls.mjs`.
