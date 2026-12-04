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

### 1.3 Strict Separation: Player = Code (Loaded Once) · `.dotwork` = Pure Data
Never embed player/engine JS inside a `.dotwork` file and never rely on custom bundler extraction hacks:
- **Player (`@dotwork/player` on Web, `DotworkPlayer` on Apple)** is installed **once** per host app and automatically lazy-loads engine modules via standard ES dynamic `import()` (`engines/wgsl`, `engines/brushwork`, `engines/web-frame`). Ten artworks share one player; unused engines are never downloaded.
- **`.dotwork` files are 100% pure data** (`skin` + `config` + compressed WebP/AVIF `baked` assets + `poster.webp`) — tiny, cross-platform (exact same file runs in React, plain HTML, and native SwiftUI/Metal), safe to cache/remix, and automatically benefit whenever `@dotwork/player` or `DotworkPlayer` is upgraded.
- **Standalone static export (`dotwork export --target web`)** simply writes normal sibling files (`index.html`, `dotwork-player.js`, `art.dotwork`) so multiple artworks in one folder still share one `dotwork-player.js`.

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
3. **Developer Ergonomics & Tooling:**
   - Optional `@dotwork/vite-plugin` (`dotwork()`) enables `import art from './hero.dotwork'` with automatic `.d.ts` type generation and HMR reload when the `.dotwork` file updates.
   - Built-in dev-only `<DotworkCanvas bundle={art} devTools />` (or `Alt+Shift+D`) opens a lightweight floating scrubber over the exposed `PublicInterface` with a **"Copy Props"** button.
4. **Unified implementation scope:** Implemented natively as part of `libs/rust/dotwork-schema`, `libs/rust/dotwork-export`, `libs/rust/dotwork-cli` (`dotwork compile` / `dotwork export`), `libs/player/` (`@dotwork/player`), and `libs/player-swift/` (`DotworkPlayer`) alongside `docs/unified-engine-and-designers-plan.md`.

---

## 7. 10-Case Stress Test — Real Cracks Caught & Designed Out

Before locking the API, we stress-tested the closed-algebra `.dotwork` format and `@dotwork/player` against 10 demanding real-world targets. **Eight genuine architectural cracks surfaced** — every one has a clean structural fix:

| # | Stress-Test Case | Crack Caught | Clean Structural Fix |
|---|---|---|---|
| **1** | **12-Scene Brushwork Storybook** *(heavy backplates + particle dots on mobile web)* | Packing 12 high-res backplates + dot clouds into one monolithic file creates a 15–40 MB blocking download before Scene 1 paints. | **Progressive chunked assets:** `.dotwork` manifest + `poster.png` + Scene 0 stay <150 KB; heavy scene assets live either as lazy-decoded ZIP entries or content-hashed sibling chunks (`*.dotwork.assets/<hash>.webp`) prefetched for `scene + 1`. Add `preload="initial" \| "lazy" \| "all"` + `onProgress(0..1)`. |
| **2** | **Bulk Publishing Press / Roots Art** *(1 skin → 100 stories + craft scoring)* | The press must match stories to skins *before* compiling and trace which exact rolled values made every image. | Add optional `SlotSpec` matching metadata (`accepts: ['person' \| 'scene' \| ...]`, `requiresCutout`, `minChars`/`maxChars`, `fallback`, `costEstimate`), `variants[].calibration`, and a deterministic **`RenderReceipt`** (`seed`, `diceLedger`, `skinHash`, `inputHashes`, `gpuMs`) emitted by both `dotwork compile --receipt` and `player.getSnapshot()`. |
| **3** | **Multi-Pass Skin Composition** *(e.g. Brushwork Painting → Riso Print → Paper Grain)* | Tim's #1 open question: "one look using another as a part." Single-node skins can't chain a finishing pass over a painting. | `.dotwork`'s `skin` uses the existing `RenderDocument/v2` **DAG (`nodes[]` + `edges[]`)** — each node references a sub-skin and pipes its output surface into the next node's `source` slot. Static upstream nodes bake in Stage 2; live upstream nodes execute an FBO chain (`FBO A → FBO B`) at 60fps under one unified `PublicInterface`. |
| **4** | **12+ Interactive Cards in One React Grid + Dark Mode** | Mounting 12 WebGL canvases blows past browser WebGL context limits (~8–16) and breaks when CSS themes toggle. | **Port Tim's `FreezePolicy` to `@dotwork/player`:** global shared WebGL2 context pool + automatic bitmap freeze for idle/offscreen cards (0% GPU!), thawing seamlessly on hover/state/scroll. Support **CSS custom properties in `roles`** (`roles={{ ink: 'var(--fg)', paper: 'var(--bg)' }}`) reacting automatically to Dark Mode changes! |
| **5** | **Responsive Art Direction** *(`9:16` Phone vs `16:9` Desktop vs `A3 300ppi` Print)* | Naive scaling breaks focal framing (`ballX/ballY`, Brushwork composition) and makes halftones/grain huge or microscopic. | Expose **`aspect` (`width / height`) as a built-in continuous driver** (like `scroll`) so skins smoothly adapt framing across aspect ratios, paired with **`physicalScale` (`mmPerPx`)** so halftones, grain, and brush widths keep true physical scale. |
| **6** | **External 60fps Signals & Live Video/Canvas Inputs** *(Audio FFT, Framer Motion, GSAP, Webcam/Video)* | Passing 60fps numbers via React state causes 60fps React reconciler thrash; static URL image slots can't feed live `<video>`. | `drivers` accepts **subscribables** (`{ get(): number; on?: ... }` — directly compatible with Framer Motion `MotionValue`, GSAP, Lenis, or signals) polled inside the Player's single `rAF` loop with zero React re-renders. `slots` accepts live `HTMLVideoElement` / `HTMLCanvasElement` / `MediaStream` with per-frame GPU texture upload. |
| **7** | **3D Scenes & Camera Rigs** *(`Camera3D` orbit + 2D title overlay)* | Linearly interpolating yaw angles across `359° → 1°` spins the camera 358° the wrong way. | `dotwork-eval` uses **shortest-arc angular interpolation** for `camera3d.yaw_deg` / `pitch_deg` through natural springs, while `interactive="orbit"` maps drag/pinch directly into damped spring camera orbit. |
| **8** | **SSR / Zero-JS / Substack / Notion & Deterministic Video (Remotion)** | Next.js/Astro SSR has no `window`/WebGL; Substack strips `<script>`; Remotion & 4K video export need frame-exact deterministic stepping. | `<DotworkCanvas />` is **100% SSR-safe**: renders zero-CLS `poster.png` on server and progressively hydrates on client. `dotwork export --target embed` emits `iframe.html` + oEmbed metadata for script-stripped platforms. Controlled `time={frame / fps}` + `await player.renderFrameAt(t)` + `dotwork render --fps 60` give frame-exact deterministic video/print capture. |
| **9** | **Untrusted / Community `.dotwork` Security Boundary** | Mixing pure declarative WGSL/Brushwork skins with arbitrary HTML/JS looks creates an XSS risk if embedded directly into a host React app. | Explicit **`runtimeClass: "sandboxed-gpu" | "brushwork" | "web-frame"`** on every `.dotwork`: `"sandboxed-gpu"` and `"brushwork"` execute **zero arbitrary JavaScript** (validated `naga` shaders + declarative state machine only) and mount directly; `"web-frame"` runs strictly inside a sandboxed `<iframe>` (`sandbox="allow-scripts"`) on Web or non-persistent `layerthing://` `WKWebView` on macOS. |
| **10** | **Long-Lived Backward Compatibility & Remixes** | Updating a skin's shader or adding a new dial shouldn't break older `.dotwork` files or lose tuned `config` values on remix. | Every `.dotwork` carries `format`, `version`, `skinHash`, and preserves unknown keys losslessly. `dotwork compile base.dotwork --upgrade-skin ./skins/v2` cleanly re-applies `base.dotwork`'s saved `config` onto a newer skin version, warning clearly if any knob was removed or its sweet range shifted! |
