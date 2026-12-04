# Dotwork Transitions & Natural Motion — Architecture & Stress Test

**Status:** Draft for review & stress-testing (before implementation)  
**Scope:** Unified transition model across Craig's Particle Books / 3D / Doodled Flows (`@dotwork/particle-host`, `@dotwork/particle-shapes`) and Tim's Render Modules (`@dotwork/render-host`, Rust `render-core`), registered declaratively via `@dotwork/stage-protocol`.  
**Related history:** `docs/particle-transition.md` (*"A page is a thing; a turn is a thing's transition"*), `docs/particle-coming-and-going.md`, `packages/particle-shapes/src/ease.js`, `packages/particle-shapes/src/change.js`.

---

## 1. Why Cubic Bézier `ease-in-out` Feels Dated (Motion Literature + Our Own Engine)

Your instinct that `ease-in-out` curves feel dated is strongly backed by both modern interactive-motion literature and the physics already inside `packages/particle-shapes/src/ease.js`.

### What modern motion engineering converged on
1. **Apple WWDC 2018 (*Designing Fluid Interfaces*) & WWDC 2023 (*Animate with Springs*):**
   - Traditional cubic Bézier curves (`cubic-bezier(0.42, 0, 0.58, 1)`) map **clock time → progress** with zero velocity at both ends. They look acceptable on a non-interactive movie timeline, but fail on real interfaces:
     - **Sluggish starts:** `ease-in-out` creeps away from rest before accelerating, making responses feel delayed.
     - **Broken interruption:** If a user changes States mid-transition (e.g., taps Scene 3 halfway through `Scene 1 → Scene 2`, or reverses a hover/toggle), a Bézier curve cannot inherit the object's live momentum — it either snaps, resets, or fights its own velocity.
   - **Springs** are the only animation primitive that preserves **position AND velocity continuity** across arbitrary interruptions and gesture handoffs.
   - Because raw physics knobs (`stiffness`, `damping`, `mass`) are notoriously hard to tune by eye, Apple parameterized springs by two perceptual knobs:
     - **Perceptual Duration** — how long the motion *feels* like it takes.
     - **Bounce** — `0` = critically damped (smooth settle, zero overshoot), `> 0` = lively overshoot, `< 0` = heavy/viscous settle.
   - Semantic defaults replace `ease-in-out`:
     - **`Smooth`** (critically damped spring, `bounce = 0`) — calm, natural deceleration with zero overshoot.
     - **`Snappy`** (tight spring, low duration, subtle energy) — responsive UI & state toggles.
     - **`Bouncy`** (underdamped spring, `bounce ~ 0.3–0.4`) — playful secondary settle.
2. **Emil Kowalski, Josh Comeau, & Framer Motion (Matt Perry):**
   - Modern design engineering largely retires `ease-in-out` for interactive transitions in favor of **critically-damped springs** (default) and fast **`ease-out`** (for short opacity/color fades where physics bounce makes no sense).
3. **Disney's *The Illusion of Life* (Thomas & Johnston):**
   - Organic movement comes from **Overlapping Action & Follow-Through** (not everything arriving on the exact same beat), **Arcs** (curved paths instead of straight lines), and **Secondary Action** (stagger, curl, settling).
4. **What Craig already discovered in `packages/particle-shapes/src/ease.js` (lines 52–103):**
   - `ease.js` already contains **`carried({ lifts, settles })`** — *an ease from forces*:
     - **Picked up:** an object at rest in a moving stream is dragged exponentially up to stream velocity (`1 - e^(-u/slow)`).
     - **Set down:** the stream releases it and a **critically damped spring** draws it smoothly to rest with zero jolt at the handoff!
   - Meanwhile, Tim's Rust `render-core` already supports `spring(...)` curves (`packages/render-host/src/inspector.ts`), yet `RenderBoardHost` was defaulting to `easeInOut`!

### Proposed Motion Vocabulary for Dotwork

Instead of leading with `Ease In Out / Ease Out / Ease In / Linear` as the primary UI, **lead with natural physics**, keeping geometric curves available as explicit secondary choices:

| Engine / Property Kind | Primary Natural Presets | Secondary / Technical Options |
|---|---|---|
| **Scalar / Shader / 3D / UI (`Change`)** | **`Smooth`** *(critically damped spring, bounce `0`)*, **`Snappy`**, **`Bouncy`** *(Duration + Bounce sliders)* | `Ease Out`, `Linear`, `Cut` (instant) |
| **Particle Painting Motion (`Enter` / `Exit` / `Change`)** | **`Fluid Wind`** *(6 GPU curl/vortex/tide/trade/gather/still fields using `carried` stream+spring forces)*, **`Fade in Place`**, **`River`**, **`Whirl`**, **`Burst`** | **`Morph`** (direct), **`Cut`** (instant) |

