# Dotwork Export Pipeline & Consumer Player API — Architecture & Affordances Spec

> **Goal:** Define the complete, end-to-end contract for turning any **Medium + Skin** (WGSL/Metal Render Module, LayerThing Look, or Brushwork painterly book) into a lightweight, portable, interactive **`.dotwork`** artifact — and every affordance available to host apps (React, plain HTML/Embed, Native iOS/macOS Swift, and bulk press pipelines).

---

## 1. The Core Model: One Closed `.dotwork` Type & 4-Stage Pipeline

### 1.1 Closed Algebra — Input, Output, and Remix Are the **Exact Same Type**

```text
  base.dotwork   +   Overrides (new image / new doodle / new knobs / new roles)
       │
       ▼   dotwork compile   (re-runs ONLY the stages invalidated by your overrides!)
  derived.dotwork            (EXACT SAME .dotwork TYPE — playable, remixable, re-openable in Designer!)
```

A single **`.dotwork`** artifact holds three cleanly separated sections:
1. **`skin`** — The reusable recipe: engine kind, shaders/spices, declared **Inputs** (medium slots), **Pipeline Stages** (what `prepare` / `bake` steps run when inputs change), dial schema + sweet spots, states, transitions, and `PublicInterface`.
2. **`config`** — Your saved creative direction ("taste"): every tuned dial value, color role, active state, transition override, and lock you dialed in while working on your original piece (e.g., a Brushwork landscape).
3. **`baked`** — The content-hashed compiled outputs for the current inputs (e.g., AI illustration, Core ML cutout mask, layered backplates, sampled Brushwork dots, compiled GLSL ES 300 & Metal MSL shaders, static `poster.png`), each stamped with the hash of the inputs + knobs that produced it.

**Why this single type unlocks every workflow cleanly:**
- **Play immediately:** Drop `landscape.dotwork` straight into `<DotworkCanvas bundle={landscape} />` (React) or `DotworkView` (Swift) — runs at 60fps from `baked` + `config`.
- **Remix with a new medium (inheriting all your tuned knobs!):** Run `dotwork compile landscape.dotwork --slot source=./harbor.png --out harbor.dotwork`. Because `source` changed, only the stages depending on `source` re-run; **all of your tuned landscape knobs, palette roles, and transitions automatically carry over** into `harbor.dotwork`!
- **Remix with knob overrides only:** Run `dotwork compile harbor.dotwork --set impasto=0.4 --out harbor-soft.dotwork`. Heavy ML/AI & dot-baking stages see an unchanged input hash and skip in 0ms!
- **Round-trip back into the Designer:** Drop `harbor.dotwork` straight back into LayerThing macOS or Dotwork Web Studio to keep editing — there is no lossy one-way export wall.
- **Slim production strip (`--production`):** Same `.dotwork` type, optionally pruning authoring-only intermediates and locking `PublicInterface` for minimal download size.

### 1.2 The 4-Stage Dependency Pipeline (`Medium → Prepare → Bake → Live`)

Every skin (generative WGSL shader, photo print finish, or Brushwork painting) fits the **exact same 4 cost-tiered stages**:

```mermaid
flowchart LR
    S0["Stage 0: Medium Inputs<br/>• Doodle / Photo / Painting<br/>• Headline / Copy / Story<br/>• Or none (generative)"]
    S1["Stage 1: Prepare (AI / ML)<br/>cost: 'prepare'<br/>• Doodle → Illustration<br/>• Core ML Cutout / Mask<br/>• Layer Decomposition<br/>cached by hash(S0 + prepare knobs)"]
    S2["Stage 2: Bake (CPU / GPU)<br/>cost: 'rebake'<br/>• Brushwork Dot Sampling &amp; Backplates<br/>• Watercolor / Paper Pre-Bakes<br/>• WGSL → GLSL ES 300 + Metal MSL<br/>• Static poster.png + .d.ts codegen<br/>cached by hash(S1 + bake knobs)"]
    S3["Stage 3: Live Runtime (60fps)<br/>cost: 'live'<br/>• Public Knobs &amp; Color Roles<br/>• Live Text/Image Slots<br/>• States, Springs, Fluid Wind<br/>• Scroll / Pointer Drivers &amp; Cues<br/>• Interactive Scene Parts"]

    S0 --> S1 --> S2 --> S3
```

