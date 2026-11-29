# Review of the Proposed Particle Engine Design

Reviewed against `docs/engine.md`, `docs/engine-acceptance.md`, `docs/particles.md`, `packages/score/src/index.ts`, and `packages/particles/src/picture.js` (as at `origin/main` `4a958cd`).

---

## 1. Verdict

This is **not yet the right abstraction**, though its core intuition—persistent particles pulled toward target forms and pushed by spatial fields—is sound for a stateful storybook. The design's one-sentence claim is clean only because it smuggles four separate engines inside its nouns: a 2D Navier-Stokes fluid solver disguised as a "field," a rigid-body simulator disguised as a "free form," structural soft-body/chain constraints disguised as `hold` and `anchored`, and parallel spatial slot-matching disguised as a "transfer." Committing to that combined stateful GPU architecture throws away the strongest properties of the existing `score` + stateless shader player (instant seeking, cheap AI still capture, cross-device determinism, and easy phone performance) without solving the harder runtime problems it introduces (WebGL2 atomics, chaotic divergence, and multi-second headless replays). Either cut the hidden engines back to an honest, smaller stateful core (replacing the 2D fluid grid with analytic curl-noise + SDF obstacles and running a fixed-rate CPU/WASM simulation for 15k–25k particles), or prove with a prototype that the story actually needs stateful physics more than it needs the instant-seek, vibe-codeable flexibility of the current architecture.

---

## 2. Findings (most serious first)

### Finding 1: The central sentence hides four separate engines inside its vocabulary

**What is wrong.** The design claims one model—*particles held by a thing and pushed by fields*—with one dial (`hold`) unifying loose, soft, and rigid behaviour. That merge does not hold up mathematically or architecturally:

1. **`hold` merges three incompatible mechanics.**
   - *Loose* (`hold = 0`): free advection under fields ($\dot{v} = F/m - \gamma v$).
   - *Soft* (`0 < hold < 1`): a damped spring toward a target point has *two* independent parameters—stiffness $k$ (return speed) and damping $c$ (oscillation vs. smooth settle). One dial forces the engine to hardcode their ratio (either everything looks sluggishly overdamped or everything jiggles). Worse, independent springs to rest positions cannot hold a *structure* together.
   - *Rigid* (`hold = 1`): pushing explicit spring stiffness $k \to \infty$ causes numerical explosion ($\Delta t < 2/\sqrt{k}$), violating `P.6`. So `hold = 1` must be a kinematic pin, not a spring limit. And a *free* rigid body (`T.4`) does not push particles individually at all—it integrates center-of-mass translation, rotation, and torque on the *form* as a single body. There is no smooth interpolation between independent per-particle forces (`hold = 0.5`) and whole-body rigid dynamics (`hold = 1, free`).
2. **`sheet of water` is not a field.** Analytic fields (wind, gravity, swirl, spline flow, plane pull) are stateless $O(1)$ functions of `(pos, t)` in 3D. A 2D fluid solver (`F.5`) is a stateful Eulerian PDE grid (advection, divergence projection, pressure iteration, moving obstacle rasterization, inflow/outflow boundaries) with its own resolution, CFL stability limit, and 3D-to-2D projection layer.
3. **`anchored` soft bodies and `threads` require particle-to-particle constraints.** The design explicitly forbids particles pushing on each other, yet `T.7` (rooted flowers) and `T.5` (threads staying one line through sharp turns) require neighbor coupling or completely different machinery.
4. **Walking (`N.10`) requires skeletal skinning.** Static point clouds cannot morph smoothly between walk poses without scrambling particle correspondence; `packages/particles/src/picture.js` already solves this cleanly with procedural bone capsules (`Body.prototype.seg`, `moveWalker`, `moveQuad`), which is a time-parameterized form generator, not a sequence of static forms.

**Concrete cases.**
- **Flowers in gusting wind (`N.3`, `T.7`):** Suppose a flower is 500 particles anchored at its root `(0, 0)`. Under a horizontal wind field and a per-thing `hold` spring, every particle above the root is pushed sideways equally; the stem shears straight off the root instead of bending in an arc. Even scaling `hold` by height stretches the petals horizontally rather than rotating the stem around its base. `N.3` does not follow from the stated parts.
- **Hand parting mist (`N.11`, `T.6`):** `T.6` says *"A thing can block fields. Flow goes around it whatever its outline."* That only works for the 2D `sheet of water`. Mist is a 3D drifting cloud with no water sheet. A moving hand cannot part mist unless it acts as a moving **repulsive collider** (like `holes` in `picture.js`), or the mist is forced onto a 2D fluid grid with moving-boundary injection.
- **Leaf on a stream (`N.4`, `T.4`):** Requires integrating fluid force and torque across the leaf's area to update a 6-DOF rigid body transform—a second physics engine.

