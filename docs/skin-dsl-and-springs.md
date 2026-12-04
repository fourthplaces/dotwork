# Dotwork Unified Skin DSL, Render Graph & Analytic Springs (`dotwork.skin/v1`)

> **Goal:** Lock down the minimal, orthogonal Lego-block primitives for the entire Dotwork + LayerThing + Brushwork ecosystem before Rust implementation (`libs/rust/dotwork-schema`, `dotwork-eval`, `dotwork-shader`) cements the IR.
>
> **Companion Specs:**
> - [unified-engine-and-designers-plan.md](unified-engine-and-designers-plan.md) — Monorepo architecture, Cargo crates, and macOS/Web designer shells.
> - [export-and-player-api.md](export-and-player-api.md) — Closed `.dotwork` bundle format (`skin + config + baked`), 4-stage compile pipeline, and consumer player APIs.
> - [dotwork-transitions-and-natural-motion.md](dotwork-transitions-and-natural-motion.md) — Natural motion philosophy and `Node → States → Enter / Change / Exit` UI.
> - [studio-host-and-swift-ffi.md](studio-host-and-swift-ffi.md) — Portable Rust `DotworkStudio` host and verified Swift 6 FFI bridge.

---

## 1. The 6 Orthogonal Primitives (+ 1 Authoring Container)

Every artwork in the ecosystem — a single-shader LayerThing look (`Specks`, `Tide`, `Currents`), a multi-pass finishing chain (`Brushwork → RisoPrint → PaperGrain`), a feedback simulation, an editorial poster with live typography, or a 12-scene Brushwork storybook — compiles into **one canonical IR** built from **6 orthogonal runtime primitives**:

```mermaid
flowchart TB
    subgraph Skin["dotwork.skin/v1 — One Canonical IR"]
        direction TB
        Slots["1. Slots<br/>Typed Medium Inputs<br/>image · mask · text · video · data · surface"]
        Params["2. Params (Dials)<br/>Typed Tunable Controls<br/>number · color · bool · choice · seed · vec2<br/>+ semantic role, sweet bounds, cost stage"]
        Signals["3. Signals<br/>External World Inputs<br/>continuous Drivers (scroll, pointer, aspect)<br/>+ discrete Cues (tap, next, crossing)"]
        States["4. States, Layers &amp; Scenes<br/>Parallel state-machine layers<br/>+ first-class Scenes (named param + state snapshots)"]
        Passes["5. Passes (Executable DAG)<br/>prepare (AI/ML) → bake (CPU/GPU) → live (60/120fps)<br/>wgsl · brushwork · overlay · skin-ref · web-frame"]
        Transitions["6. Transitions<br/>Cascading Enter / Change / Exit<br/>Analytic Velocity Springs · Fluid Wind / River"]
    end

    Board["Authoring Container Only: Board (.layerthing)<br/>Spatial workbench of live skin instances for rolling &amp; comparing.<br/>Never required by @dotwork/player or DotworkPlayer."]

    Board -.->|"instantiates &amp; overrides"| Skin
    Slots --> Passes
    Params --> Passes
    Signals --> States
    States --> Transitions
    Transitions --> Passes
```

### Why These 6 Eliminate All Vocabulary Overlap

| Old Duplicate Terms | Unified Primitive in `dotwork.skin/v1` | Rule |
|---|---|---|
| `Look` / `RenderModule` / `Skin` / `Book` | **`Skin`** | One canonical recipe type. `look.json` and `module.json` decode into `Skin` at the edge in `dotwork-schema`. |
| `Dial` (`sweet`) / `Param` (`press.policy`) | **`Param`** *(UI label: "Dials" in LayerThing)* | One schema carrying `min`/`max`/`step`, `sweet`, `role`, `cost`, `unit`, `wrap`. |
| `Preset` (in `module.json`) / board canvas hack (in iOS `PlayerDemo`) / `Scene` (in Brushwork) | **`Scene`** | First-class inside `Skin.scenes[]` — a named snapshot of base `params` + layer `states` + optional Brushwork entity visibility/transforms. |
| `Input` (`trigger`/`number`/`choice`/`bool`) / `Driver` / `Cue` | **`Signal`** (`driver` or `cue`) | Continuous values (`number`/`vec2`/`bool`/`choice`) are **drivers**; one-shot pulses (`trigger`) are **cues**. |
| `graph.json` (cosmetic UI layout) / `RenderDocument` DAG | **`Pass` DAG** (`passes[]` + `edges[]`) | One executable graph that *also* drives the Designer's `⌥⌘G` Graph View (legacy `graph.json` remains supported as layout-only metadata). |
| `Spice` / `libs: ["lt::noise"]` | **Shader Modules (`use lt::noise`)** | Resolved uniformly from local `<skin>/spices/` → shared `libs/spices/`. |

