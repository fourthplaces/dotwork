# Paperclip Multi-Target DSL & Compiler Plan (v2)

> **Goal:** Use Paperclip's explicit, zero-cascade visual composition language (`.pc`) as a shared compiler frontend and tooling substrate targeting **HTML/CSS (Benchmark #1)**, **Dotwork Shader Skins (`dotwork.skin/v1`)**, and **Brushwork Particle Books (`BookDocument` + `libs/particle-shapes`)** — with **zero runtime cost** on consumer players (`@dotwork/player`, Apple Metal, Android) and **honest target-native lowerers**.
>
> **Architecture evolved from:**
> - Deep study of [`paperclip-ui/paperclip`](https://github.com/paperclip-ui/paperclip) (`pc/parser.rs`, `css/parser.rs`, `ast_serialize`, `ast_mutate`, `web-renderer`).
> - Independent Codex (`gpt-5.6-sol`) architectural review against [skin/mod.rs](../libs/rust/dotwork-schema/src/skin/mod.rs), [book.rs](../libs/rust/dotwork-schema/src/book.rs), and [skin-dsl-and-springs.md](skin-dsl-and-springs.md).
> - Grounded Brushwork audit of `libs/particle-shapes/src/{said.js, described.js, flows.js, river-kinds.js, drawn-line.js}`.

---

## 1. Core Design Philosophy (Locked Invariants)

1. **Explicit, Zero-Cascade Styling (Paperclip's Defining Fix):**
   - Paperclip deliberately **breaks the CSS cascade** — no global stylesheets, no arbitrary descendant selectors, no specificity wars, no `!important`, no accidental cross-component bleed.
   - Every node's properties come **100% explicitly** from: its own `style`, explicit `extends` mixins in declared order, explicit component-scoped `variant` combos, and explicit ancestor `override a.b.c`.
   - Because HTML/CSS in Paperclip is explicit and local, the exact same composition algebra maps cleanly to WGSL Shader Skins and Brushwork without fighting global inheritance.
2. **HTML & CSS Is Benchmark #1:**
   - Every core language construct (`token`, `prop`, `style extends`, `variant`, `transition`, `blend`, `slot`/`insert`, `override`) MUST work cleanly and idiomatically for HTML & modern CSS (shorthands, `calc(...)`, `:hover`, `@media`, CSS Grid `[line-name]`, CSS `linear(...)` springs, `@starting-style`, `animation-timeline: scroll()`).
3. **Shared Frontend, Honest Target Lowerers (No Lossy Universal Runtime Tree):**
   - Do **not** flatten HTML/CSS, Shader DAGs, and Brushwork Books into one lossy `VirtNode` tree.
   - Instead, share **Lossless CST → Typed Semantic HIR → Source Maps & Symbol Resolution**, then lower into each target's honest native IR:
     - `dotwork-pc-css` → DOM IR + Explicit Scoped CSS Rule IR (and one-way React/Vite codegen).
     - `dotwork-pc-skin` → `dotwork.skin/v1` (typed state-machine layers + explicit pass DAG → `.dotwork`).
     - `dotwork-pc-book` → `BookDocument` (normalized cast + forms + flows + drawn arrows + scenes/holds + `Enter/Change/Exit`).
4. **Lossless Source Truth (CST + Incremental Invalidation):**
   - `.pc` source text is durable and git-diffable; in memory, a lossless CST preserves comments and formatting byte-for-byte while tolerating incomplete syntax during typing.
   - Studio edits apply localized CST edits with incremental dependency invalidation (with O(1) hot uniform writes once a compiled binding table exists).
   - Code generation (React/Vite `.tsx` + `.css`, or typed `DotworkPlayer` wrappers for React/Swift/Kotlin) is strictly **one-way output**.
5. **Honest `docco` Comment Boundary (Zero Designer Leakage):**
   - Classify annotations cleanly into three buckets:
     - **Pure editor metadata (`docco` comments ONLY):** `@frame(x, y, width, height)`, `@group("Flow")`, `@label("Flow angle")`, `@hidden(true)`. Stripping them never changes runtime output.
     - **Authoring behavior (explicitly documented):** `@sweet(...)` (governs Studio Roll/Sweep sampling bounds; inert to player playback, preserved in authoring manifests).
     - **Runtime & compiler semantics (language body ONLY):** `prop` types, defaults, bounds (`min`/`max`/`step`/`wrap`/`options`), semantic `role`, pipeline `cost`, passes, flows, arrows, transitions, blends.
6. **Strict Runtime Wall (Wall 15 Preserved):**
   - All Paperclip parsing, semantic analysis, and lowering happen strictly at the **authoring & compile layer**. `dotwork-core` and consumer players (`@dotwork/player`, Apple Metal, Android) never import Paperclip and stay 0 KB heavier.

---

## 2. Compiler & Crate Architecture

```mermaid
flowchart TB
    PC[".pc files + target pragma<br/>(Lossless source files or inside .dotproj ZIP)"]
    SYN["dotwork-pc-syntax<br/>Lossless CST · Parser · Formatter · Localized Source Edits"]
    SEM["dotwork-pc-semantic<br/>Multi-file Graph · Imports · Tokens · Style Mixins · Typed Props<br/>Exclusive & Boolean Variants · Source Maps · Constant Eval"]

    CSS["dotwork-pc-css<br/>DOM IR + Explicit Scoped CSS Rules<br/>Live DOM Patcher + React/Vite One-Way Codegen"]
    SKIN["dotwork-pc-skin<br/>Typed State Machine + Explicit Pass DAG<br/>Lowers -> dotwork.skin/v1 -> .dotwork + Typed Player Wrappers"]
    BOOK["dotwork-pc-book<br/>Cast + Forms + 3D Shapes + Flows + Arrows + Scenes<br/>Lowers -> BookDocument -> Brushwork Host & .dotwork"]

    STUDIO["dotwork-server + Dotwork Studio<br/>Infinite Canvas · ToolsLayer · Inspector · Awareness · MCP · Unified Export"]

    PC --> SYN --> SEM
    SEM --> CSS
    SEM --> SKIN
    SEM --> BOOK
    CSS --> STUDIO
    SKIN --> STUDIO
    BOOK --> STUDIO
```

### Clean Crate Boundaries (Zero Bloat in `dotwork-schema` or `dotwork-core`)
- `dotwork-pc-syntax` — lossless CST, parser, formatter, localized edits (allows `_` in keywords alongside `-`, `a-z`, `0-9`).
- `dotwork-pc-semantic` — dependency graph, symbols, imports, typed `prop`s, exclusive/boolean `variant`s, source provenance (`source_id`, `instance_id`).
- `dotwork-pc-css`, `dotwork-pc-skin`, `dotwork-pc-book` — honest target-specific validators & lowerers.
- `dotwork-schema` — stays purely concrete JSON/bundle schemas (`Skin`, `BookDocument`, `.dotwork`).
- `dotwork-core` — stays pure, zero-I/O, tiny WASM/Metal/Android runtime kernel.

### Separate Identity Domains (Never Conflated)
- `source_id` — stable AST/CST node provenance (for Studio selection, diagnostics, Awareness, MCP edits).
- `instance_id` — one evaluated component expansion instance (for deep `override` targeting).
- `key` — sibling reconciliation key in DOM/list diffing.
- **Domain IDs** — `entity_id` (cast-global in Brushwork), `pass_id` (graph-global in Skin), `scene_id`, `layer_id`.

---

## 3. Core Language Extensions (Minimal, Explicit, Target-Agnostic)

Only **5 clean additions** to Paperclip's core language, with zero engine hacks:

1. **Optional Top-of-File Target Pragma (`target <id>`):**
   - `target html` (default for component files without a pragma — 100% backwards-compatible).
   - `target dotwork/skin` / `target dotwork/brushwork`.
   - Pure `token`/`style`/`trigger` files (no renderable components) are **untargeted (`any`)** and importable by every engine simultaneously.
2. **Typed Component Inputs (`prop`):**
   - `prop flow: number = 31deg { min: -90deg; max: 90deg; step: 1deg }`
   - Formally distinct from static `token`s, intrinsic element attrs, and `style` declarations. Dimensioned values (`31deg`, `10px`, `1.6s`) type-check compatible units at lowering time.
3. **Mutually Exclusive Variant Groups + Boolean Variants:**
   - **Exclusive state group (maps 1:1 to Dotwork `Layer` & UI enums):**
     ```text
     variant water = calm | stirred          // exactly one active; `calm` is initial
     variant size  = sm | md | lg            // eliminates impossible `sm + lg` states in HTML/React!
     ```
   - **Independent boolean variant (existing Paperclip):**
     ```text
     variant hover trigger { ":hover", ".hover" }
     ```
4. **Directional `transition` & Continuous Scrubbed `blend`:**
   - `Enter / Change / Exit` cascades need **zero new syntax** — they live directly in `style` + `extends` + `override` (`enter:`, `change:`, `exit:`).
   - Directional edges: `transition calm -> stirred on tap { motion: spring(2.4s, bounce: 0) }` (with `<->` and `*` wildcards).
   - Continuous scrubbed drivers: `blend scroll { 0.0: calm; 0.7: stirred }` (compiles to `BlendSpec` in Dotwork, `animation-timeline: scroll()` in CSS).
5. **Typed Constant Values Alongside Preserved CSS Declarations:**
   - Unified typed value expressions (`Number`, `Measurement`, `HexColor`, `Bool`, `Str`, `Reference`, `FunctionCall`, `List [a, b]`, `Map { k: v }`) work in `token`, `prop`, and `Element(...)` args.
   - Inside `style { ... }`, CSS's ordered declaration list, bare `SpacedList`, `CommaList`, and Grid `[line-name]` stay 100% intact.

---

## 4. Authentic Brushwork Example (`target dotwork/brushwork`)

Grounded directly in the real Brushwork engine primitives inside `libs/particle-shapes/src/` (`described.js`, `flows.js`, `drawn-line.js`, `river-kinds.js`, `said.js`):
- **3D Described Shapes & Depth Bodies:** `ball`, `earth`, `ring`, `torus knot`, `double helix`, `galaxy`, `whirlwind`, `atom`, `flock`, `shell`, `maple`, parametric `curve` / `surface`, plus 3D `body` (`hill`, `disc`, `ball`) and `solid: true`.
- **Spatial Flows (`flows.js`):** `orbit`, `torus`, `wander`, `wave`, `twist`, `pulse`, `swell` (Gerstner deep water), `curl`.
- **Drawn Particle Flow Paths (`drawn-line.js`):** `arrows` with drawn `path: [[x, y], ...]` or `swirl`, `speed`, `reach`, `run`, `vary`, `strung`, `returns`, `duration`, plus `runs` and `stroke`.
- **Articulated Bodies (`said.js`):** `spin`, `swing` with `part`, `hinge`, `power`, `rides`, `heavy`, `answers`, and skeletal `joints`.
- **Named Page-Turn Manners (`river-kinds.js`):** `river` (`middle`, `wander`, `wind`, `two`, `three`, `swirl`, `loops`, `own`, `owns`, `straight`, `burst`, `whirl`), `carried(lifts, settles)`, `air(stirs, eddies, turns)`, `drift`, `keeps`, `onward`.

```text
target dotwork/brushwork

import "./themes/starry-night.pc" as theme

/* ── 1. Reusable Palette, Brush, & Page-Turn Manner Mixins (Explicit, Zero Cascade) ── */
public token book_budget 48000

public style starry_turn {
  duration: 4.8s
  river: "swirl"
  keeps: 0.82
  drift: 0.16
  ease: carried(lifts: 0.35, settles: 0.65)
  air: { stirs: 0.4, eddies: 3, turns: 12s }
}

public style gentle_fade {
  enter: fade(duration: 1.4s, delay: 0.3s)
  exit: wind(still, duration: 1.8s)
}

/* ── 2. Reusable 3D Planet / Sphere Entity (`described.js`: earth / ball + solid + spin) ── */
public component PlanetSphere {
  prop radius: number = 0.8 { min: 0.2; max: 1.4 }
  prop spin_secs: number = 36s { min: 4s; max: 120s }

  variant form = orb | globe

  render Entity root(dots: 8000, solid: true) {
    style {
      body: ball
      stroke: 0.25
      spin: spin(duration: var(spin_secs), axis: [0.18, 1, 0])
    }
    style variant orb {
      painting: shape("ball", size: var(radius), bands: 6, colours: var(theme.night))
      flows: [pulse(far: 0.04, duration: 8s, waves: 1)]
    }
    style variant globe {
      painting: shape("earth", colours: var(theme.earth_tones))
    }
  }
}

/* ── 3. Reusable Galaxy + Torus-Knot Flow Entity (`flows.js`: orbit + torus) ── */
public component SpiralGalaxy {
  prop inner_speed: number = 3.2 { min: 1; max: 8 }

  render Entity root(dots: 10000) {
    style {
      body: disc(size: 0.9, thick: 0.14)
      painting: shape("galaxy", colours: var(theme.starlight))
      flows: [
        orbit(duration: 28s, inner: var(inner_speed)),
        wander(far: 0.03, duration: 11s, grain: 2, loose: 0.25)
      ]
    }
  }
}

/* ── 4. Articulated Winged Entity With Multi-Form States (`Her`: perched / gliding) ── */
public component Her {
  variant form = perched | gliding | skimming

  render Entity root(dots: 3200, varies: 0.2) {
    style variant perched {
      painting: "./paintings/her-perched.png"
      still: true
    }
    style variant gliding {
      painting: "./paintings/her-gliding.png"
      swing: [
        swing(part: "left_wing", about: [-0.08, 0.02], angle: 28deg, duration: 2.2s, power: 0.4,
          joints: [{ about: [-0.26, 0.01], angle: 18deg, late: 0.15, soft: 0.12 }]),
        swing(part: "right_wing", about: [0.08, 0.02], angle: -28deg, duration: 2.2s, power: 0.4,
          joints: [{ about: [0.26, 0.01], angle: -18deg, late: 0.15, soft: 0.12 }])
      ]
    }
    style variant skimming {
      painting: "./paintings/her-gliding.png"
      // Follows drawn curve across the waves!
      arrows: [
        arrow(
          path: [[-0.45, 0.12], [-0.1, -0.08], [0.25, 0.06], [0.48, -0.04]],
          speed: 0.18, vary: 0.25, strung: 0.35
        )
      ]
    }
  }
}

/* ── 5. Ocean Waves (`swell` Gerstner trains) + Doodled Swirl Path + Riding Boat ── */
public component DeepSea {
  render Entity root(dots: 9000) {
    style {
      painting: "./paintings/waves.png"
      flows: [swell(far: 0.07, duration: 6.4s, waves: 2.5)]
      // Drawn swirly arrow guides surface foam particles along a doodled path
      arrows: [
        arrow(swirl: { at: [0.15, 0.05], size: 0.28, turns: 1.5, inward: false },
          speed: 0.14, reach: 0.32, vary: 0.3, returns: true, duration: 5s)
      ]
    }
  }
}

public component Boat {
  render Entity root(dots: 3500) {
    style extends gentle_fade {
      painting: "./paintings/boat.png"
      // Rocks & lifts in step with DeepSea's Gerstner `swell`
      swing: swing(rides: 0.06, heavy: 0.4, sits: 0.25)
    }
  }
}

/* ── 6. Multi-Scene Book (Normalized Cast + Holds + Scene Inheritance) ── */
public component VoyageBook {
  render Book root(budget: var(book_budget), even_dots: true) {
    style extends starry_turn

    /** @frame(x: 0, y: 0, width: 1080, height: 1080) */
    Scene harbor {
      Backplate sky(depth: 0.05, color: var(theme.obsidian), drift: [0.01, 0])
      PlanetSphere moon(id: "moon", at: [0.28, -0.26], size: 0.32) {
        override root { style variant orb }
      }
      DeepSea sea(id: "sea", at: [0, 0.24], size: 1.1)
      Boat boat(id: "boat", at: [-0.14, 0.18], size: 0.34)
      Her her(id: "her", at: [-0.16, 0.02], size: 0.18) {
        override root { style variant perched }
      }
    }

    /** @frame(x: 1160, y: 0, width: 1080, height: 1080) */
    Scene open_sea extends harbor {
      style {
        river: "windings"
        duration: 4.2s
      }
      // Explicit entity IDs (`moon`, `boat`, `her`) -> normalized cast `Change` morph!
      PlanetSphere moon(id: "moon", at: [0.18, -0.30], size: 0.42) {
        override root { style variant globe }
      }
      Boat boat(id: "boat", at: [0.08, 0.20], size: 0.38)
      Her her(id: "her", at: [0.22, -0.06], size: 0.22) {
        override root { style variant gliding }
      }
    }

    /** @frame(x: 2320, y: 0, width: 1080, height: 1080) */
    Scene cosmos {
      style {
        river: "whirl"
        duration: 5.2s
      }
      // `sea` absent -> Exit; `galaxy` new -> Enter; `boat` & `her` stay -> Change!
      SpiralGalaxy galaxy(id: "galaxy", at: [0, -0.04], size: 0.92)
      Boat boat(id: "boat", at: [0, 0.22], size: 0.30)
      Her her(id: "her", at: [0.02, 0.08], size: 0.16) {
        override root { style variant skimming }
      }
    }
  }
}
```

---

## 5. Extensibility: Dual-Projection Patching, Custom Renderers, Cross-Target Imports & Multiplayer / MCP

### 5.1 Backend Dual-Projection Patching
Every mutation — Studio slider drag, Inspector edit, Claude/Codex MCP tool call, built-in Chat, or external `.pc` file save — enters **one authoritative loop** in `dotwork-server`:
1. Apply localized CST edit → incremental HIR invalidation.
2. Emit **one target-typed delta** simultaneously to:
   - **The Rendering Engine** (60 fps hot uniform write, live DOM patch, or Brushwork hold update — zero full reload).
   - **The Studio Editor** (updated layer tree, Inspector values, bounding rects, Collaborator Awareness).

### 5.2 Vibe-Coded Custom Renderers (`RendererPlugin` Contract)
Any custom rendering engine (Three.js, WebGL, Canvas2D, audio-reactive sketches, Brushwork) plugs directly into Dotwork Studio and Paperclip with just two small pieces:
1. **`RendererSchema` (declarative):** Supported element tags, `prop` / `style` knob specs (types, defaults, bounds, choices), and supported triggers/drivers.
2. **Thin Runtime Adapter:** `mount(container, state)`, `patch(delta)`, optional `measureBounds()`, and optional `captureFrame()` (defaulting to `<canvas>.toBlob`).

Once registered, a vibe-coded renderer inherits `.pc` composability (`theme.pc`, `style extends`, `variant`, `override`), the full Studio Inspector + States + Transition UI, Collaborator Awareness, Chat/MCP visual eyes, and the unified non-blocking Export pipeline (MOV, looping GIF, PNG, Portable HTML, SVG Glyph) automatically.

### 5.3 Cross-Target Component Imports (Black-Box Surface Boundary)
Targets never mix raw internal primitives in one tree, **but any `public component` from Target B (`dotwork/skin`, `dotwork/brushwork`, or a custom renderer) can be imported and mounted as a typed rectangular surface inside Target A (`target html` / React)**:
- Across the boundary, the host target only sees the imported component's public `prop`s, public `variant`s/scenes, and an outer layout box — preserving honest, independent target lowerers with zero leakage.
- Shared untargeted `tokens.pc` themes flow seamlessly across HTML, Shaders, and Brushwork on the exact same canvas and in generated React/Vite output.

### 5.4 Collaborative Editing & MCP Co-Working (Figma-Style Authoritative Ops vs. CRDTs)
Diff/patch does **not** automatically equal a peer-to-peer offline CRDT — and for `dotwork-server`, **Figma-style server-authoritative property ops** are actually cleaner, simpler, and a direct match for the architecture we already have:
- **3 lightweight invariants for "flip-of-a-switch" multiplayer + MCP co-editing:**
  1. **Granular property-level ops** keyed by `(node_id, property_key)` (never whole-file overwrites) — concurrent edits on different knobs commute cleanly without conflicts.
  2. **Stable node IDs + fractional/keyed child ordering** (no fragile numeric array indices) — keeps future local-first CRDT backing (Loro / Yjs / Automerge) straightforward if ever needed.
  3. **Per-participant undo stacks** + **server-enforced `lockedParams`** — `⌘Z` undoes only *your* edits, and MCP agents can never mutate user-locked knobs.
- **Total Human ↔ MCP symmetry:** Humans, remote collaborators, built-in Chat, and external MCP servers are all first-class `Participant`s on the same `AwarenessState` + `ast_mutate` op stream — discovering knobs straight from `RendererSchema` + `.pc` `prop`s and staging non-destructive variations through `StagingSet`.

---

## 6. Phased Implementation Roadmap (Lean & Honest Scope)

1. **Phase 1 — Minimal Shared Frontend + First Honest Lowerings:**
   - Build `dotwork-pc-syntax` (lossless CST, `_` in keywords, `target` pragma, typed `prop`, exclusive `variant group = a | b`, preserved CSS declaration AST) + `dotwork-pc-semantic` (imports, symbols, tokens, `style extends`, source maps).
   - Build CSS acceptance corpus first (zero regressions on Paperclip's explicit HTML/CSS benchmark).
   - Prove three minimal lowerings end-to-end:
     - `dotwork-pc-css`: existing Paperclip explicit HTML/CSS + live DOM patcher + `getFrameRects`.
     - `dotwork-pc-skin`: single-pass `Currents.pc` + shared `theme.pc` → `dotwork.skin/v1` → `.dotwork`.
     - `dotwork-pc-book`: `TwinOrbs.pc` / `VoyageBook.pc` → `BookDocument` with explicit `id:` cast normalization.
2. **Phase 2 — State Machines, Multi-Pass Skin DAGs, & Brushwork Flows/Arrows:**
   - Add `transition` and `blend` syntax once the exclusive-layer state model is verified.
   - Add explicit typed pass-port DAG wiring in `dotwork-pc-skin` (`prepare → bake → live`, `feedback: true`, sub-skin bindings).
   - Complete `dotwork-pc-book` lowering for `flows`, `arrows`, `swing`/`joints`, `body`, and `Scene extends`.
3. **Phase 3 — Studio Live Editing, Collaborator Awareness, & One-Way Codegen:**
   - Wire Studio Inspector, States dropdown, Collapsible Transition, and MCP/Chat mutations as localized CST edits with incremental invalidation (preserving comments and formatting).
   - One-way codegen: React/Vite (`.tsx` + `.css`) for `target html`, and typed `DotworkPlayer` wrappers (React, Swift, Kotlin) for `target dotwork/skin` and `target dotwork/brushwork`.

---

## 7. Open Decision Before Phase 1 Coding

1. **Crate home:** Start fresh with lean, dependency-light `libs/rust/dotwork-pc-*` crates inside Dotwork (no Protobuf/Lerna overhead, tailored to share `dotwork-server` + WASM cleanly), **or** fork/evolve `paperclip-ui/paperclip` as an external Cargo dependency?