**What to change.**
- **Drop the 2D Eulerian `sheet of water` from the core engine.** Replace it with **3D analytic curl-noise modulated by obstacle Signed Distance Fields (SDFs)** (Bridson et al., SIGGRAPH 2007). This produces incompressible flow that speeds through gaps, parts smoothly around arbitrary 2D or 3D obstacles, and sheds eddies behind them—with zero grid memory, zero FBO solver passes, zero CFL instability, and 3D support for both rivers (`N.2`) and hands in mist (`N.11`).
- **Make `hold` mean one honest thing:** critically damped return-time (in seconds) toward a particle's target slot, scaled by a **per-particle weight** `w ∈ [0, 1]` supplied by the form (e.g., `w = 1` at a flower's root, lower at the tip, plus an optional kinematic bend deformation driven by sampled wind at the stem).
- **Replace general rigid bodies (`T.4`) with a 15-line massless advected frame** for floating objects: sample the velocity field at the form's center for translation and local curl/velocity-tangent for rotation. Explicitly declare rigid-rigid collision and stacking out of scope.
- **Implement `thread` (`T.5`) as a 1D trail ring-buffer** (head moves along a path or wanders; particle `i` targets the head's position at arc-length offset `i * ds`). No particle-to-particle solver needed, and sharp turns stay one clean line.
- **Treat forms uniformly as a time/phase function `sample(slot, phase) -> { pos, weight, look }`.** That cleanly abstracts static shapes, matched morphs, trail ribbons, procedural animals (like `picture.js`), and future skinned 3D models behind one interface.

---

### Finding 2: Acceptance criteria contradict one another at three core seams (plus full criteria audit)

**What is wrong.** Several central criteria cannot all be true at the same time:

1. **`P.3` + `S.1`/`S.3` directly contradict `B.6` + `B.7`.**
   - `S.1` says loading a scene never resets anything and steals nearest background particles; `S.3` says jumping from any scene at any moment obeys `P.3` (no position jumps).
   - `B.6` says the same scene from its start with the same clock gives the same picture each time; `B.7` seeks to the middle of a scene by replaying from that scene's start.
   - **Contradiction:** If Scene B inherits whatever positions and velocities Scene A left behind (`S.1`, `S.3`), Scene B's state at `t = 2s` depends on the entire prior history of the session. Either live playback does *not* satisfy `B.6` (and scrubbing with `B.7` visually jumps to the canonical trajectory, violating `P.3`), or scenes cannot preserve prior velocity/positions on load.
2. **`V.5` directly contradicts `V.6` under `P.1`.**
   - `P.1` fixes the pool at size $N$. `V.5` spends the pool dynamically on whatever is in view. `V.6` demands that when two things share the screen, neither visibly thins because of the other.
   - **Contradiction:** By the pigeonhole principle, if Thing A uses the available pool when alone on screen, Thing B arriving *must* thin A (or starve B). The only way neither thins is if Thing A never greedily took the whole pool—i.e., things declare **fixed target counts/densities** and leave unused headroom in `reserve`.
3. **`B.8`, `B.9`, `P.3`, and `V.4` contradict one another.**
   - After a 60-second tab hide during audio playback, `B.9` forbids lurching to catch up, while `B.8` demands the same scene at the same clock moment across devices (and audio sync requires matching the spoken word). If you don't catch up, visuals drift 60 seconds behind the voice; if you jump ahead via `B.7`, particles jump (violating `P.3`).
   - Likewise, `V.4` (never cut anything off on a vertical phone) zooms the camera 2×–3× farther out on portrait phones than on desktop, changing what is "in view," which changes `V.5` frustum wake/sleep boundaries, which violates `B.8` (same scene at the same moment on phone and laptop).

**Concrete case.** A reader on a phone pauses or backgrounds the browser mid-way through `N.14` (the journey), or scrubs the audio bar from "rain" to "ledge" (`0:15` to `0:45`). Under the current rules, there is no valid engine behaviour: seeking either teleports every particle (breaking `P.3`) or plays 30 seconds of fast-forward chaos (breaking `B.9`) or diverges from `B.6`.

**What to change.**
- **Separate *canonical timeline state* from *live transition blending*.** Explicitly scope `B.6` and `B.7` to canonical replay (used for Studio stills, deterministic tests, and audio scrubbing, where an explicit seek is allowed to cross-fade instead of flying particles across 40 seconds of history). Scope `P.3` to *awake, visible particles during continuous playback* (exempting waking from `reserve` and explicit user scrubbing, which cross-fades).
- **Drop greedy view-spending (`V.5`) in favour of explicit per-thing particle budgets** (see Finding 8, Point 1) so `V.6` holds automatically whenever total scene budget $\le N$.
- **Decide tab-hide policy explicitly (`B.9`):** pause the scene clock on tab hide (already matches pausing audio), and if the host jumps the audio clock by $> 1\text{s}$, fade-reset to the new checkpointed state rather than pretending `P.3` can bridge a 60-second gap.
- **Decouple simulation bounds from camera aspect ratio** so `V.4` framing never alters simulation physics (`B.8`).

#### Criterion-by-criterion audit (`docs/engine-acceptance.md`)

| Criterion | Checkable as written? | Contradicts another? | Follows from parts or needs special case? |
| --- | --- | --- | --- |
| **P.1** Fixed pool | Yes | Tensions with V.5+V.6 | Follows |
| **P.2** Single owner; background & reserve | Yes | No | Follows |
| **P.3** Position never jumps | Partly (needs speed-cap & visibility qualifier) | Contradicts M.2/V.5 (wake from reserve), B.7 (seek), B.9 (resume), T.1 (`hold=1` snap) | Needs explicit speed clamp + exemption for waking asleep particles and user seek |
| **P.4** Reserve not drawn; faded entry/exit | Yes | No | Needs per-particle fade state/timer (missing from particle state list in `engine.md`) |
| **P.5** Over-budget spreads "evenly" | Ambiguous ("evenly" vs. "proportionally") | Tensions with V.6 | Follows once defined as proportional scaling |
| **P.6** All numbers always finite | Yes (on CPU); hard to guarantee on mobile GLSL | No | Needs explicit clamp/NaN guards and stable integrator (or XPBD); stiff springs violate it |
| **T.1** One `hold` dial: loose/soft/rigid | No (undefined damping & rigid transition) | Tensions with T.4, T.7, P.6 | **Special cases**: rigid free bodies & stiff pins cannot be explicit spring limits |
| **T.2** Forms: shape/image/words/solid/thread/none | Yes | No | **Special case**: `thread` is a dynamic trail/chain, not a static form |
| **T.3** Form turns, travels, grows, morphs | Morphing is underspecified (point correspondence) | No | **Special case** for clean morphing (needs matched point indices / morph targets) |
| **T.4** Free form drifts & turns in flow | Yes | Tensions with T.1 | **Special case**: rigid-body or advected-frame simulation |
| **T.5** Thread stays one line through sharp turns | Yes | Tensions with field pushes on members | **Special case**: trail ring-buffer or distance constraints |
| **T.6** Thing blocks fields, any outline | **Not checkable in general** (only defined for 2D water sheet) | No | **Major special case**: requires obstacle SDF or rasterized watertight mask (not raw particle dots) |
| **T.7** Anchored at point or edge (flower root) | Yes | No | **Special case**: bending deformation or soft-body rod; spring-to-rest shears |
| **T.8** Materials (water, steam, smoke, wind, sand) | Partially (`sand` unimplementable) | Contradicts "no particle-particle forces" for `sand` | `sand` needs granular/surface collision; others are valid presets |
| **T.9** Look varies across members | Yes | No | Follows (needs per-slot look attributes; misses per-particle temporal twinkle) |
| **T.10** Look changes over beat ("how solid") | "how solid" is undefined (blending mode?) | Additive blending (as in `picture.js`) cannot render opaque/dark solids | Needs alpha vs. additive blend rule |
| **F.1** Field extent & catch factor | Ambiguous (per-field-kind or per-field-instance?) | No | Follows if per-field-instance or tagged |
| **F.2** Fields add up | Yes | No | Follows |
| **F.3** Gusting wind (time & space) | Yes | No | Follows (3D curl/simplex noise) |
| **F.4** Flow along drawn path | Yes | No | Follows (closest-point tangent + centering pull on polyline/spline) |
| **F.5** 2D water sheet tilted anywhere in 3D | Yes | Tensions with B.7 (replay time), B.6 (determinism) | **Major special case**: full 2D Eulerian Navier-Stokes solver + 3D projection |
| **F.6** Flat is a plane field; turning off returns depth | **Bug**: loose particles lose their $z$ once flattened | No | Depth only returns if a 3D form pulls them back out |
| **F.7** Background uses same machinery | Yes | No | Follows |
| **F.8** Swirl about point or line | Yes | No | Follows (note: radial point attractor/repeller is missing) |
| **M.1** Transfer modes (all/rate, anywhere/place/arrival) | Yes | M.1 "at a place" needs moving-emitter support | Bundles 3 distinct mechanisms (see Finding 4) |
| **M.2** Reserve → place at rate (fountain) | Yes | Contradicts M.7 (reserve has no valid pos/vel) | Special case: initializes position, velocity, age |
| **M.3** Cloud → rain at rate; cloud thins | Yes | Tensions with B.5 (looping beats) | Follows |
| **M.4** On arrival, join & take place in form | Underspecified ("reaching", full form, ties) | Breaks WebGL2 (no atomics) & B.6 (race conditions) | **Major special case**: spatial trigger + slot reservation |
| **M.5** Explosion: all at once + push | Yes | Sneaks a radial impulse outside Fields | Special case (one-shot radial force) |
| **M.6** Dissolve to reserve by age or region | Yes | No | Needs spatial predicate + fade-out before sleeping |
| **M.7** Transferred particle keeps pos & vel | Yes | Contradicts M.2 (waking from reserve) | Restrict to awake-to-awake transfers |
| **M.8** Split thing into several things | Underspecified (random? spatial? continuous?) | No | Needs split rule (by region, index, or random share) |
| **B.1–B.4** Beats, timing, interruption | Yes (missing spatial/physics triggers) | B.3 makes `stages` redundant with `beats` | Follows |
| **B.5** Loop beats (walk cycle) | Yes | Awkward with stateful transfers (draining cloud) | Follows for property/form cycles |
| **B.6** Deterministic stills | Vague ("closely enough"); fails across GPUs on chaotic fluid | Contradicts S.1/S.3 during live playback | Needs fixed $\Delta t$, seeded PRNG, and deterministic CPU/WASM or non-chaotic sim |
| **B.7** Replay from start in <1s | Yes (measurable) | Fails on long scenes with F.5 fluid sheet on phones | **Special case**: needs state checkpoints (or dropping fluid grid) |
| **B.8** Frame-rate independent; phone = laptop | Yes | Contradicts V.4+V.5, B.9, and GPU float drift | Needs fixed $\Delta t$ + viewport-independent sim |
| **B.9** Tab hidden 1 min: carries on calmly | Yes | Contradicts B.8 & audio sync | Needs explicit pause/fade-resync rule |
| **S.1–S.2** Load/unload never reset; nearest first | Yes | S.1 contradicts B.6; "nearest first" fails on WebGL2 GPU | **Special case**: global nearest-neighbor matching (CPU or WebGPU) |
| **S.3–S.4** Interruptible; 10 changes/sec calm | Yes (great test!) | S.1 nearest-first 10×/sec may stutter if naive | Follows if reassignment is $O(N)$ or amortized |
| **S.5–S.6** Empty scene = background; end in black | Yes | No | Follows |
| **V.1–V.3** 3D always, perspective, camera travel/follow | Yes | No | Follows |
| **V.4** Resize keeps scene composed on portrait phone | Underspecified (what is "cut off" in an unbounded world?) | Contradicts B.8 via V.5 | Needs scene-declared framing bounding box |
| **V.5–V.6** View-spent pool; no mutual thinning | **Contradictory** under P.1 | Direct mutual contradiction | Replace V.5 with per-thing budgets + frustum margin |
| **A.1** Plain data, no code | Yes | Conflicts with `particles.md` open-ended goal | Closed vocabulary fails ~half of novel scenes (see Section 3) |
| **A.2** Named scenes in ≤30 lines | Untestable without schema; likely impossible for N.14 | Tensions with AI reliability (terse DSLs increase hallucination) | Drop arbitrary line cap; optimize for clarity and defaults |
| **A.3–A.4** Minimal follow-up diffs; actionable errors | Yes (strong criteria) | No | Follows; extend A.4 with runtime simulation telemetry |
| **A.5** Offscreen stills without Studio on scene | Yes | Tensions with WebGL context limits & B.7 | Much easier with CPU/WASM sim + shared offscreen canvas |
| **A.6** Sketch/image/words/3D model → same form | Underspecified for rigged 3D models | No | Needs `sample(slot, phase)` interface |
| **N.1–N.15** Named scenes | Checkable visually | N.3, N.4, N.10, N.11 fail without hidden special cases | See Finding 1 |
| **L.1** Phone perf with 1 fluid sheet + full pool | Open (no numbers yet) | Tensions with B.7 | Needs benchmarked numbers (see Finding 3) |
| **L.2** GPU fallback with no error | Yes | Tensions with A.5/B.6 | Follows (trivial if sim is CPU/WASM + Canvas2D fallback) |
| **L.3** Reduce motion: fade, nothing travels | Underspecified (which frozen moment represents a river or fountain?) | No | **Special case**: needs canonical hero-moment timestamp per stage |
| **L.4** Standalone engine (scene + clock) | Yes (strong criterion) | Note: voice/pointer inputs need an explicit `inputs` arg | Follows |
| **L.5** Headless reference engine for tests | High maintenance cost; won't match GPU floats on fluid | Tensions with B.6 | Eliminated if the real simulation runs in portable TS/WASM |

---

### Finding 3: Feasibility on WebGL2 is misjudged—transfers, replay, and determinism break before particle-particle forces do

**What is wrong.** `docs/engine.md` assumes WebGL2 handles per-particle state, fields, transfers, and the 2D water sheet, and that WebGPU is only needed if particle-to-particle forces are added later. That diagnosis is upside down.

**What WebGL2 *can* do (verified):**
- Updating 20k–50k particles under analytic fields using WebGL2 **Transform Feedback** (preferable to float ping-pong FBOs, because `EXT_color_buffer_float` is absent on many mobile GPUs while Transform Feedback writes `float32` VBOs in WebGL2 core).
- Running a live 128×128 or 256×256 2D Stable Fluids solver at 30–60 fps on modern phones using `RGBA16F` textures (linear-filterable in WebGL2 core).

**What breaks on WebGL2 (verified):**
1. **Spatial slot assignment (`M.4`) and nearest-first stealing (`S.1`).** WebGL2 has no compute shaders, no atomic operations, no scatter writes to arbitrary buffer indices, and no parallel reductions. Two arriving particles running in parallel shaders cannot reserve distinct nearest slots in `paper` (`M.4`), nor can a newly loaded scene pick the nearest 4,000 background particles (`S.1`), nor can a leaf sum forces/torques over its particles (`T.4`)—without stalling the pipeline via `gl.readPixels` / `gl.getBufferSubData` back to the CPU.
2. **Headless fast replay (`B.7`) with a fluid sheet.** Replaying a 60-second scene (`N.14`) at a fixed 60 Hz timestep requires 3,600 simulation steps. A 2D Navier-Stokes sheet needs ~15–25 FBO passes per step (advection, vorticity, ~15–20 Jacobi pressure iterations) = **54,000–90,000 FBO switches**. On mobile tile-based GPUs (Apple, Adreno, Mali), where every FBO switch flushes tile memory, this will blow past "well under a second" and likely trigger a GPU watchdog reset (WebGL context loss). **[Guess: exact step threshold before iOS Safari kills the context; likely between 500 and 2,000 back-to-back fluid steps in one JS turn.]**
3. **Cross-GPU determinism (`B.6`, `B.8`).** GLSL ES / WGSL do not guarantee bit-identical floating-point rounding across GPU vendors (FMA contraction, `sin`/`cos` approximations, mobile `mediump`/FP16 fallbacks). In chaotic flows (turbulence + fluid eddies), $10^{-6}$ rounding differences diverge visually within seconds. Even on the *same* GPU, parallel atomic slot allocation in WebGPU (`M.4`) is non-deterministic across runs due to warp scheduling order.
4. **Mobile fragment overdraw.** **[Guess]** With 30k–50k additive glowing point sprites overlapping in a dense river or cloud on a retina phone (`DPR = 2`), fragment fill-rate—not simulation math—is very often the first bottleneck.

**Concrete case.** Seeking to `t = 45s` in `N.14` (the journey) on an iPhone to capture a still for the AI (`A.5`) or scrub the reader audio (`B.7`) while the river's 2D water sheet is active.

**What to change.**
- **Evaluate a CPU/WASM simulation at fixed 30 Hz + WebGL2 rendering (interpolated to 60/120 Hz)** for a pool of **16k–24k particles**, paired with analytic curl-noise + SDF obstacles instead of a 2D Navier-Stokes grid.
  - *Why*: Eliminates WebGL2 atomics/readback limits, makes `M.4`, `S.1`, and advected frames trivial, gives real cross-device determinism (IEEE-754 in WASM + small polynomial trig), eliminates the duplicate reference engine (`L.5`—the real sim runs in Node!), and gives instant Canvas2D fallback (`L.2`).
  - *What still needs WebGPU*: Only if you push past ~50k–100k particles *or* add GPU spatial-hashing for particle-to-particle collisions/boids.
- **Add periodic state checkpoints** (every ~5s; for 20k particles × ~28 bytes = ~560 KB/checkpoint) so seeking replays at most 5 seconds (150 steps at 30 Hz), never 60 seconds.
- **Experiments to settle the guesses:**
  1. Benchmark 16k, 24k, and 40k particles with 3D curl-noise + 2 SDF obstacles in WASM (or tight typed-array JS) on a 3-year-old iPhone and mid-range Android: measure single-step ms (must be < 10 ms for 30 Hz with headroom) and 150-step headless replay ms (must be < 200 ms).
  2. Benchmark 128×128 WebGL2 Stable Fluids (16 Jacobi iterations) running 600 and 1,800 headless steps in one turn on real iOS Safari to measure wall time and context-loss threshold.
  3. Measure mobile frame time for 25k additive point sprites at `DPR = 2` with typical sprite sizes (`8px` vs `24px`) to find the overdraw ceiling.

---

### Finding 4: `transfers` conflates three distinct operations, while `stages` and `beats` split one operation in two

**What is wrong.**
1. **`transfers` merges three different mechanisms.**
   - *Ownership change* (rain from cloud `M.3`, explosion release `M.5`): live particles keep `(pos, vel)` and change owner (`M.7`).
   - *Pool lifecycle* (`reserve` → fountain `M.2`, dissolve → `reserve` `M.6`): waking initializes `(pos, vel, age=0)` and fades in (explicitly violating `M.7`, and only avoiding `P.3` because reserve particles are invisible); sleeping fades out over time before freeing the slot. Putting unpositioned invisible particles in a fake "thing" called `reserve` hides a special branch rather than removing it.
   - *Spatial trigger + slot claiming* (`on arrival` `M.4`, `dissolve in a region` `M.6`): unlike time/rate transfers, these fire when a particle enters a 3D volume. Separating **spatial triggers** from transfers also unlocks snow landing, prism splitting, and rain hitting a river.
2. **`stages` and `beats` are the same runtime idea.** `B.3` literally defines moving to the next stage as *"transfers and eased settings, nothing else,"* which is the exact definition of a beat (`B.2`). Keeping both forces the AI and author to guess whether adding a rock (`A.3`) is a new stage, an edit to a stage, or a beat.
3. **`the view` really IS a separate part (not a `thing`).** Checking the reverse question: a camera has zero particles, no form/hold/look/material, and owns projection, aspect-ratio framing (`V.4`), and depth fog (`V.1`). Keep `the view` separate—just reuse the same transform/easing/follow-target track used by authored forms.

**Concrete case.** In `A.3` (*"Now make it flow around this rock"*), if the scene has a `river` stage and a `rock` beat, does adding the rock mutate the stage, split the stage into two stages (`river-alone`, `river-with-rock`), or add a beat that wakes a dormant rock already listed in stage 1? Two overlapping timeline concepts create ambiguity on the simplest edit.

**What to change.**
- **Collapse `stages` and `beats` into one timeline primitive (`beats`)**: a beat occurs at a time, word, start, or end; it can add/remove things and fields, ease any property (of things, fields, or the view), trigger a transfer/impulse, or loop a block. Optional `chapter`/`label` strings on beats give the Studio scrubber and AI human-readable landmarks without a second runtime concept.
- **Split `transfers` cleanly into:** (a) **wake / sleep** (pool allocation with spawn shape & fade), (b) **reassign** (live ownership transfer keeping pos/vel), and (c) **triggers** (time/beat or spatial-region predicates that fire wake/sleep/reassign/impulse).

---

### Finding 5: The vocabulary drops working features from the current app and misses four basic primitives

**What is wrong.** Comparing `docs/engine.md` against `docs/particles.md` and `packages/particles/src/picture.js`—and testing 12 storybook scenes in Section 3—exposes five concrete holes:

1. **Dropped reactive inputs (`voice`, `pointer`, `progress`).** `docs/particles.md` and `picture.js` already support scenes pulsing with the narrator's voice and following the reader's finger. `docs/engine.md` omits external inputs completely.
2. **Dropped progressive reveal (`drawn` / growth order).** `picture.js` computes a stroke/ink `growthOrder` so a sketch draws itself smoothly along its lines (`drawn` knob). In the new design, you cannot draw a tree growing from its root or a constellation tracing line-by-line without faking a stream from outside.
3. **No point attractor / repeller field.** `F.1–F.8` list wind, gravity, lift, path-flow, turbulence, swirl, plane-pull, and water sheet—but no radial pull toward or push away from a point (needed for fireflies gathering to a lantern, explosions `M.5`, and hands parting mist `N.11`). Nor is there any rule for attaching a field or emitter to a moving thing.
4. **No solid surface collision / sticking.** Particles cannot land on a roof (snow), funnel through glass (sand—despite `sand` being listed as a built-in material!), or bounce off a floor.
5. **No spatial look modifiers (lights) or autonomous per-particle look cycles (twinkle / over-age curves).** Fields only *push*; nothing can brighten dust near a candle flame, and particles have `age` with no way to drive color/size/alpha curves over age or phase (fireflies winking, embers cooling from white to red to ash).

**Concrete case.** See Scenes 3 (candle halo), 4 (sprouting tree), 5 (snow piling on roof), 6 (voice-reactive book), 10 (fireflies & lantern), and 12 (hourglass of sand) in Section 3.

**What to change.**
- Restore `inputs` (`voice`, `pointer`, `progress`) as bindable modulators on field strengths, look properties, and transfer rates.
- Add a **radial field** (point attract/repel/impulse) and allow fields and emitters to **attach to a thing's transform**.
- Restore **`reveal` (0→1 along form growth order)** on forms so sketches, trees, and calligraphy can grow organically.
- Add **surface colliders** (stop/bounce/stick on an obstacle SDF) or explicitly remove `sand` and solid-contact scenes from the promise.
- Add **look-over-age / twinkle curves** on things, and optional **light regions** (spatial brightness/tint fields).

---

### Finding 6: AI authoring will struggle with coupled physics tuning, 3D alignment, and dynamics invisible in stills

**What is wrong.** `docs/engine.md` relies on an LLM writing a scene in ≤30 lines (`A.2`) with zero code (`A.1`) and fixing mistakes from still images (`A.5`). Three failure modes will hit immediately:

1. **Coupled, uncalibrated physics parameters.** **[Partially verified from LLM behaviour; failure rate is a guess.]** In the stateless `score` engine, `scatter = 0.5` or `drawn = 0.5` has a direct, isolated visual meaning. In a force simulation, visual outcome depends on nonlinear ratios: `wind_strength / (hold_stiffness * drag)`, `transfer_rate * duration / source_count`, and travel time `distance / flow_speed`. Without human-scale normalized units, an LLM will routinely blow flowers off-screen, empty clouds in 0.4 seconds, or miss word-timed arrivals by several seconds.
2. **3D spatial blind spots.** Placing a tilted 2D water sheet in 3D space so rain from an overhead cloud lands inside its finite extent—and aligning the ledge with the camera's path—requires 3D coordinate arithmetic that LLMs regularly get slightly wrong (e.g., off by 0.5 in Z, so rain falls behind the river).
3. **Stills cannot show motion.** Looking at 4–6 still frames (the Studio's current `capture` budget of 2 looks per message) reveals colour, shape, and framing, **not** flow speed, spring oscillation/jitter, eddy curl, or smooth gait. And `A.2` ("30 lines or fewer") is unrealistic for multi-stage scenes like `N.14` (7 stages + camera + water sheet + transfers + beats); forcing ultra-terse shorthand makes LLMs hallucinate *more*, not less.
4. **Banning all written code (`A.1`) breaks "vibe-coding."** `docs/particles.md` states the author's aim: *"like vibe-coding a particle system. Totally flexible, able to take any piece of inspiration."* A closed vocabulary of 8 fields cannot express ripples, murmurations, lightning, or mathematical attractors.

**Concrete case.** Prompt: *"A cloud drifts in; energy streams out of it along a curve and gathers into a sheet of paper; on the word 'glow', the paper brightens."* (`N.6`). If the AI guesses a curve flow speed slightly too slow, the stream hasn't reached the paper by the word "glow"—the still at "glow" just shows an empty spot where the paper should be, and the AI cannot tell from one still whether the stream is too slow, aimed wrong in Z, or blocked by a weak capture radius.

**What to change.**
- **Use perceptual, normalized units everywhere:** specify `hold` as *return time in seconds* (not spring constant $k$), field strength as *terminal drift speed in screen-widths per second*, and placement via **semantic anchors / relative attachment** (`below: "cloud"`, `on: "river"`, `at: "right-edge"`) instead of raw 3D coordinates wherever possible.
- **Upgrade `A.4` to include simulation telemetry alongside stills:** report per-thing active particle counts at each beat, min/max speeds, % of particles off-screen, whether a source ran dry early, and whether an `on arrival` target received zero particles. That tells the AI *why* a still looks wrong.
- **Give the AI short motion-streak stills or 2×2 micro-filmstrips** (frames 0.15s apart) so velocity and jitter are visible in one image.
- **Relax `A.1` to a narrow, safe escape hatch:** keep plain data for 90% of scenes, and allow optional **pure stateless expressions** for custom analytic force fields `(pos, t, inputs) -> vec3` (clamped, sandboxed) and custom form formulas `(i, n, t) -> vec3`. Never let scene code mutate ownership or step physics. Drop the arbitrary 30-line cap in `A.2`.

---

### Finding 7: Prior art already solved the hardest parts of this design more cheaply

| Prior art | What it does | What this design missed or reinvented badly |
| --- | --- | --- |
| **Bridson Curl-Noise + SDF (2007)** | Modulates a 3D stream potential with obstacle signed-distance fields for divergence-free flow around arbitrary shapes with trailing eddies. | Reinvented a heavy 2D Eulerian Navier-Stokes grid (`sheet of water`) that only works on a flat sheet, breaks `B.7` fast replay, and can't handle 3D mist (`N.11`). |
| **Unity VFX Graph / Unreal Niagara** | Separates *Spawn → Initialize → Update → Output*; uses age curves for colour/size/alpha; separates *colliders* from *force fields*; uses per-system budgets + checkpoints/caching. | Collapsed Spawn/Initialize/Reassign/Trigger into one `transfer` concept; ignored `age` for look animation; conflated fluid blocking with solid collision; assumed live replay from `t=0` for seeking. |
| **Houdini (POPs / Vellum / RBD / FLIP)** | Keeps distinct solvers separate (exchanging velocity fields & SDFs); unifies everything via **per-point attributes** (`@P`, `@v`, `@rest`, `@weight`, `@Cd`). | Tried to force RBD, soft bodies, threads, and fluids under one `hold` dial; lacked per-particle `@weight` (breaking rooted flowers) and `@rest`/ID correspondence (breaking clean morphs). |
| **Position-Based Dynamics / XPBD (Müller / Macklin)** | Unifies soft bodies, rigid shape-matching, rods/threads, pinning, and collisions via unconditionally stable position constraints with one compliance dial $\alpha$. | Used force-based springs for a "one dial" claim, which explode at high stiffness (`P.6`) and cannot maintain stem/thread geometry. |
| **Reynolds Boids (1987)** | 3 local rules (separation, alignment, cohesion) over a spatial hash for flocking/murmurations. | Explicitly banned particle-particle interaction, making murmurations (`particles.md` line 150) and granular `sand` (`engine.md`) impossible. |
| **Three.js (already in repo)** | Handles WebGL/WebGPU abstraction, camera math, glTF + skeletal skinning. | Proposes dropping Three.js for a custom renderer while simultaneously planning 3D rigged models (`A.6`)—which would force rebuilding glTF/skinning/math poorly. Keep Three.js (or a thin renderer) unless rigged 3D models are dropped. |

---

### Finding 8: Resolution of the seven "Least settled" points in `docs/engine.md`

1. **Who gets the particles.** *Cannot be solved as framed* (contradicts `V.6` under `P.1`, and frustum-edge spawning breaks when panning backward). **Concrete rule:** Things declare explicit target counts (or spatial density capped at a max count); spare particles live in `reserve`/`background`. Only overflow (`sum > N`) triggers proportional scaling (`P.5`) plus an `A.4` authoring warning. For wide flowing things, recycle particles across a bounding box sized to `1.5×` the view (so slight pans never expose empty edges).
2. **Gathering (`M.4`).** *Cannot be solved as "nearest unoccupied slot" on WebGL2 GPU* without CPU readback, and races non-deterministically on WebGPU. **Concrete rule:** Precompute a deterministic fill order on the target form seeded from the arrival edge (like `picture.js`'s `growthOrder`) and assign arriving particles the next slot index sequentially—$O(1)$, deterministic, race-free. (Or, if simulating on CPU/WASM, use a deterministic spatial occupancy grid processed in ascending particle-ID order.)
3. **Walking (`N.10`).** **Concrete rule:** Do not add a skeleton engine to the particle core. Define `form` as `sample(slot, phase) -> { pos, weight, look }`. Wire procedural walkers (porting `picture.js`'s ~180-line capsule rig) and any future glTF skinned meshes as external form providers that keep each slot fixed to the same bone coordinate as `phase` loops.
4. **Free forms (`T.4`).** *A full rigid-body solver does not belong inside `thing`.* **Concrete rule:** Replace rigid bodies with a massless **advected frame** sampled at the form's center (position integrates local velocity; orientation eases toward velocity tangent + local curl). Explicitly declare rigid-body collisions and stacking out of scope.
5. **Replay (`B.7`).** *Cannot be solved as framed with a 2D Navier-Stokes grid on phones.* **Concrete rule:** (a) Replace the 2D fluid grid with analytic curl-noise + SDF obstacles; (b) capture periodic CPU/WASM state snapshots every 5 seconds (~560 KB each at 20k particles) so seeking replays at most 5 seconds (~150 steps at 30 Hz); (c) capture all AI stills (`A.5`) in one forward pass rather than replaying from `t=0` per still.
6. **Written behaviours (`A.1`).** **Concrete rule:** Keep plain data as the default, and retain two tightly sandboxed, **stateless** code hooks: a custom force-field function `(pos, t, inputs) -> vec3` (clamped magnitude) and a custom form-point generator `(i, n, t) -> vec3`. Never permit scene code to touch membership, transfers, or integration.
7. **Limits (`L.1`).** **Concrete rule [Guess—settle by benchmark]:** Fixed pool of **16,384–24,576 particles**; fixed **30 Hz** simulation step (interpolated at display refresh rate 60/120 Hz); hard cap of **8–12 active fields**, **8 advected forms**, and **0 Eulerian fluid grids** (or at most one 128×128 grid at 12 Jacobi iterations if kept); clamped max sprite pixel radius to bound mobile overdraw. Settle with the three phone benchmarks listed in Finding 3.

---

## 3. Twelve Test Scenes

Each scene is plausible for an illustrated, contemplative storybook and distinct from `N.1–N.15`, written strictly in the design's vocabulary (`things`, `forms`, `hold`, `fields`, `transfers`, `the view`, `stages`, `beats`).

### Scene 1: A pebble dropped into a still pond, sending concentric ripples that bounce off the shore
- **In vocabulary:**
  - *Stage 1:* Thing `pond` (form: flat disc, hold: 0.4, water look) + Field `plane` + Thing `shore` (drawn ring, anchored, blocks fields) + Thing `pebble` (form: sphere, hold: 1, free) + Field `gravity` (on pebble only).
  - *Beat (at guessed impact time):* No field exists to emit an expanding ring wave; `sheet of water` is an incompressible velocity grid, not a height-field wave equation.
- **Result:** **Cannot be said.**
- **What is missing:** (1) A height-field wave solver or an expanding concentric radial-impulse field; (2) collision/contact triggers so ripples start when the pebble actually hits the water rather than at a hardcoded timestamp.

### Scene 2: A murmuration of starlings wheeling across twilight, splitting around a steeple and rejoining
- **In vocabulary:**
  - *Stage 1:* Thing `flock` (form: none, hold: 0, dark specks) + Thing `steeple` (traced image, anchored, hold: 1, blocks fields) + Field `flow` (looping 3D curve) + Field `turbulence` + Field `swirl`.
- **Result:** **Fails core behaviour / awkward.** Particles driven only by global flow + turbulence clump on top of each other or drift apart; they cannot hold uniform spacing or ripple as a self-organizing flock. Also, `blocks fields` is undefined for 3D path-flow fields (only defined for the 2D `sheet of water`), so particles fly straight through the steeple.
- **What is missing:** Local neighbor flocking rules (boids: separation, alignment, cohesion) and 3D obstacle deflection for non-fluid fields.

### Scene 3: A candle flame flickering in a dark room, casting a warm halo that brightens nearby dust motes
- **In vocabulary:**
  - *Stage 1:* Thing `candle` (traced image, anchored, hold: 1); Thing `flame` (drawn teardrop, hold: 0.5, warm gold) + Field `turbulence` + Field `lift` (small extent around flame); Thing `smoke` (material: smoke) + Transfer (from `flame` at rate, at tip, to `smoke`) + Transfer (from `smoke` to `reserve` by age); `background` as dust motes.
- **Result:** **Partially fails.** The candle, flickering flame, and rising smoke work cleanly; **the warm halo brightening nearby dust motes cannot be said.**
- **What is missing:** Spatial look fields ("lights") that modulate colour, glow, or size of any particle inside a region.

### Scene 4: A seed falls to earth, sprouts a stem, branches into a tree, and blooms
- **In vocabulary:**
  - *Stage 1:* Thing `seed` (small sphere, hold: 1, free) + Field `gravity`.
  - *Stage 2 (at guessed landing time):* Thing `tree` (traced image, anchored, hold: 0.9) + Thing `blossoms` (drawn dots, hold: 0.8); Transfer from `background` (or `seed`) to `tree`, then to `blossoms`.
- **Result:** **Awkward / fails organic growth.** Without a progressive reveal along the tree's branches, particles fly in from the background all over the canopy at once instead of sprouting upward from the seed and extending out along limbs. And there is no contact trigger for when the seed reaches the ground.
- **What is missing:** Progressive growth/reveal along a form's structure (which `picture.js` already had via `growthOrder` + `drawn`), branching forms, and contact triggers.

### Scene 5: Snow falling gently and piling into drifts on rooftops and a windowsill
- **In vocabulary:**
  - *Stage 1:* Thing `rooftops` (drawn shapes, anchored, hold: 1, blocks fields); Thing `snow` (form: none, hold: 0, white) + Transfer from `reserve` along top edge at rate + Field `gravity` + Field `wind`.
  - *Attempted workaround:* Add Thing `drifts` (pre-drawn snowdrift forms along roofs) + Transfer `on arrival` from `snow` to `drifts`.
- **Result:** **Cannot be said cleanly (only faked awkwardly).** `blocks fields` does not stop falling snow from passing right through the roof. Even with the `on arrival` hack, flakes fill a pre-authored static drift shape instead of landing on arbitrary surfaces and accumulating upward.
- **What is missing:** Solid surface collision/sticking (and particle stacking for real drifts).

### Scene 6: A book opens; golden words lift off the page like embers as each word is spoken, pulsing with the narrator's voice
- **In vocabulary:**
  - *Stage 1:* Thing `book-left` & Thing `book-right` (drawn rectangles, anchored) + Thing `words` (form: written words, hold: 1, gold).
  - *Beats (on words):* Turn `book-left` and `book-right` (no hinge/pivot axis specified); release `words` with `lift` + `swirl` + `turbulence`.
- **Result:** **Fails in three ways.** (1) No `voice` input exists to pulse glow/lift with speech; (2) lifting one spoken word at a time requires making every word a separate `thing` or sweeping a moving spatial transfer zone; (3) opening a hinged book needs parent-child pivots (or skeletal forms), and no field/look changes over particle age as embers cool.
- **What is missing:** External reactive inputs (`voice`, `pointer`), parent-child transform hierarchy/pivots, ordered/selective partial transfers, and look-over-age curves.

### Scene 7: A portrait shifts quietly from sorrow to a smile, then turns its head toward the reader
- **In vocabulary:**
  - *Stage 1:* Thing `face` (form: traced image `sad-face`, hold: 0.95).
  - *Beat 1:* Ease `face` form to `smiling-face` (`T.3`).
  - *Beat 2:* Turn `face` slightly (`T.3`).
- **Result:** **Awkward / visually broken.** Because `T.3` has no point-correspondence rule between two traced forms, particles scramble across the whole face mid-morph instead of only the mouth and eyes shifting. And turning a 2D traced portrait rotates a flat card unless it is a 3D form.
- **What is missing:** Matched-correspondence morph targets (blendshapes / paired slot indices).

### Scene 8: A quill traces a constellation map across darkness; stars ignite as the nib passes them
- **In vocabulary:**
  - *Stage 1:* Thing `quill` (traced shape, authored along a multi-segment path); Thing `lines` (drawn shape, hold: 1); Thing `stars` (drawn points, hold: 1, dim).
  - *Attempt:* Transfer from `reserve` at `quill`'s place into `lines`?
- **Result:** **Cannot be said cleanly.** Transfers "at a place" (`M.1`) cannot be attached to a moving thing, nor can particles spawned at the nib claim only the form slot currently under the nib without `M.4` nearest-slot matching; and stars cannot brighten automatically when the nib passes near them without per-star timed beats.
- **What is missing:** Thing-attached moving emitters, progressive reveal (`drawn`) synced to a path head, and proximity triggers.

### Scene 9: A glass prism splits one white beam of particles into seven diverging rainbow bands
- **In vocabulary:**
  - *Stage 1:* Thing `prism` (solid triangle, anchored, hold: 1); Thing `beam` (form: none, white) + Transfer from `reserve` at left at rate + Field `flow-in` (left → prism).
  - *Attempt:* Transfer `beam` → split (`M.8`) into 7 things (`red`..`violet`) inside `prism` + 7 angled `flow` fields exiting the prism.
- **Result:** **Awkward / hits field-scoping ambiguity.** `M.8` is an event, not a continuous spatial-region split as particles pass through a prism. Worse, all 7 exit `flow` fields overlap right outside the prism face: unless `how much each field catches it` is per-field-*instance* (not per-field-type), all 7 rainbow bands get pushed by all 7 flows and collapse back into one beam.
- **What is missing:** Continuous spatial-region triggers (fire reassignment when entering a volume) and explicit per-field-instance masks (things opting into named fields).

### Scene 10: Fireflies winking slowly out of phase in a meadow, gathering briefly toward a raised lantern
- **In vocabulary:**
  - *Stage 1:* Thing `fireflies` (form: none, hold: 0, warm yellow) + Field `turbulence`; Thing `lantern` (traced image, authored moving up on beat).
  - *Beat:* Pull `fireflies` toward `lantern`.
- **Result:** **Fails in three ways.** (1) There is no point-attractor field in `F.1–F.8`; (2) fields cannot be attached to a moving thing (`lantern`); (3) particles cannot wink bright and dark out of phase autonomously (`T.9` only varies static look across members, `T.10` only eases look on beats).
- **What is missing:** Point attractor/repeller field, attaching fields to things, and autonomous per-particle look cycles (twinkle/phase curves).

### Scene 11: A moonlit lake reflecting a starry sky and a flying bird; a breeze ripples only the water's reflection
- **In vocabulary:**
  - *Stage 1:* Thing `sky-moon` + Thing `sky-stars` + Thing `bird` (authored path, upper half); duplicate Thing `ref-moon` + Thing `ref-stars` + Thing `ref-bird` (inverted Y, lower half, medium hold) + Field `wind` (extent: lower half only).
- **Result:** **Awkward but possible for authored motion; breaks for physical motion.** Duplicating every sky thing with mirrored coordinates works for scripted paths (while doubling scene size), but if anything above the lake moves physically (e.g., drifting clouds or blowing leaves), its reflection will diverge from it because there is no mirror/symmetry constraint.
- **What is missing:** Mirror/symmetry reference or reflected instancing (minor gap—acceptable to leave out if documented).

### Scene 12: An hourglass—sand drains through a narrow neck and piles into a cone below
- **In vocabulary:**
  - *Stage 1:* Thing `glass` (drawn outline, anchored, hold: 1, blocks fields); Thing `sand` (material: `sand`, form: none) + Field `gravity`.
- **Result:** **Cannot be said** (despite `sand` being one of the five named materials in `docs/engine.md`!). Without solid-wall collision and particle-particle jamming, `sand` falls straight through the glass walls and off the bottom of the screen.
- **What is missing:** Solid-wall collision and granular particle-particle contact (or removing `sand` from the promised materials).

---

## 4. Revised Statement of the Abstraction

If Dotwork truly needs stateful particle continuity across pages, tighten and make honest the central claim:

> **Every particle belongs to one thing, has continuous state (position, velocity, age, fade), and moves under two influences: a return pull toward its slot in the thing's form (if any) and the spatial fields it is inside. A timeline of beats adds or retires things and fields, eases their settings and the camera, and moves particles between things—either on cue or when they enter a region.**

### The revised parts (smaller runtime, honest boundaries)

1. **Particles (one fixed pool, e.g. 16k–24k).** State per particle: `pos`, `vel`, `age`, `fade`, `owner`, `slot`, `seed`. Simulated at a fixed **30 Hz** in portable **CPU/WASM** (giving cross-device determinism, no duplicate reference engine for `L.5`, trivial spatial queries, and easy checkpoints), rendered at 60/120 Hz via interpolated WebGL2 `POINTS` (with Canvas2D fallback for `L.2`).
2. **Things.** Each thing has:
   - a **budget** (explicit target particle count, never greedily stealing the whole pool);
   - an optional **form**: a pure function `sample(slot, phase) -> { pos, weight, order, look }` covering static shapes, matched morphs, 1D trail ribbons (`thread`), procedural/rigged walks, and progressive `reveal` (0→1 along `order`);
   - a **hold** (critically damped return time in seconds, scaled per particle by the form's `weight`—plus optional root-pivoted wind bend for anchored plants);
   - an optional **frame motion**: either authored over time, or a lightweight **advected frame** carried and turned by the fields at its center (for leaves—no rigid-body engine);
   - a **look**: colour/size/glow with per-slot variation, **over-age / twinkle curves**, and blend mode;
   - an optional **obstacle SDF** (2D/3D signed distance shape) that deflects flows and collides with particles (stop/bounce/stick).
3. **Fields (3D analytic, attachable to things, tag-filterable).**
   - *Force fields:* gravity, lift, gusting wind, **curl-noise turbulence with SDF obstacle deflection and trailing eddies** (replaces the 2D Navier-Stokes `sheet of water`!), path-flow, swirl, **radial attract/repel/impulse**, plane-pull.
   - *Light fields:* spatial glow/colour modulation (candle halo).
   - Driven by clock and external **inputs** (`voice`, `pointer`, `progress`).
   - *Narrow escape hatch:* optional pure clamped custom force expression `(pos, t, inputs) -> vec3` and form formula `(i, n, t) -> vec3` for vibe-coding headroom.
4. **Lifecycle & Triggers (replacing overloaded `transfers`).**
   - **Wake / Sleep:** allocate from `reserve` (initializing `pos`, `vel`, `age = 0`, fading in) or fade out and return to `reserve` (by beat, age, or region).
   - **Reassign:** move live particles between things keeping `pos`/`vel`, either all-at-once, at a rate, or via a **spatial zone trigger** (entering a region), assigning target slots in deterministic precomputed `order` (no nearest-free-slot race).
5. **The View.** 3D camera with target-following, depth attenuation, and a scene-declared framing box so portrait resizing (`V.4`) never alters simulation physics (`B.8`).
6. **Timeline (Beats only—drop `stages` as a runtime concept).** One cue list (at start, end, time, word, or loop) that adds/retires things and fields, eases settings, and fires lifecycle/reassign actions, with optional chapter labels for the Studio UI. Seeking uses **5-second state checkpoints** (cross-fading on explicit user jumps).

---

## 5. Questions for the Author

1. **How essential is true fluid physics versus poetic motion?** Would analytic curl-noise flowing around rocks with swirling wakes (fast, 3D, instant-replayable, deterministic, phone-safe) satisfy your vision for rivers and mist, or do you specifically need true Navier-Stokes water inertia and splashing?
2. **Are most pages contemplative drawings that morph, or physical simulations?** If 80–90% of Dotwork's scenes are closer to the existing `picture.js` aesthetic (sketches, animals, spirals, glowing text morphing smoothly across pages) and only a few scenes need rain/rivers/explosions, do you actually want to pay the tuning and replay cost of a stateful physics engine on every page?
3. **Do you want open-ended "vibe-coding" (`particles.md`) or strict no-code data (`A.1`)?** If you prompt *"a murmuration of starlings"* or *"raindrops making ripples on a pond,"* should the AI be allowed to write a small sandboxed force/form expression, or should the engine refuse anything outside its fixed field list?
4. **What should happen when a reader scrubs the audio bar or returns after hiding the tab for a minute?** Should particles cross-fade straight to the exact canonical picture for that word (breaking `P.3` "never jumps" on seeks), or fly across the screen from wherever they were (breaking `B.6` "same picture at the same clock")?
5. **Do scenes still need to react to the reader's voice and finger (`voice` and `pointer`)?** They were built into `packages/particles`, then disappeared in `docs/engine.md`. Was dropping them intentional or an oversight?
6. **What is the real target particle count and oldest phone you care about?** Knowing whether the target is "15,000 glowing points at 30 fps on an iPhone 12" or "100,000 points at 60 fps on iPhone 15+" immediately decides CPU/WASM vs. WebGPU.