---

## 2. Canonical Skin Manifest (`skin.json` — `dotwork.skin/v1`)

### 2.1 Ergonomic Design Principle: Small Things Stay Small
A simple single-shader look should **not** require verbose DAG boilerplate.
- If a skin has a single live shader, `passes` can be omitted (or contain 1 entry) — `dotwork-schema` expands it to a 1-node `live` DAG automatically.
- Legacy `look.json` (`format: "layerthing.look"`) and `module.json` (`schema: "render-module/v2"`) remain 100% supported as **edge codecs** into this exact IR, preserving unknown keys for lossless round-tripping.

### 2.2 Complete Schema Overview

```jsonc
{
  "format": "dotwork.skin",
  "version": 1,
  "id": "currents",
  "name": "Currents (Tame Impala)",
  "about": "Flow lines on a tilted plane parted by a chrome ball.",
  "runtimeClass": "sandboxed-gpu",          // "sandboxed-gpu" | "brushwork" | "web-frame"
  "temporal": "continuous",                 // "on-demand" | "continuous"
  "sizes": ["1:1", "4:5", "9:16"],

  // 1. SLOTS — Medium inputs (baked in Stage 1-2 or live in Stage 3)
  "slots": [
    // Example for photo/editorial skins (empty for pure generative looks like Currents):
    // { "id": "source", "kind": "image", "required": true, "accepts": ["scene", "portrait"], "live": false },
    // { "id": "headline", "kind": "text", "default": "CURRENTS", "maxChars": 48, "live": true }
  ],

  // 2. PARAMS — Typed controls with semantic roles, sweet spots, and cost tiers
  "params": [
    {
      "id": "flow",
      "label": "Flow angle",
      "group": "Flow",
      "type": "number",                     // "number" | "color" | "bool" | "choice" | "seed" | "vec2"
      "min": -90,
      "max": 90,
      "step": 1,
      "default": 31,
      "sweet": [15, 40],
      "unit": "deg",
      "cost": "live",                       // "live" (default) | "bake" | "prepare"
      "public": true                        // exposed in Consumer PublicInterface
    },
    {
      "id": "ink",
      "label": "Lines",
      "group": "Ink",
      "type": "color",
      "role": "ink",                        // semantic theme role: ink | paper | accent | chrome | ...
      "default": "#c9a3ea",
      "sweet": ["#c9a3ea", "#a3d5ea", "#eac7a3", "#b9eaa3"],
      "public": true
    },
    {
      "id": "stir",
      "label": "Stir",
      "type": "number",
      "min": 0,
      "max": 1,
      "step": 0.01,
      "default": 1,
      "hidden": true
    }
  ],

  // 3. SIGNALS — External world drivers & cues
  "signals": [
    { "id": "tap", "label": "Stir / Calm", "kind": "cue" },
    { "id": "scroll", "label": "Scroll", "kind": "driver", "type": "number", "min": 0, "max": 1 }
    // Built-in ambient drivers always available to blends/shaders without re-declaring:
    //   aspect (width/height), pointer.x, pointer.y, pointer.down
  ],

  // 4. LAYERS, STATES & SCENES
  "layers": [
    {
      "id": "water",
      "owns": ["stir"],
      "initial": "stirred"
    }
  ],
  "states": [
    { "id": "calm", "layer": "water", "values": { "stir": 0 } },
    { "id": "stirred", "layer": "water", "values": { "stir": 1 } }
  ],
  "transitions": [
    {
      "from": "calm",
      "to": "stirred",
      "layer": "water",
      "when": "tap",
      "motion": { "kind": "spring", "duration": 2.4, "bounce": 0.0 }
    },
    {
      "from": "stirred",
      "to": "calm",
      "layer": "water",
      "when": "tap",
      "motion": { "kind": "spring", "duration": 1.6, "bounce": 0.0 }
    }
  ],
  // First-class Scenes (replaces ad-hoc board-file presets and unifies with Brushwork scenes!)
  "scenes": [
    { "id": "classic", "label": "Currents Classic", "params": {} },
    {
      "id": "cyan-wake",
      "label": "Cyan Wake",
      "params": { "ink": "#a3d5ea", "wake": 0.21, "lines": 132 }
    },
    {
      "id": "amber-dusk",
      "label": "Amber Dusk",
      "params": { "ink": "#eac7a3", "wake": 0.16, "lines": 96 },
      "states": { "water": "calm" }
    }
  ],

  // 5. EXECUTABLE PASS DAG (Prepare -> Bake -> Live)
  "passes": [
    {
      "id": "main",
      "stage": "live",                      // "prepare" | "bake" | "live"
      "kind": "wgsl",                       // "wgsl" | "metal" | "brushwork" | "overlay" | "skin" | "ml" | "web-frame"
      "entry": "shaders/currents.wgsl",
      "uses": ["lt::hash", "lt::noise"],
      "output": { "id": "out", "format": "rgba8_unorm", "scale": 1.0 }
    }
  ],
  "output": "main.out"
}
```

