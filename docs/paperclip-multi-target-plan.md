# Paperclip Multi-Target DSL & Universal Canvas Projection Plan

> **Goal:** Adopt Paperclip's platform-agnostic visual composition language (`.pc`) as a unified, human- and AI-friendly authoring format capable of targeting **HTML/CSS**, **Dotwork Shader Skins (`dotwork.skin/v1`)**, **Brushwork painterly books (`BookDocument`)**, and any future rendering engine — with **zero runtime cost** on consumer players (`@dotwork/player`, Apple Metal, Android) and **zero bolted-on glue**.
>
> **Companion Specs:**
> - [skin-dsl-and-springs.md](skin-dsl-and-springs.md) — Canonical `dotwork.skin/v1` IR, 6 orthogonal runtime primitives, and analytic velocity-preserving springs.
> - [dotwork-transitions-and-natural-motion.md](dotwork-transitions-and-natural-motion.md) — Natural motion philosophy and `Enter / Change / Exit` cascades.
> - [export-and-player-api.md](export-and-player-api.md) — Closed `.dotwork` bundle format and unified export pipeline.
> - [unified-engine-and-designers-plan.md](unified-engine-and-designers-plan.md) — Monorepo architecture, mechanical walls, and portable Studio SDK.

---

## 1. Why Paperclip Fits (Architectural Ground Truth)

