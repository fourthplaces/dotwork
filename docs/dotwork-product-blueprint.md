# Dotwork Product Blueprint — What It Is, What It Isn't, and Where the Edge Lives

> **North Star:** Dotwork is the tasteful middle ground between pure text-prompt vibe-coding and bloated legacy design editors — an **AI-directed, code-backed visual studio** where humans **point, direct, judge, and dial the last 15% of taste**, while AI handles the intricate craft.

---

## 1. What Dotwork IS

- **A multi-engine visual direction studio backed by real code (`.pc`):** One clean, target-agnostic declarative language + shared design tokens (`var(...)`) + algebraic AST mutations powering UI (`html`, `swiftui`, `compose`), motion (`custom/lottie`, future Rive), GPU art (`dotwork/skin`, `portable-gpu`, `dotwork/brushwork`), and interactive canvases (`custom/*`).
- **Spatial AI directing ("Point & Direct"):** You don't describe UI coordinates or animation layers in vague paragraphs. You click a layer, circle an area with a rough doodle, sketch a directional motion arrow, drop a pin, or drop a reference file, and tell AI what you want (*"turn this layer into a rocket ship"*, *"make the entrance snappier"*, *"recolor to midnight tokens"*).
- **Curated, high-leverage tactile knobs ("Dial the Last 15%"):** Direct manipulation on canvas (move, resize, rotate) + a tight, contextual Lego Inspector for the few knobs humans genuinely love tuning by hand (palette/tokens, spacing, typography, scale, speed, progress scrub, motion feel, variants).
- **Real, portable production artifacts:** Everything compiles cleanly to real host code and portable assets — React/CSS, SwiftUI 6, Jetpack Compose, standard Bodymovin `.json`/`.lottie`, Metal/WebGPU `.dotwork` bundles — with zero lock-in and full cross-target `<Mount>` composability.
- **Extensible by design:** Any new visual medium (Lottie, Rive, Three.js, charts, maps, games) drops in as a self-contained `engines/<name>/` extension with zero bleed into Rust or Studio core.

---

## 2. What Dotwork IS NOT

- **Not a 1:1 browser clone of After Effects, Figma, Illustrator, or Blender.**
- **No linear keyframe timelines, dopesheets, or curve graph editors.** Scrubbing a progress dial, jumping between named states/markers, and watching a Motion Filmstrip are great; hand-dragging 400 keyframe diamonds is not.
- **No 50-tool manual vector-sculpting suite or walls of 30+ raw engine dials.** Low-level path sculpting, multi-track keyframe curves, and boilerplate shader math are things AI already does faster and cleaner than manual clicking.
- **Not a blind chat box.** Pure text-only vibe coding breaks down when you want to point at *one specific layer*, protect everything else from being overwritten, nudge alignment by 6px, swap a design token, or compare three motion directions side-by-side.

---

## 3. Where the Edge Lives — The "Direct + Dial" Litmus Test

Before adding any Studio UI control, panel, or capability, test it against this rule:

| Question | If YES → | If NO → |
|---|---|---|
| Does it help a human **point with spatial precision**, **direct AI faster**, **feel/judge live results**, or **dial the last 15% of taste**? | Belongs in Dotwork | Keep it out of the UI |
| Does it generalize cleanly across **multiple engines** (HTML, Lottie, Brushwork, Shaders, 3D, Native)? | Bake into core Studio / `stage-protocol` / `schemaKit` (zero target branching) | Keep inside `engines/<name>/` via `schema.json`, `canvasTools`, `dropActions`, or `exportFormats` |
| Is it tedious low-level micro-authoring that AI already executes better in code? | Let AI author it in `.pc` / engine code — do **not** build legacy editor chrome for it | — |

---

## 4. High-Leverage Direct + Dial Capabilities (Shipped vs. Remaining Horizon)

Auditing Dotwork Studio against the **Direct + Dial** standard tracks 9 universal capabilities across Lottie and every custom engine:

### Tier 1 — Immediate High-Impact Unlocks

1. **Tasteful, Contextual Lego Inspector (`schemaKit` Groups, `when`, 2-Up Rows, Token Preservation)** — **`SHIPPED`**
   - Declarative `group`, `rowGroup`, `prefix`, `angle`, `segmented`, and token-reference preservation are implemented in `libs/code-runtime/src/schemaKit.ts` and verified in `libs/code-runtime/test/lottieEngine.test.ts`.
2. **Point-at-Any-Layer Selection on Imported Assets (Virtual Sub-Layers + Lazy Promote)** — **`SHIPPED` (engine contract)**
   - Virtual sub-layer identity and promotion are implemented and tested in `libs/code-runtime/test/lottieEngine.test.ts` and `examples/paperclip/engines/lottie/engine.ts`.
3. **Inline Selection Prompt Bar ("Cmd+J on What You Clicked")** — **`SHIPPED`**
   - Implemented in both `@dotwork/live-bar` and the Studio canvas (`InlineSelectionPromptView`, `inlineSelectionPrompt.machine`, `inlinePromptAnchor.ts`, `inlineSelectionPromptBinder.ts`) — target-agnostic floating pill & inline composer anchored beside any selected bounding box across all engines, respecting floating sidebar safe insets and routing `Cmd+J` directly into the inline composer when a layer is selected.