### 2.3 Canonical Number Step & Clamping Rule (Resolving PR #3 Drift)
In PR #3, `module.json` had `ballY: { step: 0.005, default: 0.672 }` while LayerThing's `Dials.clamp` snaps every value to `step` from `min` (which would alter `0.672 → 0.670`).

**Unified rule in `dotwork-eval` & `dotwork-schema`:**
1. **Validation (`dotwork check`):** Emits a clear warning whenever a `number` param's `default` or `sweet` bound is not aligned to `min + k * step` (within `1e-9`), catching misconfigured steps immediately at author time.
2. **Clamping (`Dials::clamp`):** Keeps Tim's exact round-half-away-from-zero step-snap + `[min, max]` clamp + decimal cleanup (`max(decimals(step), decimals(min), decimals(max))`) so LayerThing tests, board persistence, and slider ticks stay 100% deterministic and free of `0.30000000000000004` noise.
3. **Shortest-arc wrapping (`wrap`):** A `number` param may declare `"wrap": 360` (e.g. `camera.yaw`, `angle`). Clamping wraps modulo `[min, max)` instead of hard-clamping at edges, and transitions automatically take the shortest angular path.

---

## 3. Unified Shader & Uniform Contract (`dotwork-shader`)

This eliminates **all** hand-written shader adapters (`demos/currents/outputs/metal/look.metal`), SSA regex hacks (`sync_currents_shader.py`), and `[[user(fake0)]]` Metal workarounds.

### 3.1 One Standard `FrameUniforms` Across Every Backend (48 bytes, std140 & Metal aligned)

```wgsl
struct FrameUniforms {
  resolution: vec2<f32>,      // output pass dimensions in pixels
  backing_scale: f32,         // device pixel ratio (1.0, 2.0, 3.0)
  mm_per_px: f32,             // physical scale (default 0.25)

  ambient_secs: f32,          // continuous clock (rate eases/holds at current value when paused or calm == 1 — NEVER snaps to 0)
  cue_secs: f32,              // seconds since last cue/input
  transition_secs: f32,       // active transition elapsed seconds
  calm: f32,                  // 0.0 normal, 1.0 reduced-motion calm (eased rate cue; host holds ambient_secs)

  aspect: f32,                // resolution.x / resolution.y
  y_sign: f32,                // +1.0 on WebGL2/GLES3, -1.0 on Metal/WebGPU/Vulkan
  frame_index: u32,           // monotonic frame counter (for feedback / TAA / dithering)
  _pad0: u32,
};
```

**Why `y_sign` is a killer simplification:**
The `dotwork-shader` prelude provides one built-in derivative helper:
```wgsl
fn lt_dpdy(v: f32) -> f32 { return dpdy(v) * frame.y_sign; }
fn lt_grad(v: f32) -> vec2<f32> { return vec2<f32>(dpdx(v), dpdy(v) * frame.y_sign); }
```
- `uv` is **always `(0, 0)` top-left, `(1, 1)` bottom-right** on every backend (Metal, WebGL2, WebGPU, GLES3, Vulkan).
- `lt_grad(v)` produces **bit-equivalent screen-space bevel lighting** on Metal, WebGL2, WebGPU, and Android with **zero** post-compile regex patching!

### 3.2 Compiler-Generated `Params` Struct & Zero-Drift Packing Layout
Authors **never** hand-write `struct Params` or manually align `_pad0_` fields.
1. `dotwork-shader` reads `Skin.params` (for a pass) and generates `struct Params` in WGSL with deterministic **std140-compatible alignment** (valid simultaneously in WGSL, Metal MSL, and GLSL ES 3.00 UBOs):
   - `number`, `bool`, `choice` → `f32` (4-byte aligned)
   - `vec2` → `vec2<f32>` (8-byte aligned)
   - `color`, `seed` → `vec4<f32>` (16-byte aligned; RGBA in `0..1` sRGB; seed = 4 FNV-1a 64-bit 16-bit lanes)
   - Trailing pad to 16-byte multiple.