| Skin Example | Stage 0 (Medium) | Stage 1 (`prepare` — AI/ML) | Stage 2 (`bake` — CPU/GPU) | Stage 3 (`live` — 60fps Player) |
|---|---|---|---|---|
| **Currents / Tide / Specks** | *(none)* | *(skipped)* | WGSL → GLSL/MSL + `poster.png` | All knobs, color roles, `tap` cue, `scroll` blend, spring states |
| **Omono / RisoPrint** | Photo + Headline | Core ML foreground mask/cutout | WGSL → GLSL/MSL + asset pack + `poster.png` | Grain/ink/misregister knobs, live `headline`, ink roles, states |
| **Brushwork** *(doodle → painting → dots)* | Doodle / Sketch or Illustration | Doodle → Illustration + AI Layer Decomposition | Particle dot sampling + backplate atlas + transition compile | Density/fat/vivid/flow/impasto knobs, Fluid Wind/River, scroll scrub, clickable/triggerable entity parts |

> **Rule of overrides:** Overriding a **Stage 3 (`live`)** property works instantly at 60fps inside React/Swift with zero recompilation. Overriding a **Stage 2 (`rebake`)** or **Stage 0/1 (`medium` / `prepare`)** input runs `dotwork compile` (either via CLI, Designer `⌘E`, or an async backend worker) and outputs a fresh, self-contained `.dotwork` file with all untouched stages cached!

---

## 2. Complete Inventory of Consumer Affordances (8 Orthogonal Groups)

Every engine in Dotwork (WGSL Render Modules, LayerThing Looks, and Brushwork Painterly Books) maps cleanly onto the **same 8 consumer affordances**:

### 2.1 Medium & Live Slots (`slots`)
What the host app can still pass dynamically at runtime (for slots left unbaked in the Public Interface):
- **`text` slots:** e.g. `headline`, `subhead`, `credit` (with optional min/max character guidance).
- **`image` / `mask` slots:** URL, `HTMLImageElement`, `ImageBitmap`, `HTMLCanvasElement`, or `CGImage`/`MTLTexture` (always with a baked fallback if omitted or loading).
- **`json` / `data` slots:** structured data for custom/procedural skins.

### 2.2 Style Knobs, Theme Roles & Variations (`params`, `roles`, `seed`)
- **`params`:** Public dials exposed by the skin (`wake`, `lines`, `grain`, `impasto`, etc.).
  - Enforces **sweet-spot safety** by default (`clamped` to `[sweetMin, sweetMax]` in press/strict mode, or `[min, max]` in open mode).
- **`roles`:** Semantic color slots (`ink`, `paper`, `accent`, `chrome`, etc.) so a host app can re-skin an artwork to match Dark Mode, a brand palette, or an article's theme **without knowing internal shader uniform names**.
- **`seed` + `roll(seed?, mode?)`:** Deterministic string-seeded variations (`sweet_only` | `explore15` | `full_range`), honoring locked dials, with readback of the exact resolved values (`diceLedger`) for reproducibility and scoring.

### 2.3 Scenes, States & Natural Transitions (`scene`, `states`, `transition`)
- **`scene`:** Top-level named Scene / Variant / Take (e.g., `"currents-classic"` → `"amber-dusk"`, or Brushwork storybook `"scene-1"` → `"night-river"`).
- **`states`:** Independent parallel state-machine layers (e.g. `{ water: 'stirred', mood: 'dusk' }`).
- **`transition`:** Override transition feel on demand:
  - Scalar / Shader skins: natural physics springs (`"spring(0)"` Smooth, `"spring(0.15)"` Snappy, `"spring(0.35)"` Bouncy), `duration`, or geometric curves (`"easeOut"`, `"linear"`, `"cubic(...)"`).
  - Brushwork books: `Fluid Wind` (`starry | vortices | tide | trade | gather | still`), `River`, `Whirl`, `Burst`, `Morph`, `Cut` — plus per-part `Enter` / `Exit` overrides.
  - **Mid-flight interruptibility:** Changing `scene` or `states` mid-transition inherits live velocity/positions cleanly (never snaps).