A deep reading of [`paperclip-ui/paperclip`](https://github.com/paperclip-ui/paperclip) (`libs/parser/src/pc/parser.rs`, `libs/parser/src/css/parser.rs`, `libs/proto/src/ast/*.proto`, `libs/ast_serialize`, and `libs/core/src/proto/ast_mutate`) confirms that Paperclip's core language is **already fundamentally decoupled from HTML and CSS**:

- **Zero hardcoded HTML tags:** Any identifier (`div`, `Stage`, `Pass`, `Her`, `RisoPrint`) parses as a generic `Element { namespace, tag_name, name, parameters, body }`.
- **Zero hardcoded CSS properties:** `libs/parser/src/css/parser.rs` is a generic `name: DeclarationValue` expression parser supporting numbers, arbitrary measurements (`1.6s`, `31deg`, `10px`, `50%`), hex colors, strings, keywords, references, arithmetic, comma/spaced lists, and arbitrary function calls (`var(theme.ink)`, `spring(1.6s, 0)`).
- **Generic trigger algebra:** `Trigger` items are `Str | Bool | Reference` combined with `+` (AND) and multi-line lists (OR). CSS selectors (`:hover`, `@media`) are merely how the HTML/CSS evaluator interprets those strings.
- **Built for bidirectional visual editors & AI:** Every AST node carries deterministic IDs, exact UTF-16 source ranges, multi-file `Graph` resolution, lossless `ast_serialize`, and a platform-agnostic `ast_mutate` library (`set_style_declarations`, `set_style_mixins`, `update_variant`, `set_frame_bounds`, `override`, etc.).

HTML/CSS only enter downstream in `libs/evaluator/src/{css,html}` and `libs/compiler-react`.

---

## 2. The 4-Part System Architecture

```mermaid
flowchart TB
    subgraph L1["1. Paperclip File & AST (Target-Agnostic Authoring)"]
        PC[".pc files + target pragma<br/>import · token · param · style extends · trigger<br/>variant (a + b) · transition · blend · slot/insert · override"]
        AST["Parser · Multi-file Graph · ast_mutate · ast_serialize<br/>Deterministic node IDs · UTF-16 ranges · @frame metadata"]
        PC --> AST
    end

    subgraph L2["2. Universal Evaluator + Structural Differ"]
        EVAL["Evaluates imports, tokens, style extends, active variants (a + b),<br/>slots/inserts, and deep overrides into canonical VirtDocument"]
        DIFF["Keyed VirtDiff (reconciles by Element.name / node id)<br/>Emits minimal VirtPatch: Insert · Update · Remove · Reorder"]
        EVAL --> DIFF
    end

    subgraph L3["3. Pluggable Target Projectors (CanvasProjector)"]
        HTML["3a. HTML / CSS Projector<br/>• Patches live DOM + CSS rules<br/>• Reports DOM rects (getFrameRects)"]
        SKIN["3b. Dotwork Skin Projector<br/>• Lowers to dotwork.skin/v1<br/>• Patches live uniforms (0.3µs)<br/>• Compiles to .dotwork"]
        BRUSH["3c. Brushwork Projector<br/>• Maps VirtDiff -> Enter / Change / Exit<br/>• Patches BookDocument holds & cast<br/>• Reports entity bounds"]
    end

    subgraph L4["4. Dotwork Studio + Collaborator Awareness + AI / MCP + Export"]
        STUDIO["One Infinite Canvas (ToolsLayer, Selectable, Pins)<br/>sourceId + sourceInstanceIds maps any click back to exact .pc AST node<br/>Unified Inspector · States · Transition · Awareness · Chat · MCP · Export"]
    end

    AST --> EVAL
    DIFF --> HTML
    DIFF --> SKIN
    DIFF --> BRUSH
    HTML --> STUDIO
    SKIN --> STUDIO
    BRUSH --> STUDIO
```

### Key Architectural Invariants
1. **HTML & CSS is the benchmark target:**
   - Every core language construct (`token`, `param`, `style extends`, `variant a + b`, `transition`, `blend`, `slot`/`insert`, `override`, `Element.name` identity) MUST work seamlessly and idiomatically for **HTML & modern CSS** (including real CSS shorthands, `calc(...)`, `:hover`, `@media`, CSS Grid `[line-name]`, CSS `linear(...)` springs, `@starting-style`, and `animation-timeline: scroll()`) with zero compromises.
   - If HTML/CSS passes cleanly as Benchmark #1, custom rendering engines (`dotwork/skin`, `dotwork/brushwork`, etc.) fall out naturally as clean peer `CanvasProjector`s on the exact same AST & diffing core.
2. **Zero Designer leakage into the language (strict `docco` comment boundary):**
   - Paperclip syntax carries **runtime & compiler semantics only** — never Designer UI metadata.
   - If you strip every comment from a `.pc` file, the compiled output (HTML/CSS/React, `.dotwork` shader bundle, or Brushwork book) compiles and runs **100% identically**.
   - All Designer/Studio/editor hints live strictly in structured `docco` comments (`/** ... */`), matching Paperclip's existing `@frame(...)` pattern:
     - `@frame(x, y, width, height)` — canvas frame placement
     - `@group("Flow")` / `@label("Flow angle")` — Inspector grouping & display labels
     - `@sweet(15deg, 40deg)` — Studio Roll / Sweep sweet-spot hints
     - `@hidden(true)` — hide internal controls from the Designer Inspector
3. **AST-first live document, `.pc` as the stored file type:**
   - During live editing in `dotwork-server` and Studio, the **Paperclip AST** is the canonical in-memory document — sliders, Inspector edits, States, and MCP/Chat mutations apply directly to the AST via `ast_mutate` (no text re-parsing on every drag, O(1) incremental `VirtDocument` evaluation + `VirtPatch` diffing, clean undo/redo, and stable AST node IDs for Collaborator Awareness).
   - **`.pc` is a first-class stored & portable text format** (`ast_serialize` ↔ `parse`): projects can open `.pc` files directly from disk, store `.pc` sources inside `.dotproj` ZIP archives, and export clean, deterministic, git-diffable `.pc` files anytime.
2. **Strict authoring/compile boundary (Wall 15 preserved):** Paperclip's parser, graph, AST, and evaluator live strictly in the authoring/compile layer (`dotwork-schema` / `dotwork-export` / `dotwork-server` / future `dotwork-pc`). `dotwork-core` and consumer players (`@dotwork/player`, Apple Metal, Android) stay **pure, zero-I/O, and 0 KB heavier**, continuing to execute compiled `.dotwork` bundles.
3. **Universal selection & AI awareness:** Because every projected element carries Paperclip's `sourceId` and `sourceInstanceIds`, clicking an HTML button, a WGSL pass, or a Brushwork entity populates the exact same Collaborator Awareness selection and routes Studio sliders and MCP/Chat edits through the same `ast_mutate` pipeline.
4. **One diffing algorithm serves every engine:**
   - **HTML/CSS:** Incremental live DOM + stylesheet patching without tearing down mounted frames.
   - **Dotwork Shader Skins:** Separates hot uniform updates (`Update` → 0.3 µs UBO write) from cold graph/shader rebuilds (`Insert` / `Remove` of `Pass` nodes).
   - **Brushwork:** Structural diffing between Scene A and Scene B *is* the `Enter / Change / Exit` lifecycle detector.

---

## 3. The 5 Proposed Paperclip Extensions (Friction Audit & Resolutions)

Every extension below is deliberately **target-agnostic** — improving HTML/CSS, SwiftUI, Shader Skins, and Brushwork alike without introducing engine-specific hacks.

### Extension 1 — Typed `param` Declarations (Values vs. Parameter Schemas)
- **Friction:** Paperclip currently infers untyped props from usage and relies on CSS's fixed external property list for `style` blocks. Custom engines (WGSL shaders, Brushwork) define their own runtime parameters requiring `type`, default value, domain bounds (`min`/`max`/`step`/`wrap`/`options`), semantic `role` (for runtime theme forwarding), and pipeline `cost` (`live` | `bake` | `prepare`). HTML components also benefit from typed props.
- **Proposal:** Add a first-class `param` declaration inside components/documents carrying **runtime semantics only**, while all Designer UI hints (`@group`, `@label`, `@sweet`, `@hidden`) stay strictly in `docco` comments:
  ```text
  public component Currents {
    /**
     * Flow angle of the current field.
     * @group("Flow")
     * @sweet(15deg, 40deg)
     */
    param flow: number = 31deg {
      min: -90deg
      max: 90deg
      step: 1deg
    }

    /**
     * @group("Ink")
     * @sweet(var(theme.lavender), var(theme.cyan), var(theme.amber))
     */
    param ink: color = var(theme.lavender) {
      role: ink
    }

    /** @hidden(true) */
    param stir: number = 1 {
      min: 0
      max: 1
      step: 0.01
    }

    // Concise form when no constraints are needed:
    param label: string = "Currents"
  }
  ```

### Extension 2 — Unified Expression Grammar (`SimpleExpression` + `DeclarationValue`)
- **Friction:** In `pc.proto` / `css.proto`, element arguments `Foo(a: ...)` use `SimpleExpression` (`Str | Num | Bool | Reference | Ary` — no `#hex`, no `1.6s` measurements, no `var(...)` / `spring(...)` function calls), while `style` and `token` use `DeclarationValue` (no `[x, y]` lists or `{ k: v }` maps).
- **Proposal:** Unify both into **one `Expr` / `Value` grammar** valid across `token`, `param`, `style`, and `Element(...)` arguments:
  ```text
  Value = Number | Measurement | HexColor | Bool | Str | Keyword
        | Reference | FunctionCall | Arithmetic
        | List ([a, b]) | Map ({ k: v }) | SpacedList | CommaList
  ```
  This simplifies the parser (one value grammar instead of two) and unlocks `Her(at: [0.3, 0.5], tint: var(theme.amber))`, `sweet: [15deg, 40deg]`, and `Button(gap: 12px, color: #fff)` uniformly.
  * **CSS Grid compatibility rule:** Inside `style { ... }`, CSS's bare `SpacedList`, `CommaList`, and bracketed named grid lines (`grid-template-columns: [sidebar] 240px [main] 1fr`) stay 100% intact; typed `[a, b]` value lists work everywhere in `param`, `token`, and `Element(...)` arguments.

### Extension 3 — Stateful `transition`, `Enter / Change / Exit` Cascades, & Continuous `blend`
- **Friction:** Paperclip's `variant a + b` is a stateless boolean algebra (ideal for themes, moods, breakpoints, scenes, and entity forms like `perched` / `gliding`). Motion engines also need phase-scoped cascades, directional edge transitions, and continuous scrubbed drivers.
- **Proposal:**
  1. **`Enter / Change / Exit` needs ZERO new syntax** — it falls directly out of Paperclip's existing `style` + `extends` + `override` cascade:
     ```text
     public style silkyMotion {
       enter: wind(starry, 1.4s)
       change: spring(0.55s, bounce: 0)
       exit: fade(0.8s)
     }

     public component Her {
       render Entity root {
         style extends silkyMotion
       }
     }

     // Scene-level surgical override on a single hold:
     Her her {
       override root {
         style { enter: cut }
       }
     }
     ```
  2. **Directional `transition` block** (beside `variant` inside `component`):
     ```text
     transition calm -> stirred on tap {
       motion: spring(2.4s, bounce: 0)
     }
     transition stirred -> calm on tap {
       motion: spring(1.6s, bounce: 0)
     }
     // Shorthand & wildcards:
     // transition calm <-> stirred on tap { motion: var(smoothSpring) }
     // transition * -> calm on reset { motion: cut }
     ```
  3. **Continuous scrubbed `blend` block** (maps 1:1 to Dotwork `BlendSpec` stops *and* CSS Scroll-Driven Animations):
     ```text
     blend scroll {
       0.0: calm
       0.6: stirred
       1.0: storm
     }
     ```

### Extension 4 — Cross-Scene Entity Identity (Zero New Syntax)
- **Friction:** Brushwork books maintain a persistent cast (`her`, `bird`) across scenes so an entity present in both Scene 1 and Scene 2 morphs smoothly (`Change`) instead of tearing down (`Exit` + `Enter`).
- **Proposal:** Reuse Paperclip's existing **`Element.name`** (`Her her(...)`) as the stable reconciliation key in the Universal Differ:
  - Present only in next tree → **`Enter`**
  - Same `name` (`her`) in prev & next → **`Change`** (diffs `at`, `size`, `palette`, active `variant`, etc.)
  - Present only in prev tree → **`Exit`**
  This works identically for Brushwork cast continuity, HTML keyed DOM patching / `view-transition-name`, and shader pass continuity.

### Extension 5 — Target Pragma, Tokenizer (`_`), & `TargetContract`
- **Friction:** `libs/validate/src/validate.rs` hardcodes HTML/CSS evaluation, `libs/parser/src/css/tokenizer.rs:93` (`is_keyword_part`) omits `_` (breaking `snake_case` shader uniforms like `ink_weight`), and editor tooling/AI assume CSS properties.
- **Proposal:**
  1. **Optional top-of-file target pragma:**
     ```text
     target dotwork/skin
     // or: target dotwork/brushwork
     // or: target html
     ```
     - **Pure token/style/trigger files** (no renderable components) default to `target: any` so **one `theme.pc` can be imported simultaneously by HTML UI, WGSL Shader Skins, and Brushwork books.**
     - **Component files without a pragma** default to `target html` for 100% backwards compatibility.
  2. **1-character tokenizer fix:** Allow `_` in `is_keyword_part` alongside `-`, `a-z`, `0-9` so `kebab-case`, `camelCase`, and `snake_case` all parse cleanly.
  3. **`TargetContract` trait:** Each rendering engine registers `{ id, schema (valid tags, built-in style/motion keys, triggers), validate, project }` so linting, autocomplete, Studio Inspector, and MCP stay 100% target-driven.

### Net Grammar Delta Summary
Only **4 small, target-agnostic keywords** + unified expressions + `_` in keywords:
1. `target <id>`
2. `param <name>: <type> = <expr> { ... }`
3. `transition <from> -> <to> on <trigger> { ... }`
4. `blend <driver> { <stop>: <variant> ... }`

---

## 4. End-to-End Multi-Target Examples (One Shared Theme, Three Engines)

### Shared Theme (`themes/midnight.pc` — untargeted, reusable everywhere)
```text
public token obsidian #0b0c0f
public token lavender #c9a3ea
public token cyan #a3d5ea
public token amber #eac7a3
public token smoothSpring spring(1.6s, bounce: 0)

public style warmPalette {
  ink: var(amber)
  paper: var(obsidian)
}
```

### Target A: Dotwork Shader Skin (`looks/currents.pc`)
```text
target dotwork/skin

import "../themes/midnight.pc" as theme
import "./riso.pc" as riso

public trigger tapped { "cue:tap" }

public style calmWater {
  stir: 0
  wake: 0.08
}

public component Currents {
  /** @group("Flow") @sweet(15deg, 40deg) */
  param flow: number = 31deg { min: -90deg; max: 90deg; step: 1deg }

  /** @group("Ink") @sweet(var(theme.lavender), var(theme.cyan), var(theme.amber)) */
  param ink: color = var(theme.lavender) { role: ink }

  /** @hidden(true) */
  param stir: number = 1 { min: 0; max: 1; step: 0.01 }

  variant calm trigger { tapped }
  variant stirred trigger { tapped }
  variant amberDusk trigger { "scene:amber-dusk" }

  transition calm -> stirred on tap { motion: spring(2.4s, bounce: 0) }
  transition stirred -> calm on tap { motion: var(theme.smoothSpring) }

  render Stage root {
    style {
      flow: 31deg
      ink: var(theme.lavender)
      stir: 1
    }
    style variant calm extends calmWater
    style variant amberDusk extends theme.warmPalette, calmWater {
      lines: 96
    }

    Pass main(kind: "wgsl", entry: "shaders/currents.wgsl", uses: ["lt::hash", "lt::noise"])
    riso.RisoPrint finish(source: "main.out") {
      override root {
        style {
          ink: var(theme.ink)
          halftone_mode: round
        }
      }
    }
  }
}
```

### Target B: Brushwork Storybook (`books/horizon.pc`)
```text
target dotwork/brushwork

import "../themes/midnight.pc" as theme

public style gentleMotion {
  enter: wind(starry, 1.4s)
  change: spring(0.6s, bounce: 0.08)
  exit: fade(0.8s)
}

public component Her {
  variant perched
  variant gliding

  render Entity root {
    style extends gentleMotion
    style variant perched { form: "perched" }
    style variant gliding { form: "gliding" }
  }
}

public component HorizonBook {
  variant arrival
  variant flight

  render Book root {
    style extends theme.warmPalette

    /** @frame(x: 0, y: 0, width: 1080, height: 1080) */
    Scene opening {
      Her her(at: [0.28, 0.54], size: 0.42) {
        override root { style variant perched }
      }
    }

    /** @frame(x: 1160, y: 0, width: 1080, height: 1080) */
    Scene soaring {
      Her her(at: [0.68, 0.34], size: 0.56) {
        override root {
          style variant gliding { enter: cut }
        }
      }
    }
  }
}
```
*(Because both scenes name the instance `her`, the Universal Differ reconciles `opening → soaring` as a `Change` patch on `her`, smoothly morphing particles from `perched` at `[0.28, 0.54]` to `gliding` at `[0.68, 0.34]`.)*

---

## 5. Universal Virtual Tree (`VirtDocument`) & `CanvasProjector` Contract

Instead of Paperclip's legacy HTML-specific `PCModule { html, css }`, the Core Evaluator produces a single canonical `VirtDocument`:

```ts
interface VirtDocument {
  target: string;                     // "html" | "dotwork/skin" | "dotwork/brushwork" | ...
  tokens: Record<string, VirtValue>;  // resolved cross-file tokens
  triggers: Record<string, VirtTrigger>;
  frames: VirtNode[];                 // top-level render frames (with @frame bounds)
}

interface VirtNode {
  id: string;                         // deterministic instance path id
  key?: string;                       // Element.name for cross-scene/sibling reconciliation
  tag: string;                        // "div" | "Stage" | "Pass" | "Entity" | "Scene" | ...
  sourceId: string;                   // AST node id (click -> exact .pc node)
  sourceInstanceIds: string[];        // component instance chain (for deep overrides)
  params?: ParamSpec[];               // declared typed params on component roots
  props: Record<string, VirtValue>;   // evaluated element parameters
  style: Record<string, VirtValue>;   // resolved active properties (extends + overrides flattened)
  variants?: Record<string, Record<string, VirtValue>>; // named variant deltas for live runtime switching
  transitions?: TransitionSpec[];
  blends?: BlendSpec[];
  metadata?: Record<string, VirtValue>; // @frame(x, y, width, height), etc.
  children: VirtNode[];
}
```

Every rendering engine implements one thin **`CanvasProjector`** seam:
- `mount(container, doc: VirtDocument)` — initialize live canvas / DOM / GPU host
- `patch(patches: VirtPatch[])` — apply minimal `Insert | Update | Remove | Reorder` diffs incrementally
- `measureRects(): Record<VirtId, Rect>` — feed live bounding boxes back into Studio `ToolsLayer` / `Selectable` / Pins
- `captureFrame(plan)` — plugs directly into `dotwork-server`'s `FrameRenderer` for AI eyes & unified Export

---

## 6. Phased Implementation Roadmap

1. **Phase 1 — Core Parser, Graph, Universal Evaluator & Keyed Differ:**
   - Implement/adapt Paperclip's target-agnostic parser, multi-file dependency graph, unified `Expr` grammar (preserving full CSS shorthand & Grid `[line-name]` fidelity), `target` / `param` / `transition` / `blend` extensions, `_` in keywords, canonical `VirtDocument`, and keyed `VirtPatch` differ.
   - Keep strictly at the authoring/compile layer (never inside `dotwork-core` or consumer players).
2. **Phase 2 — Vertical Slice #1 (`html` Benchmark Projector + `dotwork/skin` Projector Side-by-Side):**
   - **Benchmark #1 (`target html`):** Port Paperclip's live DOM/CSS projector + `patchFrames` + `getFrameRects` onto the Dotwork Studio canvas, verifying real HTML/CSS components (with `param`, `variant a + b`, `style extends`, `transition`, and `blend scroll`) render, patch live, and select cleanly via `ToolsLayer`.
   - **Peer Proof #2 (`target dotwork/skin`):** Lower `Currents.pc` + shared `themes/midnight.pc` + `riso.pc` into `dotwork.skin/v1`, patch live uniforms incrementally on `RenderBoardHost`, and verify bit-identical rendering & `.dotwork` export.
3. **Phase 3 — Peer Proof #3 (`dotwork/brushwork` Projector):**
   - Map keyed `VirtDiff` (`Element.name`) directly to Brushwork `Enter / Change / Exit` holds & cast entities using the same `themes/midnight.pc`.
4. **Phase 4 — Bidirectional Studio & AI/MCP Editing:**
   - Wire Studio Inspector controls, States dropdown, Collapsible Transition section, Collaborator Awareness, and MCP/Chat mutations through `ast_mutate` → `ast_serialize` so visual edits round-trip cleanly back to `.pc` source across every target.

---

## 7. Open Decision Before Phase 1 Coding

1. **Crate home:** Build a lean, dependency-light `libs/rust/dotwork-pc` crate inside Dotwork (no Protobuf/Lerna overhead, tailored to share `dotwork-server` + WASM cleanly), **or** evolve `paperclip-ui/paperclip` directly as an external Cargo dependency?
