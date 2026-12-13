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

## 4. High-Leverage Missing Features (Evaluated Through This Lens)

Auditing Dotwork Studio today against the **Direct + Dial** standard reveals **9 missing universal capabilities** that unlock the biggest UX leap across Lottie and every other engine:

### Tier 1 — Immediate High-Impact Unlocks (Makes Every Engine Feel 10× Slicker)

1. **Tasteful, Contextual Lego Inspector (`schemaKit` Groups, `when`, 2-Up Rows, Token Preservation)**
   - *Gap today:* Custom engines emit flat lists of 15–20 controls (showing irrelevant fields like `Corner Radius` on a Heart), and picking a Project Color token swatch flattens to raw hex instead of `var(theme.hot2)`.
   - *Fix:* Add declarative `group`, `rowGroup`, `prefix`, `when`, `advanced`, `angle`, and `segmented` support to `schema.json` + `schemaKit.ts`, and preserve `var(...)` token refs on swatch selection.
2. **Point-at-Any-Layer Selection on Imported Assets (Virtual Sub-Layers + Lazy Promote)**
   - *Gap today:* Dropping an external `.json` / `.lottie` (or SVG/3D) file renders it, but its internal layers aren't individually clickable in Studio's canvas or Left Panel unless manually declared in `.pc`.
   - *Fix:* Add a generic `sceneLayersUpdated` `RendererFact` so asset-backed engines expose clickable virtual child layers with canvas bounds. Selecting one feeds its exact identity/geometry/colors into AI `focus` (*"turn this layer into a rocket ship"*); editing or AI-replacing it auto-promotes just that layer into a clean, undoable `.pc` override or replacement.
3. **Inline Selection Prompt Bar ("Cmd+K on What You Clicked")**
   - *Gap today:* Prompting AI requires shifting eyes and focus to the right chat sidebar.
   - *Fix:* When a layer/node is selected (or after drawing a doodle/pin), offer a sleek floating one-line prompt pill right beside the selection (*"Turn this into a rocket ship"*, *"Make it bouncier"*, *"Use midnight palette"*) that dispatches directly into the existing Designer turn pipeline with the selected entity + doodle attached.
4. **Universal Direct File Drop onto Canvas**
   - *Gap today:* Studio's top-level canvas drop only intercepts `.dotwork` archives; dropping `.json`/`.lottie` only works inside custom SPAs.
   - *Fix:* Forward dropped local files to the active engine's `dropActions` / `onDropAction` (editable assets load live; images/GIFs/videos attach as AI style/motion references).

### Tier 2 — The AI-First Edge (Replaces Legacy Editor Chrome)

5. **Universal Side-by-Side Live Variations ("Try 3 Directions")**
   - *Gap today:* Variation staging exists in Brushwork/chat, not universally across custom engines.
   - *Fix:* When asking AI to explore a look or motion (*"give me 3 ways this rocket could launch"*), render 2–4 live, animated mini-surfaces side-by-side so you judge by eye and click the winner — the AI-native replacement for keyframe graph tweaking.
6. **Layer / Token Guardrails ("Lock What You Love")**
   - *Gap today:* When iterating with AI, there is no explicit one-click "freeze this layer / keep these tokens" signal preventing unintended drift.
   - *Fix:* First-class Lock toggles on Left Panel layers & Inspector controls that flow straight into the AI `focus` brief and reconciler constraints.
7. **Floating State / Marker / Variant Playtest Pills**
   - *Gap today:* Variants and Lottie markers live buried in dropdowns/sidebars.
   - *Fix:* For any engine exposing variants, markers, or cues, show a minimal floating pill strip on the stage (`idle` · `launch` · `orbit` or `default` · `hover` · `error`) so you can click between states and *feel* transitions instantly with zero timeline chrome.
8. **Engine-Aware `Code` & One-Click Export Drawer (Zero Dead Ends)**
   - *Gap today:* Opening `Code` on a non-HTML custom engine (`.pc` targeting `custom/lottie`) hits `/pc/compile?target=react` and returns HTTP `400`.
   - *Fix:* Let any engine declare export formats (e.g. `.json` Bodymovin, `.lottie` ZIP, `<Mount>` embed snippet) and a clean code preview so `Code` and `Export` always deliver the real production artifact.
9. **Hold-to-Compare Before/After Diff on AI Edits**
   - *Gap today:* Reviewing an AI edit requires undoing/redoing manually.
   - *Fix:* A lightweight **Compare (Before / After)** button or hotkey right after an AI turn finishes so you can blink-compare the previous checkpoint vs. the live result in half a second.

---

## 5. Brushwork Scenes and Names

Each scene holds its own independent instances. A name is unique within its scene. When two scenes use the same name, such as `her`, Brushwork treats them as one subject for the transition between those scenes. Nothing else follows from a shared name.

A shared definition such as `Gull` says what a subject looks like. It does not make two subjects the same. `her` and `mate` both use `Gull` and stay separate. Brushwork never matches by component or display label. Existing books may still give an explicit `id`, and that wins when present.

There is no new grammar, singleton, registry or global state. A game that wants a subject to remember things across scenes keeps that state in its own host logic.

In the designer, selecting and editing affects one appearance in one scene by default. Editing the shared component is a separate action. **All appearances** is an opt-in demo control. Copying an instance to another scene should keep its name when that name is free there. Duplicating within a scene gives the copy a fresh name.

See [Brushwork architecture](brushwork-architecture.md) for identity, selection and the consolidation plan. The [Paperclip and Brushwork ownership](brushwork-architecture.md#paperclip-and-brushwork-ownership) decision assigns authoring, lowering, evaluation and live state to one owner each.

---

## Related Plans

- [lottie-designer-and-universal-motion-plan.md](lottie-designer-and-universal-motion-plan.md) — Concrete 3-wave execution plan applying this blueprint to `custom/lottie` and universal Studio primitives.
- [agentic-canvas-capabilities-homework.md](agentic-canvas-capabilities-homework.md) — Expressive canvas doodles, motion arrows, and agentic pipelines.
- [multi-target-preview-architecture.md](multi-target-preview-architecture.md) — Unified Compiled-Canvas `Surface::Web` & cross-target architecture.