### 2.4 Continuous Drivers (`drivers` — Scroll, Pointer, Audio, Progress)
- Deterministic `0..1` (or ranged) inputs that scrub blend layers, shader parameters, camera orbits, or Brushwork `change.at(u)` progress directly:
  - **Scroll binding:** Built-in zero-re-render `scrollTarget` (tracks an element's viewport progress `0..1` via `rAF` + optional spring follower for buttery inertia without losing deterministic reverse-scrubbing).
  - **Pointer binding:** Built-in normalized pointer `[x, y]` & hover/drag tracking (`pointer="auto"`).
  - **Custom drivers:** Any named scalar/vec2 driver (`audioLevel`, `progress`, `tilt`), passable as a reactive prop, a callback `() => number`, a Framer Motion-like `{ get(), on('change', ...) }` subscribable, or imperative `ref.current.setDriver('scroll', u)`.

### 2.5 Cues, Triggers & Scene Parts (`cues`, `parts`, `interactive`)
- **One-shot Cues / Triggers:** `fireCue('tap')`, `fireCue('pulse')`, `fireCue('reveal')` — fires state transitions or secondary motion bursts.
- **Progress Crossing Cues:** Automatic triggers when a continuous driver crosses a threshold (e.g., `at_progress: 0.5, crossing: 'forward' | 'backward' | 'both'`), emitting `onCue({ id, source: 'crossing' })` back to the host app so React UI can sync headlines/captions with the artwork!
- **Interactive Scene Parts / Entities (Brushwork & Multi-Layer Skins):**
  - Trigger individual parts: `enterPart('boat')`, `exitPart('caption')`, `soloPart('gull')`, `highlightParts(['maple-trunk'])`, `setPartVisible('backplate', false)`.
  - Hit-testing callbacks when `interactive` is enabled: `onPartHover(partId | null)`, `onPartClick(partId, point)`.

### 2.6 Playback, Clock & Accessibility (`playing`, `calm`, `time`, `pauseWhenOffscreen`)
- **`playing`:** Play / pause continuous ambient motion (`true` by default).
- **`calm`:** `"auto"` (honors OS `prefers-reduced-motion: reduce`), `true`, or `false` — settles motion gracefully without breaking states or scroll scrubbing.
- **`time`:** Optional controlled deterministic clock in seconds (enables frame-exact scrubbing, video export, Remotion integration, and visual regression snapshots!).
- **`pauseWhenOffscreen`:** Automatic `IntersectionObserver` pause (default `true`) + **shared WebGL2 context pool** so 10+ embeds on a long scrolling article stay silky and never hit browser WebGL context limits.

### 2.7 Sizing, Physical Scale & Capture (`fit`, `maxDpr`, `physicalScale`, `capturePng`)
- **`fit`:** `"cover" | "contain" | "fill"` with automatic `ResizeObserver`.
- **`maxDpr`:** Cap backing resolution (default `2`) for mobile GPU budgets.
- **`physicalScale` (`mmPerPx`):** Preserve real-world grain/halftone/brush size across phone vs desktop screens.
- **`capturePng(opts?)`:** Export lossless PNG snapshot of the current rendered frame (`width`, `height`, `region`, `scale`).

### 2.8 Lifecycle, Fallback & Telemetry (`poster`, `fallback`, `onReady`, `onStateChange`, `onError`)
- Instant first-paint **`poster`** (bundled `poster.png` or custom placeholder) displayed while WASM/GPU initializes, fading smoothly on first rendered frame.
- Graceful **`fallback`** React node if WebGL2/WebGPU is unavailable.
- **`onReady(iface)`** delivers the resolved `PublicInterface` + capabilities.
- **`onStateChange({ scene, layers, transitioning })`** keeps host React UI in sync.
- **`getSnapshot()`** reads back exact resolved dials, dice ledger, active states, and frame timing (for bookmarks, shareable URLs, or press scoring).

---

## 3. Typed Style-Aware React API (`@dotwork/player/react`)

### 3.1 Per-Skin Type Safety via Codegen
When compiling/exporting a `.dotwork` bundle, `dotwork export` (or the Designer Export modal) optionally emits a tiny companion `.d.ts` declaration directly from `PublicInterface`:

```ts
// Generated: src/art/currents.dotwork.d.ts
import type { DotworkBundleRef } from '@dotwork/player';

export interface CurrentsConfig {
  params: {
    wake?: number;      // sweet: [0.1, 0.22]
    lines?: number;     // sweet: [80, 150]
    speed?: number;     // sweet: [0, 0.35]
    grain?: number;     // sweet: [0.3, 0.6]
  };
  roles: {
    ink?: string;
    paper?: string;
    accent?: string;
    chrome?: string;
  };
  slots: Record<string, never>;
  scenes: 'currents-classic' | 'cyan-wake' | 'amber-dusk';
  states: { water?: 'calm' | 'stirred' };
  drivers: { scroll?: number };
  cues: 'tap' | 'pulse';
  parts: never;
}

declare const bundle: DotworkBundleRef<CurrentsConfig>;
export default bundle;
```

And for a **Brushwork** painterly book:
```ts
// Generated: src/art/gull-book.dotwork.d.ts
export interface GullBookConfig {
  params: { density?: number; fat?: number; vivid?: number; flow?: number };
  roles: { sky?: string; water?: string; accent?: string };
  slots: Record<string, never>;
  scenes: 'dawn-harbor' | 'wind-rises' | 'night-river';
  states: Record<string, never>;
  drivers: { scroll?: number };
  cues: 'next' | 'prev' | 'wind-gust';
  parts: 'sky' | 'maple-trunk' | 'maple-left' | 'boat' | 'gull';
}
```

### 3.2 Ergonomic React Component & Imperative Handle

```tsx
import { useRef } from 'react';
import { DotworkCanvas, type DotworkHandle } from '@dotwork/player/react';
import currents from './art/currents.dotwork';

export function StoryHero({ isExpanded, sectionRef }: Props) {
  const artRef = useRef<DotworkHandle<typeof currents>>(null);

  return (
    <DotworkCanvas
      ref={artRef}
      bundle={currents}                    // URL string, imported bundle, or DotworkBundleRef<T>
      scene={isExpanded ? 'amber-dusk' : 'currents-classic'}
      states={{ water: isExpanded ? 'stirred' : 'calm' }}
      transition={{ duration: 0.85, curve: 'spring(0.2)' }}
      params={{ wake: 0.19, lines: 124 }}  // Autocompleted & type-checked for Currents!
      roles={{ ink: '#c9a3ea', accent: '#ff5a93' }}
      scrollTarget={sectionRef}            // Zero-re-render 60fps scroll driver (0..1)
      scrollSpring={{ smooth: 0.14 }}     // Optional buttery scroll-follower inertia
      interactive                          // Click/tap fires 'tap' cue; hover tracks pointer
      calm="auto"                          // Honors prefers-reduced-motion automatically
      pauseWhenOffscreen
      onCue={(e) => console.log('Cue fired:', e.id, e.source)}
      onStateChange={(s) => console.log('Active scene/layers:', s)}
      fallback={<img src="/fallback-hero.png" alt="" />}
    />
  );
}
```

And for triggering parts / cues / rolls imperatively (zero React re-render overhead):
```tsx
// Fire a cue or scene turn
artRef.current?.fireCue('tap');
artRef.current?.goToScene('cyan-wake', { duration: 1.1, curve: 'spring(0.3)' });

// Drive at 60fps from GSAP / Lenis / Framer Motion / Audio analyser
artRef.current?.setDriver('scroll', progress);

// Control individual Brushwork parts
artRef.current?.triggerPart('boat', 'enter', { delay: 0.3 });
artRef.current?.highlightParts(['gull']);

// Deterministic roll inside sweet spots + readback
const rolled = artRef.current?.roll('story-104', 'sweet_only');
```

### 3.3 React Hook for Custom Controls (`useDotwork`)
For building custom interactive controls around a canvas (e.g. a playtest card, reader scrubber, or theme switcher):
```tsx
const { ref, ready, iface, state, fireCue, goToScene, setParam, setRoleColor, roll } =
  useDotwork(currents);
```

### 3.4 Zero-Bundler Web Component & Embed (`<dotwork-canvas>`)
For plain HTML, Substack, Webflow, or Notion (`<iframe>`):
```html
<script type="module" src="./dotwork-player.js"></script>
<dotwork-canvas
  src="./currents.dotwork"
  scene="currents-classic"
  role-ink="#c9a3ea"
  scroll-bind="viewport"
  interactive
  calm="auto"
></dotwork-canvas>
```

---

## 4. Export Workflows: Designer UI (`⌘E`) + CLI (`dotwork export` / `compile`)

Both surfaces invoke the **exact same `dotwork-export` Rust crate** so output is 100% deterministic and identical.

### 4.1 Designer Export Modal (`⌘E` in both macOS LayerThing & Web Designer)
1. **Left column — Public Interface & Baking:**
   - Choose which **Dials**, **Color Roles**, **Slots** (Baked vs Live), **Scenes/States**, **Drivers**, and **Cues** to expose to the host app.
   - Toggle **Sweet-Spot Guard** (clamp consumer inputs to sweet spots) and **Include `poster.png` fallback**.
2. **Center — Live Consumer Preview:**
   - Runs the actual lean **Player** runtime (`WasmRenderPlayer` / `DotworkView`) against the exported bundle, with only the exposed public controls visible — proving the export works with zero studio code.
3. **Right column — Target Tabs:**
   - **React / TS:** Download `.dotwork` + `.d.ts` + copy-paste `<DotworkCanvas />` snippet pre-filled with your chosen props.
   - **Web / Embed:** Download standalone static folder (`index.html` + `dotwork-player.js` + `.dotwork`) OR copy `<script>` / `<iframe>` embed snippet.
   - **Apple / Metal:** Export SwiftUI `DotworkView` bundle **or** Tim's standalone raw Metal folder (`look.metal`, `dials.json`, `states.json`, `reference.png`, `README.md`).
   - **Media / Print:** Export lossless PNG (preset or custom scale/crop), WebM/MP4 transition loop, or layered PNGs.

### 4.2 CLI Equivalents (`dotwork-cli`)
```bash
# 1. Compile from a skin folder + medium inputs -> portable .dotwork (+ generated TS types)
dotwork compile ./skins/brushwork \
  --slot doodle=./sketches/landscape.png \
  --out ./dist/landscape.dotwork \
  --types ./src/art/landscape.dotwork.d.ts

# 2. Remix an exported .dotwork with a NEW image (inherits ALL your tuned landscape knobs & palette!)
dotwork compile ./dist/landscape.dotwork \
  --slot doodle=./sketches/harbor.png \
  --out ./dist/harbor.dotwork \
  --types ./src/art/harbor.dotwork.d.ts

# 3. Remix with live-knob overrides only (skips Stage 1/2 AI & dot-baking in 0ms via input hash!)
dotwork compile ./dist/harbor.dotwork \
  --set impasto=0.45 --role accent="#e3202b" \
  --out ./dist/harbor-soft.dotwork

# 4. Target-specific exports & headless renders from any .dotwork or look folder
dotwork export ./dist/harbor.dotwork --target web --to ./dist/harbor-web
dotwork export ./examples/screen --target metal --to ./dist/screen-metal --size 4:5
dotwork render ./dist/harbor.dotwork --out ./dist/harbor.png --size 4:5
```

---

## 5. How This Ties Into the Unified Monorepo Plan (`docs/unified-engine-and-designers-plan.md`)

| Package / Crate | Role in Export & Player |
|---|---|
| `libs/rust/dotwork-export` | Produces `.dotwork` bundles (`render-bundle/v2` + Brushwork book bundles), `.d.ts` codegen from `PublicInterface`, raw Metal folders, and standalone Web folders. |
| `libs/rust/dotwork-wasm` (`pkg-reader`) | Lean public reader WASM (`WasmRenderPlayer`) — zero studio/undo/authoring bloat. |
| `libs/player/` (`@dotwork/player`) | New shared lightweight consumer package: `<dotwork-canvas>` Web Component, `@dotwork/player/react` (`<DotworkCanvas />`, `useDotwork`, zero-re-render `scrollTarget` & pointer binders, shared WebGL2 context pool + Brushwork player adapter). Replaces ad-hoc `packages/render-host/src/embed/`. |
| `libs/player-swift/` (`DotworkPlayer`) | Thin Swift Package (`DotworkView` for SwiftUI/AppKit/UIKit) powered by `DotworkFFI` + Metal for iOS/macOS apps. |
| `libs/rust/dotwork-cli` | Exposes `dotwork compile`, `dotwork export`, and `dotwork render` using `dotwork-export`. |
| `designers/layerthing-macos` & `designers/dotwork-web` | Shared Export Modal (`⌘E`) UI calling `dotwork-export` with live Player preview + snippet copy. |

---

## 6. Adopted Decisions (Canonical for Implementation)

1. **Bundle file extension & format:** Single `.dotwork` container supporting JSON (for lightweight/shader-only bundles) and ZIP (when binary images/backplates/bakes are included) transparently in `@dotwork/player` and `DotworkPlayer` — keeping binary bundles ~30% smaller than base64 while preserving one uniform `.dotwork` file extension.
2. **Sweet-spot clamping by default:** `@dotwork/player` and `DotworkPlayer` clamp consumer `params` to `sweet` ranges by default (preserving the production safety contract), with an explicit opt-in `allowOutsideSweet` flag for creative playgrounds.
3. **Unified implementation scope:** Implemented natively as part of `libs/rust/dotwork-schema`, `libs/rust/dotwork-export`, `libs/rust/dotwork-cli` (`dotwork compile` / `dotwork export`), `libs/player/` (`@dotwork/player`), and `libs/player-swift/` (`DotworkPlayer`) alongside [unified-engine-and-designers-plan.md](unified-engine-and-designers-plan.md).