> **Rule of thumb:** Opacity / pigment dissolves can use critically-damped `Smooth` or `Ease Out` (never bouncy — opacity shouldn't overshoot past 100%); spatial motion, shader parameters, and 3D cameras default to **`Smooth` spring** (`Duration + Bounce`); particle scenes default to **GPU Fluid Wind (`carried` forces)**.

---

## 2. The Recursive Transition Model (`Node → States → Enter / Change / Exit`)

A **Transition** is **not** a separate global system and **not** an $N^2$ state-machine arrow graph. It is a **standard cascading property on every Node** in the hierarchy (`Canvas → Group → Entity / Layer`), with **three lifecycle slots**:

| Slot | When it fires during `State A → State B` | Example |
|---|---|---|
| **`Enter`** | Node is **absent in A**, **present in B** | `Boat` gently **Fades in Place** (`Delay 0.3s`) |
| **`Change`** | Node is **present in both A and B** | `Her` glides from `Perched` → `Gliding`; `Camera3D` orbits on `Smooth` spring; `Currents` interpolates shader dials |
| **`Exit`** | Node is **present in A**, **absent in B** | `Boat` drifts away on **Still Wind**; `Caption` fades out fast (`0.2s`) |

### Single Resolution Rule (Independent Ancestor Cascade)

Every slot (`Enter`, `Change`, `Exit`) and timing field (`Duration`) defaults to **`Inherit`**. When resolving how a node transitions into a target State, **each slot walks up the tree independently**:

```text
resolveSlot(node, targetState, slot):
  1. node's explicit override for `slot` on `targetState`
  2. else node's explicit default override for `slot`
  3. else if node.parent exists → resolveSlot(node.parent, targetState, slot)
  4. else → Canvas default for `slot` (falling back to Canvas `Change`)
```

### Example: Independent `Enter` / `Exit` Inheritance on *The Gull*

```text
Canvas ("The Gull")             Enter: Starry Wind   | Change: Starry Wind | Exit: Starry Wind   (4.8s)
├── Sky                         Enter: Inherit       | Change: Inherit     | Exit: Inherit
├── Maple Trunk                 Enter: Fade in Place | Change: Inherit     | Exit: Inherit
│   ├── Maple Left              Enter: Inherit ──────┴─► resolves: Fade in Place (from Maple Trunk)
│   │                           Exit:  Inherit ────────► walks past Maple Trunk → Starry Wind (from Canvas)
│   ├── Maple Top               (same as Maple Left)
│   └── Maple Right             Enter: Inherit         | Exit: Vortices    (overrides only Exit!)
├── Boat                        Enter: Fade in Place (Delay 0.4s) | Exit: Still Wind
└── Her                         Enter: Inherit       | Change: Inherit     | Exit: Inherit
```

### Timing Inheritance (`Duration` & `Delay`)
- **`Duration`** on child overrides defaults to **`Inherit`** (matches the Canvas/State window so global pacing stays unified if you speed up a storybook from `4.8s → 3.0s`), with an optional **`Custom`** override (e.g. fast `0.8s` fade-in).
- **`Delay`** defaults to **`0s`** and lets you choreograph layered entrances/exits (e.g. let the river sweep in for `0.4s`, *then* fade `Boat` in smoothly on top).

---

## 3. Stress-Test Battery — 7 Hard Cases & Real Cracks Found

Before writing code, we tested this model against 7 very different use cases across Craig's and Tim's roadmaps. **Three real architectural cracks surfaced** — and every one has a clean fix.

### Case 1: *The Gull* 12-Scene Painted Storybook *(Particle Book)*
- **Scenario:** Whole painting sweeps on `Starry Wind · 4.8s`; `Boat` fades in gently on `Enter` and drifts out on `Still Wind` on `Exit`; `Maple Trunk` sets `Exit: Fade Out` and all 3 canopy children inherit it; `Scene 8 (Night River)` overrides Canvas transition to `Tide & Mist`.
- **Verdict:** **Holds cleanly.** Node specificity beats ancestor State specificity (`Boat`'s explicit override still wins when entering Scene 8 unless `Boat` itself is overridden on Scene 8).

### Case 2: **CRACK #1** — Canvas in `River` / `Whirl` / `Burst` Mode + Entity `Fade in Place`
- **The tension:** In `Wind` (`apart`) mode, `packages/particle-shapes/src/change.js` already iterates entity-by-entity (`goesBy` / `comesBy`), so per-entity overrides compose effortlessly. In `River` / `Whirl` / `Burst` mode, however, departing particles from *all* entities are pooled together to flow down shared streams into arriving entities.
- **What breaks if naive:** If `byEntity` overrides are only evaluated inside `apart` mode, setting `Boat → Enter: Fade in Place` would silently stop working the moment the user switches Canvas from `Wind` to `River`!
- **Clean fix in `change.js`:** Before pooling `free`/`places` for `River`/`Whirl`/`Burst`, partition out any entity whose resolved `Enter` or `Exit` is `fade` (`CARRY.place`), `cut`, or a custom `wind` mode. Those entities run their own independent track (`placeInSpot` / `placeGroup`), while all remaining `Inherit` entities still pool and flow down the River seamlessly!

### Case 3: **CRACK #2** — Mid-Flight Interruptibility (`Scene 1 → 2` interrupted by `Scene 3`)
- **The tension:** What happens when the user taps `Scene 3` halfway through a `4.8s` transition from `Scene 1 → Scene 2`, OR toggles `Currents` from `Classic → Amber Dusk` and back rapidly?
- **How each engine behaves:**
  - **Particle engine (`show.js`):** Already handles mid-flight interruption cleanly via `turn.under` (`changeOf(turn)` starts the new transition from the exact live particle positions of the in-progress transition!).
  - **Render Modules (`render-core`):** With `easeInOut`, interrupting mid-transition snaps velocity. Switching the default transition to **critically-damped `Smooth` spring (`duration + bounce`)** (and ensuring `render-core` passes live velocity on retargeting) eliminates the mechanical stutter completely.

### Case 4: **CRACK #3** — Triggered Transitions vs. Scrubbed Drivers (`Scroll 0% → 100%`)
- **The tension:** Springs and fluid wind transitions have **wall-clock dynamics** (momentum, settling, eddies). A `Scroll` driver (like `Tide`'s native scroll blend, or a Substack scrollytelling piece) maps **scroll position `[0..1]` deterministically** to progress — you can scrub backwards and forwards with your thumb.
- **Design boundary to keep crisp:**
  - **Triggered State Transitions** (`click State`, `tap`, `cue`, `hover`, `autoplay`) use **Physics / Fluid Transitions** (`Smooth` spring, `Fluid Wind`, `River`, `Fade`, `Delay`).
  - **Driven / Scrubbed Transitions** (`Scroll 0..1`) evaluate **deterministically as a function of `u ∈ [0..1]`** (which `particle-shapes`'s `ease.js` `carried({ lifts, settles })` AND `change.at(tick)` *already* support mathematically because every dot's position is a closed-form function of tick/progress!).
  - Even better: if a scroll driver stops moving, a light **spring follower** on the scroll input itself gives buttery inertia without breaking deterministic scrubbing.

### Case 5: Doodled Particle Flow Paths *(Craig's `particle-creative-edges-and-rules.md`)*
- **Scenario:** Craig draws a curved doodle path across the canvas and wants `Fireflies` to enter along that curve while `Sky` and `Ground` stay on `Starry Wind`.
- **How it fits:** Register `{ id: 'path', label: 'Follow Path', schema: { pathId, spread, stagger, duration } }` into `TransitionRegistry` and assign it to `Fireflies`'s `Enter` slot. **Zero changes** to the inheritance tree or UI shell.

### Case 6: 3D Scene + Camera Rig + 3D Object + Title Overlay *(Craig's `particle-3d-paths-and-surfaces.md`)*
- **Scenario:** `State 1` (Front view, boat folded) → `State 2` (Aerial orbit, boat unfolded, Title appears).
  - `Camera3D`: `Change: Smooth Spring · 1.6s`
  - `Origami Boat`: `Change: Smooth Spring · 1.4s`
  - `Title`: `Enter: Fade · 0.6s, Delay 0.4s` (waits until camera nears aerial settle)
- **Verdict:** **Holds cleanly.** `Enter` / `Change` / `Exit` + `Delay` handles 3D choreography identically to 2D paintings.

### Case 7: Tim's Render Modules & Framer-Style Interactive UI Cards
- **Render Modules (`Currents`, `Omono`, future multi-pass graphs):**
  - Canvas sets `Change: Smooth · 0.55s` (bounce `0`).
  - Child layer `Water` (`Calm | Stirred`) or future pass node `Grain Overlay` defaults to `Inherit (Canvas · Smooth 0.55s)` and can override its own duration/bounce/curve.
- **Interactive Card (`Resting ↔ Expanded` for Substack):**
  - `Orb`: `Change: Snappy Spring · 0.5s`
  - `Caption`: `Enter: Fade · 0.45s, Delay 0.2s` | `Exit: Fade · 0.18s, Delay 0s` (asymmetric: calm arrival, crisp dismissal).
- **Verdict:** **Holds cleanly.**

---

## 4. Ergonomic UI & Schema Surface

The goal: **quiet and 1-click by default; deep and transparent when you want surgical control.**

### Right `Design` Panel (always one compact trigger row under `STATES`)
- **Canvas selected:** `Transition` · `Starry Wind · 4.8s ▸` *(or `Smooth · 0.55s ▸` on Render Modules)*
- **Entity inheriting:** `Transition` · `Inherit · Starry Wind ▸` *(or `Inherit · Maple Trunk ▸` — always names the exact ancestor providing the transition!)*
- **Entity overridden:** `Transition` · `Fade in Place ▸` *(or `Fade In / Still Wind ▸` when Enter & Exit differ)*

### Floating `Transition` Popover (docked 10px left of Right Panel)
- **On Canvas:**
  - `Apply to`: `All States` | `Only <Active State>`
  - `Style`:
    - Particle Books: `Wind` | `River` | `Whirl` | `Burst` | `Morph` + schema controls
    - Render Modules: `Smooth` | `Snappy` | `Bouncy` | `Ease` | `Linear` + `Duration` + `Bounce` *(shown when spring)*
  - `▶ Preview Transition`
- **On Group / Entity:**
  - Top toggle: **`Inherit`** | **`Custom`**
  - When **`Inherit`**: displays *"Inheriting **Starry Wind · 4.8s** from **Canvas**"* (or parent group name) — zero clutter.
  - When **`Custom`**:
    - Toggle: **`Same In & Out`** *(default)* | **`Split In / Out`**
    - Per-phase picker (`Enter` / `Exit`): `Inherit` | `Fade` | `Cut` | `Wind` *(6 fluid fields)*
    - Timing: `Duration` (`Inherit` or custom slider) + `Delay` (`0s..3s`)
    - Bottom action row: **`▶ Preview In`** · **`▶ Preview Out`**

### Serializable Data Shape (Engine-Neutral)
```ts
export type PhaseTransitionOverride =
  | { kind: 'inherit' }
  | { kind: 'fade'; duration?: number; delay?: number }
  | { kind: 'cut'; delay?: number }
  | {
      kind: 'wind';
      windMode: 'starry' | 'vortices' | 'tide' | 'trade' | 'gather' | 'still';
      duration?: number;
      delay?: number;
    };

export type NodeTransitionConfig = {
  /** Override for entering (absent in A -> present in B). Undefined = inherit from parent. */
  enter?: PhaseTransitionOverride;
  /** Override for exiting (present in A -> absent in B). Undefined = inherit from parent. */
  exit?: PhaseTransitionOverride;
  /** Override for staying & transforming (present in both A and B). Undefined = inherit from parent. */
  change?: { kind: string; values: Record<string, number | string | boolean> };
};
```
Stored cleanly in `BookDocument` (`entity.transition` for node-level default, `hold.transition` for per-State override) and compiled into `change.js`'s `byEntity` map at tap time — fully undoable, replayable, and persisted in the existing op-log!

---

## 5. Open Decisions to Settle Before Implementing

1. **Default Render Module feel (`Currents`, `Tide`, `Omono`, etc.):** Switch the default transition from `Ease In Out` to **`Smooth` (critically-damped spring, `Duration + Bounce`)**, keeping `Ease Out` / `Ease In Out` / `Linear` available as secondary options?
2. **`River` / `Whirl` / `Burst` + Entity `Fade` / `Cut` (Crack #1):** Carve overridden entities out of the shared river pool in `change.js` so `Boat: Fade in Place` keeps working even if Canvas is switched to `River`? *(Recommended: yes — prevents silent surprises.)*
3. **Entity Timing default:** When an entity overrides its transition style (e.g. `Boat → Fade in Place`), keep `Duration` on **`Inherit`** by default (matching Canvas pacing) with an optional `Delay` + custom `Duration` toggle? *(Recommended: yes.)*
4. **Persistence granularity:** Store entity transition overrides on the entity (`book.entities[id].transition` for all States) and on the hold (`scene.holds[id].transition` for a single State), matching how `palette` / `dots` already cascade in `BookDocument`? *(Recommended: yes — 100% native to `BookDocument`.)*