2. `dotwork-shader` emits a `PackedLayout` table (`[(param_id, byte_offset, kind)]`) alongside the compiled shader artifact (`ShaderBundle`).
3. **Every runtime packs from `PackedLayout`:**
   - Rust `dotwork_canvas_pack_params(studio, board, canvas, pass, out_bytes, cap)` writes straight into `MTLBuffer.contents()` (macOS/iOS), `Float32Array` (WebGL2/WebGPU), or `ByteBuffer` (Android) at **0.3 µs/frame**.
   - **Reordering or adding a param in `skin.json` can NEVER cause silent zero-init or offset drift**, because `struct Params` and `PackedLayout` are emitted together from the exact same `ShaderBundle` hash!
   - **Legacy LayerThing Metal looks (`kind: "metal"`):** Continue using `LTFrame` + `LTDials` (`float4` per dial) through the exact same `PackedLayout` mechanism (`packing: "float4_per_dial"`), with the pipeline storing `(pipeline_state, compiled_layout)` as an atomic pair so a failed live reload can never mismatch buffer layout (fixing PR #3 Finding #2 by construction).

### 3.3 Proper Naga Binding Map (No More `[[user(fake0)]]`)
When compiling WGSL → Metal MSL in `dotwork-shader`, configure Naga's `msl::Options::per_entry_point_map` explicitly:
- `@group(0) @binding(0)` (`FrameUniforms`) → Metal `[[buffer(0)]]`
- `@group(0) @binding(1)` (`Params`) → Metal `[[buffer(1)]]`
- `@group(0) @binding(2 + 2*k)` (`texture_2d<f32>`) → Metal `[[texture(k)]]`
- `@group(0) @binding(3 + 2*k)` (`sampler`) → Metal `[[sampler(k)]]`

Result: Naga emits **directly compilable** `vs_main` + `fs_main` Metal MSL, GLSL ES 3.00 (WebGL2 + Android GLES3), SPIR-V (Android Vulkan), and WGSL (WebGPU) from **one single `.wgsl` source file** — zero Python sync scripts, zero Swift/C++ wrapper glue.

---

## 4. Executable Multi-Pass DAG, Feedback & Sub-Skin Composition

### 4.1 Multi-Pass Chain + Feedback (Ping-Pong) + Sub-Skins
All 4 pipeline stages live in the **exact same `passes[]` + `edges[]` DAG**, tagged by `stage: "prepare" | "bake" | "live"`:

```mermaid
flowchart LR
    subgraph S0["Stage 0 · Medium Slots"]
        Doodle["slot: doodle (image)"]
        Title["slot: headline (text)"]
    end

    subgraph S1["Stage 1 · Prepare (AI/ML)"]
        Cutout["pass: cutout<br/>kind: ml · op: foreground-cutout<br/>hash(doodle)"]
    end

    subgraph S2["Stage 2 · Bake (CPU/GPU)"]
        Dots["pass: paint-bake<br/>kind: brushwork-bake<br/>hash(doodle, cutout, density)"]
    end

    subgraph S3["Stage 3 · Live (60/120fps)"]
        Paint["pass: paint<br/>kind: brushwork<br/>out: rgba16f @ 1.0x"]
        Text["pass: title<br/>kind: overlay<br/>out: rgba8 @ 1.0x"]
        Riso["pass: finish<br/>kind: skin (ref: riso-print)<br/>roles: { ink: $root.ink }"]
    end

    Doodle --> Cutout
    Doodle --> Dots
    Cutout --> Dots
    Dots --> Paint
    Title --> Text
    Paint -->|"source"| Riso
    Text -->|"overlay"| Riso
```

### 4.2 Pass Kinds — Compile-Time Flattening (7 Authoring Kinds → 3 Runtime Player Passes)

Authoring manifests can declare rich composition (`skin`) and Stage 1 AI/ML (`ml`) steps, **but `dotwork compile` flattens them before writing `.dotwork`**. As a result, every native Consumer Player (Web, Apple Metal, Android GLES3/Vulkan) executes **only 3 runtime pass primitives** (plus the sandboxed `web-frame` legacy escape hatch):

| Authoring `pass.kind` | Stage | Compiled `.dotwork` Runtime Pass | Runs On |
|---|---|---|---|
| `wgsl` / `metal` | `bake` or `live` | **`shader`** (fullscreen GPU pass, optional `feedback: true`, `rgba8` / `rgba16f`) | Web, macOS, iOS, Android |
| `brushwork` | `bake` + `live` | **`brushwork`** (instanced painterly dot-field + backplate pass) | Web, Apple, Android |
| `overlay` | `live` | **`overlay`** (declarative typography/vector alpha texture: CoreText / Canvas2D / Skia) | Web, macOS, iOS, Android |
| `skin` *(compile-time only)* | any | *(inlined/flattened into parent `shader` / `brushwork` / `overlay` passes with wired `$root` roles)* | Compiler only — 0 player complexity |
| `ml` *(compile-time only)* | `prepare` | *(executed by local Core ML or `dotwork serve`, baked into static `image`/`mask` `Slot`)* | Compiler only — 0 player complexity |
| `web-frame` *(legacy escape hatch)* | `live` | **`web-frame`** (sandboxed `WKWebView` or `<iframe>` for HTML/CSS looks like `Pop`/`Poster`) | macOS, Web |

### 4.3 Concrete Pass Features (Only What's Needed, Zero Bloat)
- **Intermediate formats & scaling:** Each GPU pass declares `output: { format: "rgba8_unorm" | "rgba16_float", scale: 1.0 | 0.5 | 0.25 }`. `rgba16_float` preserves HDR headroom between passes before final tone-mapping.
- **Feedback / Ping-Pong buffers (`feedback: true`):** Declaring `"feedback": true` on a `live` GPU pass automatically allocates a double-buffered pair `(A, B)` and binds last frame's output to `@binding` slot `prev` (cleared to transparent black on `clock == 0` / reset). Reaction-diffusion, fluid advection, and trails become 1-line declarations.
- **Sub-skin role & param composition (`kind: "skin"`):**
  ```jsonc
  {
    "id": "finish",
    "stage": "live",
    "kind": "skin",
    "ref": "skins/riso-print",
    "slots": { "source": "paint.out", "overlay": "title.out" },
    "roles": { "ink": "$root.ink", "paper": "$root.paper" },
    "expose": {
      "grain": "finish.grain",
      "misregister": { "as": "printShift", "sweet": [0, 2.5] }
    },
    "pin": { "halftoneMode": "round" }
  }
  ```
  - Roles bind cleanly (`$root.ink`) so re-theming the outer artwork updates every composed sub-skin automatically.
  - Child params are pinned by default unless explicitly promoted via `expose`, keeping the composite `PublicInterface` clean and collision-free.
  - **Caching rule:** If every upstream input to a `bake` or `prepare` pass has an unchanged content hash, `dotwork compile` reuses the cached artifact in 0 ms; if a live `skin` node's upstream is static (no live signals/animation), `dotwork compile --production` can optionally fold it into Stage 2!

---

## 5. Analytic Velocity-Preserving Springs & Unified `Enter/Change/Exit` Cascade

### 5.1 Reconciling Pure O(1) `StateMachine(t)` With Real Physics Springs
LayerThing's `StateMachine.evaluate(look, inputs, events, time, base, carry)` has two huge strengths:
1. It is a **pure mathematical function** of time — identical at 60Hz, 120Hz, variable refresh, scrubbed playback, and headless `render(time:)`.
2. Using `StateRun` (`epoch + carry`), evaluation is **O(1)** even across hours of uptime.

Its one limitation (observed in `StateMachine.swift:476, 675`) is that `spring(bounce)` is currently a 1D curve `f(t)` that discards velocity (`v = 0`) on mid-flight interruption.

**Fix:** Represent every moving scalar (number, angle, or each color channel) in `StateMachine.Carry` by its **closed-form damped harmonic oscillator state** — still 100% pure, still O(1), zero fixed-timestep simulation loops, and **exact velocity continuity across arbitrary interruptions**.

### 5.2 Exact Closed-Form Spring Equations (`dotwork-eval`)

Given perceptual **duration** $T > 0$ (seconds) and **bounce** $b \in (-1, 0.95]$:

1. **Perceptual → Physical parameters (matching Apple WWDC 2023 `Spring(duration:bounce:)`):**
   $$\omega_0 = \frac{2\pi}{T}, \qquad \zeta = \begin{cases} 1 - b & \text{if } b \ge 0 \quad (\text{critically damped or bouncy}) \\ \dfrac{1}{1 + b} & \text{if } b < 0 \quad (\text{overdamped / viscous}) \end{cases}$$

2. **State at transition start $t = 0$:**
   Initial displacement $d_0 = x_0 - x_{\text{target}}$ (shortest-arc wrapped if `param.wrap` is set) and initial velocity $v_0$ (inherited directly from the interrupted spring, or `0` from rest).

3. **Exact analytic evaluation at any elapsed time $t \ge 0$:**

   - **Critically damped ($\zeta = 1$, `Smooth` default):**
     $$A = d_0, \quad B = v_0 + \omega_0 d_0, \quad e = e^{-\omega_0 t}$$
     $$d(t) = (A + B t)\, e, \qquad v(t) = \big(B - \omega_0(A + B t)\big)\, e$$

   - **Underdamped ($0 < \zeta < 1$, `Snappy` / `Bouncy`):**
     $$\omega_d = \omega_0\sqrt{1 - \zeta^2}, \quad A = d_0, \quad B = \frac{v_0 + \zeta\omega_0 d_0}{\omega_d}, \quad e = e^{-\zeta\omega_0 t}$$
     $$d(t) = e\big(A\cos(\omega_d t) + B\sin(\omega_d t)\big)$$
     $$v(t) = e\Big((B\omega_d - \zeta\omega_0 A)\cos(\omega_d t) - (A\omega_d + \zeta\omega_0 B)\sin(\omega_d t)\Big)$$

   - **Overdamped ($\zeta > 1$, heavy/viscous):**
     $$\gamma = \omega_0\sqrt{\zeta^2 - 1}, \quad r_1 = -\zeta\omega_0 + \gamma, \quad r_2 = -\zeta\omega_0 - \gamma$$
     $$C_1 = \frac{v_0 - r_2 d_0}{r_1 - r_2}, \quad C_2 = d_0 - C_1$$
     $$d(t) = C_1 e^{r_1 t} + C_2 e^{r_2 t}, \qquad v(t) = C_1 r_1 e^{r_1 t} + C_2 r_2 e^{r_2 t}$$

   Then $x(t) = x_{\text{target}} + d(t)$ (wrapped if modular; clamped to $[0, 1]$ per channel for color opacity/RGB).

4. **Deterministic settle condition (so idle canvases stop ticking):**
   Let `span` be `max(1e-6, param.max - param.min)` (or `1.0` for color channels / unbounded numbers). The spring is **at rest** (snapped to $x_{\text{target}}, v = 0$) as soon as:
   $$\big(|d(t)| \le 10^{-4}\cdot\text{span} \;\land\; |v(t)| \le 10^{-3}\cdot\frac{\text{span}}{T}\big) \quad \lor \quad e^{-\zeta\omega_0 t} < 10^{-5}$$

5. **Mid-flight interruption at $t = t_{\text{cut}}$:**
   Compute $(x(t_{\text{cut}}), v(t_{\text{cut}}))$ in O(1), construct the new spring with $d_0 = x(t_{\text{cut}}) - x_{\text{target,new}}$ and $v_0 = v(t_{\text{cut}})$, and reset `began = t_cut`.
   - **Backward compatibility:** Legacy LayerThing `look.json` files specifying `"curve": "spring(0.4)"` with `duration` continue to pass every single vector in `Bridge/states.vectors.json` by decoding `look.json`'s `"curve": "spring(...)"` to `Motion::LegacyCurveSpring` (exact existing formula) while `dotwork.skin/v1` `"motion": { "kind": "spring", "duration": ..., "bounce": ... }` uses the analytic velocity-carrying `Motion::PhysicalSpring`!

### 5.3 Unified `MotionSpec` & Recursive `Enter / Change / Exit` Tree Cascade

One `MotionSpec` enum covers **both** scalar/shader skins and Brushwork painterly books:

```rust
pub enum MotionSpec {
    Inherit,
    Cut,
    Spring { duration: f64, bounce: f64, delay: f64 },          // Smooth (0.55, 0), Snappy (0.35, 0.15), Bouncy (0.6, 0.35)
    Curve  { curve: CubicOrLinear, duration: f64, delay: f64 }, // easeOut, easeIn, easeInOut, cubic(...), linear
    Fluid  { field: FluidField, duration: f64, delay: f64 },    // starry | vortices | tide | trade | gather | still | river | whirl | burst | fade | morph
    Path   { path_id: String, spread: f64, stagger: f64, duration: f64, delay: f64 },
}

pub struct TransitionSlots {
    pub enter: MotionSpec,   // absent in A, present in B (defaults to Inherit)
    pub change: MotionSpec,  // present in both A and B   (defaults to Inherit)
    pub exit: MotionSpec,    // present in A, absent in B (defaults to Inherit)
}
```

**Single resolution function shared by LayerThing layers, multi-pass nodes, and Brushwork entity trees:**
```text
resolve_motion(node, target_scene_or_state, phase):
  1. node.state_overrides[target][phase]   (if != Inherit)
  2. node.transitions[phase]               (if != Inherit)
  3. resolve_motion(node.parent, target, phase)   (if parent exists)
  4. skin.default_transitions[phase] ?? skin.default_transitions.change
```

**Crisp rule for Triggered vs. Scrubbed motion:**
- **Triggered transitions** (`cue`, `state` change, `scene` switch): evaluated with `MotionSpec` (`PhysicalSpring` carrying live `(x, v)`, or `Fluid` with `turn.under` position inheritance).
- **Scrubbed drivers** (`blend` layer bound to `scroll` / `pointer` / `aspect`): evaluated **deterministically** as a pure function of `u ∈ [0, 1]` (never accumulating irreversible wall-clock drift), with an optional `PhysicalSpring` *input follower* on the driver value itself for buttery scroll inertia!

---

## 6. How All Pieces Snap Together (Verification Matrix)

| Capability | Which Primitive Handles It | Zero-Special-Case Check |
|---|---|---|
| Legacy LayerThing looks (`Specks`, `Tide`, `Screen`, `Pop`, `Poster`) | Edge codec `look.json → Skin` (`passes[0].kind = metal \| web-frame`) | Exact `states.vectors.json` parity; existing `.layerthing` boards untouched |
| `Currents` on macOS, iOS, Android, Web | `Skin` with 1 `wgsl` pass + 3 `scenes` + `water` layer + `lt_grad` (`y_sign`) | Kills `sync_currents_shader.py`, `look.metal`, and `currents.layerthing` preset smuggling |
| `Brushwork → RisoPrint → PaperGrain` | 3-pass `Skin` DAG (`brushwork` → `skin(riso)` → `wgsl(grain)`) | Shared `$root.ink`/`$root.paper` roles; `bake` passes hash-cached |
| Editorial Poster with live `headline` on iOS/Android/Web | `overlay` pass → `wgsl` finish pass (`runtimeClass: "sandboxed-gpu"`) | Crisp native typography without dropping into `web-frame` / WebKit |
| Fluid / Reaction-Diffusion / Trails | `wgsl` pass with `feedback: true` | Automatic ping-pong FBO/MTLTexture pair bound to `prev` |
| Rapidly clicking `Scene A → B → C` or `Stir / Calm` | Analytic `PhysicalSpring` `(x, v)` in `StateMachine.Carry` | Pure O(1) evaluation, zero snaps, zero fixed-timestep drift |
| Cross-platform mobile export (iOS Metal + Android GLES3/Vulkan) | Single `.dotwork` bundle + Naga bindings (`dotwork-shader`) + `dotwork-ffi` (XCFramework + Android JNI `.aar`) | One `.dotwork` file runs everywhere with zero platform forks |

---

## 7. Adversarial Pressure Test — 8 Real Cracks Found & Resolved

Before freezing `dotwork.skin/v1`, we stress-tested the unified 5-document architecture against actual repo code (`libs/particle-shapes`, `libs/render-host`, PR #3 macOS/iOS LayerThing) and mobile/multi-pass targets. Eight real cracks surfaced — each now has an explicit contract rule:

| # | Pressure-Test Failure Mode | Crack Caught | Resolution (Locked Into Spec) |
|---|---|---|---|
| **1** | **Brushwork on iOS / Android vs. Web** | `libs/particle-shapes` is 52 JS files (WebGL2 only), while `libs/rust/dotwork-brushwork` is an early `wgpu` prototype. Claiming Brushwork `.dotwork` bundles run natively everywhere today would silently fail on mobile or fork two engines. | Every `.dotwork` declares explicit `capabilities: ["wgsl" \| "brushwork-gpu" \| "brushwork-js" \| "web-frame"]`. Native Apple/Android players show clean `poster` + capability error if a bundle needs `brushwork-js` or `web-frame`. Long-term convergence: move Brushwork Stage 2 dot-sampling + Stage 3 GPU rendering into one shared Rust + WGSL `dotwork-brushwork` engine (zero JS/Rust engine fork). |
| **2** | **`Scene` vs. `Layer` States vs. Consumer `params` Overrides** | Switching `cyan-wake` → `classic` could leak prior scene dials, wipe consumer React `params` props, or snap colors abruptly instead of springing. | **4-layer value precedence stack (bottom → top):** (0) Skin defaults → (1) Active `Scene.params` *(sprung via Scene `MotionSpec` on switch, resetting unmentioned scene dials to default)* → (2) Active `StateMachine` layers *(only their `owns[]` dials; switching scenes preserves layers not explicitly named in `Scene.states`)* → (3) Live overrides *(Designer manual edits or React/Swift/Kotlin `params`/`roles` props, yielding to Layer 2 while a state drives that dial)*. |
| **3** | **Color Space & HDR Gamma Mismatches** | LayerThing mixes in sRGB (`states.vectors.json`) and draws `.bgra8Unorm` display-sRGB; modern transitions want OKLab; multi-pass `rgba16_float` bloom breaks if fed gamma-encoded sRGB. | Add `mixSpace?: "srgb" \| "oklab"` on `Skin` (default `"srgb"` for legacy `look.json`, `"oklab"` for `dotwork.skin/v1`) and explicit `colorSpace: "srgb" \| "linear"` per pass (`rgba8_unorm` defaults `"srgb"`, `rgba16_float` defaults `"linear"`). |
| **4** | **Ping-Pong `feedback: true` Under Resize, Freeze & Offline Render** | Resizing changes `prev` texture dimensions; freezing drops VRAM; offline `dotwork render --time 5` can't jump straight to `t = 5` on a stateful feedback sim. | Feedback passes declare `onResize: "clear" \| "resample"` (default `"clear"`) and `warmupFrames?: u32` (stepped deterministically at fixed `dt = 1/60` for `dotwork render` and `poster.png`). Metal `FreezePolicy` pauses ticking while retaining the frozen snapshot cover (and optionally retaining the single `.private` ping-pong texture when small). |
| **5** | **Toggling `calm` (Reduced Motion) Snapping `ambient_secs` to `0`** | Setting `ambient_secs = 0` (or multiplying total `ambient_secs * (1 - calm)` in a shader) violently jumps running wave/flow animations backward to `t = 0`. | Host/evaluator **integrates `ambient_secs` continuously** (`dt * (calm ? 0 : 1)`), holding `ambient_secs` seamlessly at its current value when `calm` activates — zero jump! Also scale `mm_per_px` by `1 / pass.scale` per pass so half-res passes preserve physical scale. |
| **6** | **Single-Pass FFI (`pack_dials_f32x4`) Breaks on Multi-Pass & Std140 `Params`** | `studio-host-and-swift-ffi.md`'s initial `dotwork_canvas_pack_dials_f32x4` assumed one flat `float4` array per canvas. | Replace hot-path packer with **`dotwork_canvas_eval_frame(...)`**: evaluates clocks, springs, and all live passes in one zero-alloc call, writing packed `FrameUniforms` + `Params` bytes straight into a caller-owned arena (e.g. `MTLBuffer.contents()`), returning per-pass byte slices + dirty flags. |
| **7** | **Cross-Architecture Float Drift in Receipts & Hashing** | `exp`/`sin`/`cos` can vary by 1 ULP across arm64, x64, WASM, and Android bionic. | All `seed` hashes and `Roll` PRNG use pure `u64` integer math (FNV-1a + deterministic PRNG); content hashes and `RenderReceipt` hash canonical `StableJSON` quantized values (never raw `f64` bit patterns); springs snap cleanly to exact targets on settle. |
| **8** | **Cross-Platform Mobile Parity (iOS + Android + Web)** | Android (`Kotlin / Jetpack Compose`) wasn't explicitly bound to the same minimal player contract as Web and Apple. | All 3 consumer players share `dotwork-player-core` (WASM on Web, XCFramework on Apple, JNI/UniFFI `.aar` on Android). Each thin native shell implements only 4 pieces: (1) lifecycle pause (`willDeactivate`+`didEnterBackground` on Apple, `ON_PAUSE` on Android, `IntersectionObserver`+`visibilitychange` on Web) + `calm`, (2) GPU pass/feedback executor (Metal / WebGL2+WebGPU / GLES3+Vulkan), (3) `overlay` text rasterizer (CoreText / Canvas2D / Android Canvas), (4) gestures + typed codegen (`dotwork compile --types ts\|swift\|kotlin`). |

---

## 8. Concrete Implementation Order in `libs/rust/` (Lean 4-Crate Workspace)

1. **`libs/rust/dotwork-core`** *(pure, zero-I/O — compiles to WASM, Apple, Android, and Native)*:
   - `skin`: `dotwork.skin/v1` IR + edge decoders for `look.json`, `module.json`, `*.layerthing`, and `BookDocument` + step-alignment validator.
   - `dials`: Exact `clamp`, `overrides`, `seed_floats` (FNV-1a), deterministic `u64` `roll`, and `wrap`.
   - `spring` + `state`: Closed-form analytic `PhysicalSpring` `(x, v)` in `StateMachine.Carry`, shortest-arc `wrap`, recursive `resolve_motion`, plus `LegacyCurveSpring` passing all 8,926 `states.vectors.json` checks.
   - `layout` + `shader`: 48-byte `FrameUniforms` (`y_sign`) + compiler-generated std140 `Params` + Naga Metal/GLSL/SPIR-V/WGSL binding map + `.dotwork` bundle & TS/Swift/Kotlin type codegen.
2. **`libs/rust/dotwork-studio`**: Stateful `WorkspaceHost`, `BoardSession`, Undo, Activity, held-dial deferral, unified `CommandCatalog`, and 4-stage `compile` orchestrator (inlining `kind: "skin"` and running `ml` prepare providers).
3. **`libs/rust/targets/{dotwork-ffi, dotwork-wasm, dotwork-cli}`**: Thin FFI/WASM/CLI wrappers exposing `dotwork_canvas_eval_frame(...)` and regenerating `pkg-reader` (`< 150 KB` gzipped) + `pkg-studio`.
4. **V1 Vertical Slice on `Currents` first:** Compile `currents.dotwork` from `dotwork-core`, run it identically through **one** `DotworkPlayer` (macOS `MetalCanvasHost` + iOS `LayerThingPlayer`) and **one** `@dotwork/player` (Web Studio + embed), and delete `sync_currents_shader.py`, hand-written `look.metal`, and the orphaned WASM blobs.