4. **Universal Direct File Drop onto Canvas** — **`SHIPPED`**
   - Top-level canvas drop forwards files to the active engine's `dropActions` (`libs/studio/src/mountStudioApp.ts`, `libs/code-runtime/src/defineWebEngine.ts`).

### Tier 2 — The AI-First Edge

5. **Universal Side-by-Side Live Variations ("Try 3 Directions")** — **`SHIPPED`**
   - Universal Paperclip Metal side-by-side variations gallery (`VariationsGalleryView`, `variationsGallery.machine` with state-scoped `after 450ms` polling, `variationsGallery.pcm`/`.rail`, `variationsCatalog.ts`, `createVariationsGalleryController`) triggered from Top Bar `stage-variations-btn` or `⇧⌘V` (`view.try_variations`). Bridges both the Universal Exploration Engine (`POST /explorations/start` across `html`, `dotwork/brushwork`, and `SchemaAgent` custom engines, with 2–4 count selector, direction steering input, Retina 2× PNG preview tiles, Favorite stars, `Keep layout` / `Keep visual style` checkpoint branching, non-destructive live canvas preview, per-slot retry, and atomic `promoteExplorationCandidate` with 1× Undo) and staged AI `VariationProposal` sets in one unified grid.
6. **Layer / Token Guardrails ("Lock What You Love")** — **`SHIPPED`**
   - Server `FieldLock` enforcement (`lock.set` / `lock.clear` + Blast-Radius `lockedConflicts`) is wired end-to-end to one-click Studio Layer locks (Left Sidebar `LsLayerRow`, Right Panel Properties `pc-node-lock-btn`, Canvas right-click context menu) and Page Overview Palette Token swatch locks (`PcpSwatchDot`), backed by canonical `FieldPath` resolution (`libs/studio/src/domains/session/fieldLocks.ts`), live WS `lock_changed` sync, and `StudioFocus.lockedFields` AI observability.
7. **Floating State / Marker / Variant Playtest Pills** — **`SHIPPED`**
   - `playtest` cues and variants flow through `libs/studio/src/domains/stage/state.ts` and `libs/studio/src/mountStudioApp.ts`.
8. **Engine-Aware `Code` & One-Click Export Drawer (Zero Dead Ends)** — **`SHIPPED`**
   - Universal Paperclip Metal slide-over drawer (`CodeExportDrawerView`, `codeExportDrawer.machine`, `codeExportDrawer.pcm`/`.rail`, `createCodeExportDrawerController`, `exportCatalog.ts`) triggered from Top Bar `stage-code-export-btn` or `⇧⌘E` (`view.code_export`). Composes engine-declared `RenderEnginePlugin.exportFormats` + `host.authoring.exportArtifact` (Lottie JSON / `.lottie`, SVG / TSX, custom engines) alongside live session Paperclip multi-target codegen (`React TSX` with `.pc.tsx`/`.pc.css`/`.pc.d.ts` multi-file switcher, `SwiftUI`, `Compose`, `Tokens CSS`, raw `Paperclip .pc`), `.dotwork` bundle download, offline Scene JSON, and universal `PNG Snapshot` with zero target branching in Studio core.
9. **Compare Before/After Diff on AI Edits** — **`SHIPPED` (Live Bar + Studio canvas)**
   - Disk vs. Draft live compare ships in `@dotwork/live-bar` (verified by `pnpm test:e2e:live-bar`), and Studio canvas ships spring-loaded `Hold \` (`view.compare_before`) + Top Bar `stage-compare-toggle` + floating `canvas-compare-banner` (`canvasCompare.machine` + `createCanvasCompareController`), backed by 0ms in-memory compiled-payload swapping (`payloadHydrator.getComparePair`), cached read-only Server History DAG beat fallback, and non-destructive local branch cursor fallback.

---

## 5. Brushwork Scenes and Names

Each scene holds its own independent instances. A name is unique within its scene. When two scenes use the same name, such as `her`, Brushwork treats them as one subject for the transition between those scenes. Nothing else follows from a shared name.

A shared definition such as `Gull` says what a subject looks like. It does not make two subjects the same. `her` and `mate` both use `Gull` and stay separate. Brushwork never matches by component or display label. Existing books may still give an explicit `id`, and that wins when present.

There is no new grammar, singleton, registry or global state. A game that wants a subject to remember things across scenes keeps that state in its own host logic.

In the designer, selecting and editing affects one appearance in one scene by default. Editing the shared component is a separate action. **All appearances** is an opt-in demo control. Copying an instance to another scene should keep its name when that name is free there. Duplicating within a scene gives the copy a fresh name.

See [Brushwork architecture](brushwork-architecture.md) for identity, selection and the consolidation plan. The [Paperclip and Brushwork ownership](brushwork-architecture.md#paperclip-and-brushwork-ownership) decision assigns authoring, lowering, evaluation and live state to one owner each.

---

## Related Docs

- [brushwork-architecture.md](brushwork-architecture.md) — Brushwork identity, selection, and Paperclip ownership decisions.
- [multiplayer-studio-blueprint.md](multiplayer-studio-blueprint.md) — Multiplayer sessions, reconciler leases, and room architecture.
- [ENGINE_SPEC.md](ENGINE_SPEC.md) — Generated custom engine protocol and schema specification.
