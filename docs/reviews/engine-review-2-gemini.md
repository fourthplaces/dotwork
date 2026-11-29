# Second Design Review: Storytelling Map and Core-and-Movers Architecture

Reviewed against `docs/engine-storytelling.md`, `docs/engine.md` (`673eacd`), both first-round reviews (`docs/reviews/engine-review-astra.md`, `docs/reviews/engine-review-gemini.md`), `docs/engine-acceptance.md`, `packages/score/src/index.ts`, and `packages/particles/src/picture.js`.

---

## 1. Verdict

Core-and-movers **as currently specified is the wrong socket**, because a mover that only reads and writes `(pos, vel)` cannot interact with other things (a leaf cannot feel poured water; a flock cannot see a moving hand; water cannot stay inside a cup), cannot safely execute across a CPU/GPU split on one shared pool, and produces visible pops and tangles on cross-mover handoffs. You should keep the **small physics-free core** (fixed pool, timeline, view, look, and a shared read-only interaction medium), but do **not** design a five-solver plugin socket around five separate computed movers (`fluid`, `grains`, `flock`, `cord`, `contact`). Instead, build the **recipe mover + baked trajectory playback** first (which covers ~85% of the map plus heavy non-interactive hero physics at zero phone runtime cost), and if live interactive computed physics is later justified by a real prototype, implement **one unified Position-Based Dynamics (XPBD) solver** behind the same pool rather than five incompatible movers.

---

## 2. The Contract As I Would Write It

If two independent engineers must write compatible movers without breaking the core, "reads and writes `pos` and `vel`" is nowhere near enough. Below is the minimum concrete contract that actually works.

### Core-owned state (single memory space — all CPU/WASM *or* all GPU; see Finding 3)

```ts
// Fixed pool of capacity N (Structure of Arrays)
interface ParticlePool {
  readonly capacity: number;
  // Mutable ONLY by the owning mover for indices in its `members` list:
  pos: Float32Array;        // 3 * N  (world units)
  vel: Float32Array;        // 3 * N  (world units / sec)
  // Optional mover-written visual signal (0..1, e.g. foam, strain, energy):
  energy: Float32Array;     // N      (read by renderer's look curves)

  // Read-only to movers; mutated ONLY by the core:
  readonly owner: Uint16Array;   // N  (thingId; 0 = reserve, 1 = background)
  readonly slot: Uint32Array;    // N  (form index or topological vertex ID)
  readonly age: Float32Array;    // N  (seconds since last wake)
  readonly fade: Float32Array;   // N  (0..1 visibility)
  readonly seed: Uint32Array;    // N  (immutable per-particle RNG seed)
}
```

### Shared interaction medium (published by all movers in Phase 1, read-only in Phase 2)

```ts
interface ColliderProxy {
  thingId: number;
  // Signed distance (< 0 inside solid) + outward unit normal + surface velocity
  sampleSDF(x: number, y: number, z: number, out: { d: number; nx: number; ny: number; nz: number; vx: number; vy: number; vz: number }): void;
  bounds: [number, number, number, number, number, number]; // AABB for fast reject
}

interface VelocityProxy {
  thingId: number;
  bounds: [number, number, number, number, number, number];
  // Returns local carrier velocity and approximate curl/vorticity at (x,y,z)
  sampleFlow(x: number, y: number, z: number, out: { vx: number; vy: number; vz: number; cx: number; cy: number; cz: number; density: number }): void;
}

interface AnchorProxy {
  thingId: number;
  anchorName: string;
  pos: [number, number, number];
  vel: [number, number, number];
}

interface SharedMedium {
  readonly colliders: readonly ColliderProxy[];
  readonly flows: readonly VelocityProxy[];
  readonly anchors: readonly AnchorProxy[];
  // Global physical scale constant so fluid/grain handoffs don't explode:
  readonly nominalParticleRadius: number;
}
```

### Per-tick execution protocol (strict two-phase fixed tick)

```ts
interface StepContext {
  readonly dt: number;           // Fixed timestep (e.g. 1/30 s)
  readonly simTime: number;      // Seconds since scene start
  readonly tickIndex: number;    // Monotonic integer tick counter
  readonly tempo: number;        // Effective time/intensity scale for this thing
  readonly rngSeed: number;      // Deterministic: hash(sceneSeed, thingId, tickIndex)
  readonly inputs: { voice: number; pointer: [number, number, number]; pointerDown: boolean; tilt: [number, number, number]; progress: number };
  readonly params: Record<string, number | string | boolean>; // Eased by core timeline
  readonly members: Uint32Array; // Dense list of pool indices owned by this thing (sorted ascending)
  readonly added: Uint32Array;   // Pool indices that entered this thing since last tick
  readonly removed: Uint32Array; // Pool indices that left this thing since last tick
}

interface Mover {
  readonly kind: string;
  readonly residency: 'cpu' | 'gpu'; // Must match pool residency; no silent cross-device mixing

  // Lifecycle
  init(thingId: number, config: unknown, pool: ParticlePool): void;
  dispose(): void;

  // Phase 1: publish read-only proxies for OTHER movers to read this tick
  publish(ctx: StepContext, pool: ParticlePool): {
    collider?: ColliderProxy;
    flow?: VelocityProxy;
    anchors?: AnchorProxy[];
  };

  // Phase 2: update ONLY pool.pos, pool.vel, pool.energy for i in ctx.members
  // Must process ctx.added (e.g. ramp pressure/assign vertex) and ctx.removed (e.g. free vertex)
  step(ctx: StepContext, pool: ParticlePool, medium: SharedMedium): void;

  // Determinism & seeking
  snapshot(): Uint8Array;        // Private state ONLY (exclude rebuildable spatial hashes)
  restore(bytes: Uint8Array, pool: ParticlePool): void; // Must rebuild hashes identically
  estimateSnapshotBytes(memberCount: number): number;
}
```

### Hard invariants (what a mover must NEVER touch)
1. Never read or write `pool.pos`/`vel`/`energy` for any index `i` not in `ctx.members`.
2. Never mutate `owner`, `slot`, `age`, `fade`, `seed`, `members`, the timeline, or the view.
3. Never use wall-clock time (`performance.now()`) or `Math.random()`; all randomness derives from `ctx.rngSeed` and `pool.seed[i]`.
4. Never write `NaN`/`Infinity`; core applies a finite-and-speed-cap sanitizer after Phase 2.
5. Never trigger a transfer directly; if a mover wants particles transferred out (e.g. spray detaching from a wave, or cord snapping), it either exposes a region/condition for a core **trigger** or sets a declarative flag (`energy` / threshold) that a core trigger observes.

---

## 3. Findings (most serious first)

### Finding 1: The `(pos, vel)` handoff contract breaks visibly on every real mover transition, and hides topology/state that movers require

**What is wrong.** `docs/engine-storytelling.md` claims: *"A particle leaving one mover for another keeps its position and velocity. That is the only thing movers must agree on."* Testing that contract on paper against four movers and four handoffs proves `(pos, vel)` is insufficient in both directions:

**Testing four movers against the naive contract:**
1. **Recipe mover** needs `slot[i]` (which form point it targets), `age[i]` (life curves), `seed[i]` (variation), and live `inputs`. Private state: small (<10 KB — thread trail ring-buffer + carried-frame pose).
2. **Particle fluid mover (PBF/SPH)** needs external **container SDFs + wall velocities** (from other things—otherwise water cannot fill a cup!), a shared **nominal particle radius `r`**, internal sub-stepping (3–6 iterations/tick), and an `energy`/foam output channel so splashing water looks like spray rather than uniform dots. Private state: per-member `graceTimer` for newly arrived particles, warm-start pressure multiplier `lambda` (optional), solver RNG; spatial hash is rebuilt per tick.
3. **Flock mover (Boids)** needs persistent per-member **heading** (`dir: vec3`, because `normalize(vel)` produces `NaN` when a particle enters at rest from a static form), plus external obstacle SDFs and a steering goal (otherwise a flock flies off-screen in seconds). Private state: `heading` per member (~12 B/boid).
4. **Cord / Cloth mover (XPBD)** needs **graph topology** (`(u, v, restLength)` edges, pinned vertex IDs, and external world-space anchors attached to other things like a hand). If the core arbitrarily transfers particle #417 out of the middle of a rope, or drops a new particle into a cloth with only `(pos, vel)`, the contract cannot say which mesh vertex was vacated or filled.

**Concrete handoff failures (when only `pos` and `vel` cross):**
- **Recipe → Fluid** (*a drawn word melts into poured water*): A traced ink stroke packs particles 5–10× denser than the fluid's rest density $\rho_0$. On tick 1 inside the fluid mover, the density constraint sees massive over-compression and **explodes the word outward like popcorn** instead of melting it. Conversely, diffuse mist particles arrive wider than smoothing radius $h$, feel zero pressure, and fall like dry dust.
- **Fluid → Recipe** (*pooled water rises into a walking figure or written words*): Fluid pooling scrambles pool indices completely. Handing them to a form without spatial slot matching sends particles crisscrossing in a **tangled X-shaped swarm**, while residual splash velocities overshoot tight form holds and ring visibly.
- **Fluid → Grains** (*water freezes into snow or dries into piling sand*): PBF fluid particles softly overlap within kernel radius $h$, whereas granular particles have hard contact radius $r$ and static friction. If $h \neq 2r$, the puddle **instantaneously puffs up 20–40% in volume or collapses inward** on the transition tick.
- **Flock → Recipe** (*murmuration condenses into a portrait*): Fast parallel boid streams handed to unmatched form slots shatter into confetti; braking past zero flips velocity-aligned bird orientations backward.

**What to change.**
- Add `added[]` and `removed[]` deltas to the contract so movers can run a **0.2–0.5s handoff compliance ramp** (easing pressure/friction/hold in for `added[]`, and releasing topological vertices cleanly on `removed[]`).
- Define one engine-wide `nominalParticleRadius` so fluid rest spacing and grain contact diameter match by construction.
- On bulk handoffs into a form (`fluid -> recipe`, `flock -> recipe`), run a cheap **spatial sort** (Morton-code / 1D axis sort matching incoming particle positions to form slot positions, `O(K log K)`, <1 ms on CPU for 5k particles) to eliminate crisscrossing tangles.
- Restrict arbitrary mid-mesh stealing from `cord`/`cloth` things: a cord/cloth exposes explicit unravelling order (endpoints/hem first) rather than random index removal.

---

### Finding 2: Movers cannot affect one another without a shared medium—and separate solvers make two-way coupling fragile

**What is wrong.** The proposal says a mover reads and writes only its own members' `(pos, vel)` and nothing else. Under that rule, two things with different movers on screen are **blind to each other**.

**Concrete cases.**
- **A leaf (`recipe`) on poured water (`fluid`):** The leaf's carried frame needs the water's local surface height, velocity, and vorticity at the leaf's center. Without a shared velocity/density query, the leaf hangs in mid-air while water pools underneath it.
- **A hand (`recipe`) moving through a flock (`flock`) or water (`fluid`):** The flock and fluid need the hand's current 3D outline (SDF) and sweep velocity to part around it. Without a published collider proxy, starlings and water pass straight through the hand.
- **A cup (`recipe`) holding poured water (`fluid`):** The cup must publish a watertight SDF wall—a sparse cloud of cup particles leaks fluid through the gaps.
- **Two-way coupling (e.g., snow piling onto a flexible branch, or a heavy leaf depressing water):** Even *with* a two-phase Publish → Step shared medium, staggered explicit exchange between two independent solvers has a 1-tick lag that causes **oscillation/instability** when mass ratios are steep (light cloth pushed by dense water).

**What to change.**
- Make the **two-phase `publish()` → `step()` shared medium** (Section 2) mandatory from day one. That cleanly solves all **one-way interactions** (`cup -> water`, `hand -> flock`, `hand -> water`, `water -> leaf`, `hand -> cord anchor`).
- **Be honest about two-way physics:** Do not attempt two-way coupling across separate black-box movers. Wherever two materials must push back on each other (snow weighing down a stem, shards splashing water, water pushing grains), they must live inside **one shared constraint solver (XPBD)**, not two sockets talking through a 1-tick-delayed proxy.

---

### Finding 3: "The core does not care where a mover runs" is false on a shared pool

**What is wrong.** `docs/engine-storytelling.md` proposes running the `recipe` mover on the CPU and a `fluid` mover on the GPU while sharing one fixed particle pool and claiming *"the core should not care where a mover runs."* That is physically incompatible with browser GPU APIs:

1. **Interleaved pool writes break uploads.** If pool indices `0..23999` interleave CPU-owned recipe particles and GPU-owned fluid particles, the CPU cannot upload its updated positions in one contiguous `bufferSubData` without clobbering GPU-owned particles. You need either partitioned contiguous pool ranges or a GPU-side masked scatter pass every frame.
2. **GPU → CPU handoffs and cross-mover reads stall or go async.**
   - Handing a particle from GPU `fluid` to CPU `recipe`, or letting a CPU `leaf` sample GPU `water` velocity, or snapshotting a GPU fluid for checkpoints requires reading GPU memory back to the CPU.
   - In **WebGL2**, `getBufferSubData`/`readPixels` is **synchronous and stalls the entire GPU pipeline** (often 5–15 ms on mobile).
   - In **WebGPU**, `GPUBuffer.mapAsync()` is **asynchronous (Promise-based)**—data arrives 1–2 frames late. You cannot run a synchronous fixed-step tick where a GPU mover hands particles or velocity samples to a CPU mover on the same frame!

**Concrete case.** Scene: *"Water pours into a cup (GPU fluid), carries a floating leaf (CPU recipe), then rises into a sentence (CPU recipe)."* Every single tick, the CPU leaf stalls waiting for the GPU water velocity sample, and every transfer tick from water to sentence blocks on `mapAsync`—destroying frame pacing and fixed-tick determinism.

**What to change.**
- **Enforce single-residency per simulation tier:** Either **all active movers run on CPU/WASM** (rendering uploaded to WebGL2/Three.js each frame), OR **all active movers run on GPU (WebGPU compute)** (with the CPU only pushing tiny uniform/beat/anchor structs to GPU each tick and rendering directly from GPU storage buffers with zero readback).
- Never design a shared pool where CPU and GPU movers trade particles synchronously mid-frame.

---

### Finding 4: Checkpoints are affordable in RAM for PBF, but cold seeks, backwards playback, and stateful `R` recipes break the map's assumptions

**What is wrong.**
1. **The map contradicts itself on `R` + backwards time.** `engine-storytelling.md` tags almost everything `R` (*"worked out from the clock. Cheap, exact to replay"*) and under Section 8 says *"Backwards. R for recipes; C things need recorded state."* **False!** Because the post-review `recipe` mover is **stateful** (particles integrate velocity with drag, age, and irreversible transfers), you **cannot** run it backwards from the clock! Reversing `dt` turns damping $e^{-\gamma \Delta t}$ into exponential explosion $e^{+\gamma \Delta t}$, and dissolved/transferred particles cannot un-transfer deterministically. Only a pure *stateless* shader (the old player) plays `R` backwards without recorded state.
2. **Checkpoint memory vs. cold-seek latency for a particle fluid:**
   - *RAM cost (verified math):* For 24k total particles (10k PBF fluid), one full simulation snapshot is **~1.0 MB** (~864 KB core pool `pos`/`vel`/`owner`/`slot`/`age`/`fade` + ~100–180 KB PBF private state, rebuilding spatial hashes on restore). At one checkpoint every 5s over a 60s page = **~12 MB RAM**—affordable on phones! (Note: a 3D grid-based FLIP fluid would add 4–16 MB *per snapshot*, which is *not* affordable on iOS Safari.)
   - *Cold-seek cost **[Guess — benchmark needed]**:* Checkpoints only help *after* you've simulated forward once. When the Studio AI edits a pouring-water scene and asks for a still at `t = 15s`, the engine must simulate 450 ticks × 4 PBF sub-steps = 1,800 neighbor searches cold. On a desktop WebGPU GPU that is plausibly **0.2–0.8s**; on a phone CPU/WASM it is likely **8–25s**—far too slow for interactive scrubbing.
   - *Backwards playback cost (verified math):* Playing 10s of *any* stateful mover (recipe *or* fluid) backwards at 30 fps requires recording **render-only frames** (quantized `pos` + `fade` + `look`, ~12 B/particle × 24k × 300 frames ≈ **86 MB** uncompressed, ~25–40 MB delta-compressed)—distinct from simulation checkpoints, and must be explicitly budgeted.

**Concrete case.** A Studio edit on *"water pours into a cup, then runs backwards back into the pitcher"* (`Section 1` + `Section 8`). Under the current design, the `recipe` parts can't actually reverse without a frame recorder either, and a cold still at `t = 20s` stalls the phone.

**What to change.**
- Separate **simulation checkpoints** (every 5s, ~1 MB each, for forward-seeking from cached history) from an explicit **render-frame recorder** (only enabled on scenes that actually use a `reverse` beat, capped at e.g. 10s / 30 MB).
- Fix `engine-storytelling.md`'s definition of `R`: admit that the stateful recipe mover is *replayable forward from a seed*, **not** "worked out directly from the clock" or freely reversible.

---

### Finding 5: Weighing the socket against the three real alternatives

The proposal's own caution is right: a socket invented before Mover #2 exists almost always gets the seam wrong. Weighing the four options honestly:

| Option | What it unlocks | What it costs | Verdict |
| --- | --- | --- | --- |
| **A. Core + 5 separate movers** (`recipe`, `fluid`, `grains`, `flock`, `cord`, `contact`) | Clean conceptual story on paper. | Duplicates spatial hashing, SDF collision, and checkpointing 4×; creates $5 \times 5$ handoff discontinuity bugs; cannot do two-way coupling; breaks on CPU/GPU split. | **Reject** as a multi-solver plugin socket. |
| **B. Core + Recipe + ONE Unified Particle Solver (XPBD / FleX model)** | One constraint solver covers **fluid (PBF), grains (friction/contact), cord/cloth (distance/bend), rigid shards (shape-matching), and flock separation** with *zero* handoff pops and real two-way interaction (leaf on water, snow on branch). Skips neighbor search completely when no computed thing is active. | Real engineering complexity (~1,500–2,500 lines of tight math); needs WebGPU compute on phones for >5k active computed particles **[Guess]**. | **Best long-term architecture** *if* live interactive computed physics is truly required. |
| **C. Recipe-only live engine + Offline-baked physics playback** | Pouring water, crumbling mountains, hourglasses, cloth, and splashes play at **60 fps on any phone**, 100% deterministic, instant seek, trivial backwards playback, zero WebGPU requirement. Handoffs to/from live recipe particles work seamlessly via `(pos, vel)` at the clip boundary! | Baked clips cannot react to *live* reader touch/tilt; bandwidth is ~2–5 MB compressed per 10s hero clip (fine for 3–5 hero pages, not every page); Studio baking adds 2–5s wait on edit **[Guess]**. | **Best near-term bridge**—gives Craig "no limits" visually for non-interactive scenes *immediately*, without blocking the book on a WebGPU XPBD solver. |
| **D. Existing engine (Unity/Godot/Rapier)** | Off-the-shelf rigid bodies (Rapier) or full studio (Unity). | Unity/Godot add 15–30 MB downloads and break web-page text integration; Rapier only solves `contact` (tumbling stones), not particles/fluids/forms. | **Reject** monolithic engines; **keep Three.js** only for rendering/glTF. |

**Recommendation:** Build **Core + Recipe + Shared Medium + Baked-Clip Form** now (Option C), designed with the exact `nominalParticleRadius`, SoA buffers, and SDF medium so that **Option B (one Unified XPBD solver)** can plug in later as the *single* computed backend if live interactive pouring/piling proves worth the WebGPU cost.

---

### Finding 6: Revisiting the three Review-1 disagreements under "no limits"

Craig's sharpened position (*"push limits, no corners cut, true pooling/pouring not ruled out"*) changes two of my three earlier answers:

1. **Noise-based flow vs. Solved 2D sheet (now with pouring/pooling wanted):**
   - **My answer changed:** Neither Bridson curl-noise *nor* a 2D Eulerian velocity sheet (`sheet of water`) can pour into a cup or pool! That makes the 2D Eulerian sheet a **dead end**—it pays computed-physics complexity without solving free-surface pooling.
   - **New call:** Keep **Bridson curl-noise + SDF** for all flowing `R` scenes (rivers, wind, mist—fast, 3D, cheap). Skip the 2D Eulerian sheet entirely; when true pooling/pouring is wanted, go straight to **particle PBF/XPBD** (baked offline first, live WebGPU later if needed).
2. **Processor (CPU/WASM) vs. Graphics Card (WebGPU):**
   - **My answer changed:** CPU/WASM at 30 Hz is still ideal for a 16k–24k `recipe` + small `flock`/`cord` engine (plus baked fluid playback), **but** if Craig wants *live interactive* 15k–25k particle fluids/grains on phones, CPU/WASM will not keep up **[Guess — settle via Experiment in Section 5]**, and a CPU/GPU hybrid breaks the shared pool (Finding 3).
   - **New call:** Choose **one residency**: either **All-CPU/WASM + baked heavy physics** (broadest phone support, deterministic, simplest) OR **All-WebGPU compute** (for live interactive XPBD, with CPU/WASM recipe fallback on older phones). Never split the live pool across CPU and GPU.
3. **Closed vocabulary vs. Small written formula:**
   - **Unchanged — actually reinforced by the map.** Even a 130-item map missed whole storytelling categories (Section 4). A closed vocabulary will repeatedly tell Craig "unsupported" on contemplative motifs (neural pulses, harmonic resonance, unfolding fractals). Keep plain data as the 90% default, with a **pure, stateless, clamped formula hook** for custom analytic fields and parametric forms—never for stateful physics or ownership.

---

## 4. What the Map Missed, and What It Tagged Wrongly

### Whole categories missed by `docs/engine-storytelling.md`
1. **Built spaces, thresholds, and vessels:** Rooms, doorways opening into light, windows, corridors, stairs, bridges, bowls/cups, mirrors, pages of a book turning. Crucial spatial metaphors for an inner-world book (enclosure, threshold, sanctuary) and essential as physical containers for `C fluid`/`C grains`.
2. **Body interiority & neural/vascular/cellular emergence:** Pulses traveling along nerve pathways, veins, mycelium, cellular division, lotus/origami unfolding layer by layer. Directly central to a book about *sensation, pain, and bliss*, yet almost absent.
3. **Celestial & atmospheric cycles:** Sunrise/sunset, eclipses, moon phases, clouds parting to reveal night, seasonal turning (bloom → wilt → frost → thaw).
4. **Page-text choreography & negative space:** Particles flowing *around* the live DOM text column, resting on top of a printed line, lifting an actual word off the manuscript, split-screen/diptych contrasts (pain vs. stillness side by side), and **negative-space silhouettes** (darkness carved out of a luminous field—figure as absence, not glowing dots).
5. **Tactile & painterly media qualities (`L` beyond lighting):** Wet ink bleeding into paper, charcoal dust, calligraphic stroke width, dark absorptive ink on a bright background (impossible with additive-only glowing dots).
6. **Narrative cause-and-effect chains:** Event-driven sequences where a physical outcome triggers the next beat (*spark reaches dry wood → ignites; vessel overflows → spills; key touches lock → boundary opens*).

### Specific lines tagged wrongly

**Tagged `R`, actually need `C`, `L`, `I`, or authored assets:**
- **`Time: Backwards. R for recipes`** → **Wrong.** Stateful recipes (with velocity drag and transfers) are irreversible without recorded frames (Finding 4).
- **`Water: Rain on a window running down. R`** → **Wrong if uncompromised.** Real window droplets pause from surface tension, *merge* on contact (`C`), accelerate when heavy, and leave wet trails (`L`/state). A clock recipe looks like uniform sliding dots.
- **`Earth: Something buried being uncovered by wind. R`** → **Needs `L` (occlusion/covering).** Additive glowing particles shine straight through the sand covering them; you cannot "uncover" without opaque covering or faked alpha reveals.
- **`Living things: A figure walking/running/sitting/bowing; A hand opening/reaching/holding; Two figures embracing. R`** → **Misleadingly tagged `R`.** These aren't particle recipes—they are **3D skeletal animation assets** (rigging/mocap/keyframing). Calling "two figures embracing" `R` hides months of animation asset work behind the same letter as "a spinning spiral."
- **`The invisible made visible: A boundary: something that cannot pass, and then can. R`** → **Needs `C` (surface collision/SDF clamp)** whenever particles move freely under turbulence/wind; soft force walls let fast particles tunnel through.
- **`Water: Waves breaking; spray on a rock. R`** → **Optimistic.** Swell is `R`; breaking barrels and water sheeting around an arbitrary rock silhouette look obviously mechanical as formulas (`engine.md` itself admits this).
- **`Air: Leaves or petals tumbling. R`** → Needs either per-leaf carried 3D frames (`T.4`) or oriented 3D particle sprites (rotation state is missing from the particle schema).
- **`Where we stand: Travelling in: a point becomes a world. R`** → Needs dynamic LOD / recursive point generation; a fixed pool just magnifies one blurry dot.

**Tagged `C`, where `R` or load-time precomputation suffices:**
- **`Air: Wind in grass, in hair, in a field of flowers` (`C cord`)** → Grass and flowers do **not** need a cord constraint solver; an analytic arc-length-preserving cantilever bend driven by wind at the root is `O(1)` and completely convincing. Reserve `C cord` for tangled hair, hanging cloth, or taut ropes pulled by moving objects.
- **`Earth: Snow settling into drifts` (`C grains`)** → Static-roof drifts only need a 1D/2D height-field accumulator (`O(1)` per flake), not a full 3D granular physics solver.
- **`Living things: A vine that finds its way around what is there` (`C`)** → For static obstacles, compute the obstacle-hugging path **once at load time** (<2 ms in JS) and play it back as pure `R` growth-order reveal.
- **`Fire: Fire spreading by itself through what it touches` (`C`)** → On a static sketch/leaf/page, precompute a weighted burn-arrival map once at load time (just like `picture.js`'s `growthOrder`) and play as `R`.

### What matters most for *this* contemplative book vs. expensive decoration
For a storybook illustrated from hand-drawn sketches:
- **Core soul (invest heavily):** Section 4 (*the invisible made visible*—energy flow, attention narrowing/widening, tension/release, stillness), Section 5 & 10 (*metamorphosis & page-to-page continuity*), Section 6 (*words & handwriting*), Section 8 & 9 (*tempo, breath, voice reactivity*), plus **`L` drawing craft** (soft depth-of-field focus, warm local light halos, subtle shadows/covering, ink-like organic stroke growth). Emotional resonance here comes from *rhythm, light, negative space, and transformation*—95% of which is `R` + `L` + `I`.
- **Expensive decoration (high cost, low emotional ROI unless a specific chapter demands it):**
  - *Pouring water into a cup / rising flood (`C fluid`)*: Highest engineering and phone-GPU cost on the entire map; visually reads like a tech demo rather than contemplative ink-and-light illustration. **Cost:** weeks of WebGPU PBF/XPBD work + mobile thermal risk. **Payoff:** literal liquid accumulation.
  - *Hourglass sand / tumbling stones / shattering shards (`C grains`, `C contact`)*: High solver cost for literal mechanical physics easily approximated by recipes or 1–2 baked clips.
  - *Full articulated 3D humans embracing (`Section 2`)*: Months of character rigging/animation; hand-drawn traced sketches morphing smoothly fit this book's voice far better than procedural 3D mannequins.

---

## 5. Order of Work and the One Experiment

### Order of work (nothing built gets thrown away)
1. **Core Spine + Three.js Renderer + Shared Medium:** Fixed particle pool SoA, fixed 30 Hz tick + render-time interpolation, unified beat timeline (`tempo`, `life`, `inputs`), Three.js `Points` renderer upgraded with depth-of-field softness, local light tinting, and optional alpha/depth covering (`L`), plus the `Form` interface (`sample(slot, phase) -> { pos, weight, order, look }`) wrapping traced sketches, words, growth order, and `picture.js`'s procedural walkers.
2. **Recipe Mover + SDF Medium + Checkpoints:** Analytic fields + Bridson curl-noise with SDF obstacle deflection + cantilever bend for plants + trail buffer for threads + carried frames for leaves + 5-second checkpoints + telemetry (`A.4`) + filmstrip capture for the AI. This ships ~85% of the map and replaces the old player cleanly.
3. **Baked Trajectory Form (`BakedCacheForm`):** Plays compressed offline-simulated fluid/grain/cloth clips directly through the core pool, handing particles seamlessly to and from live `recipe` things with `(pos, vel)`. Unlocks "no limits" for non-interactive hero moments on every phone.
4. **Optional Phase 4 (only if live interactive computed physics is still demanded):** One **Unified XPBD solver** (PBF fluid + grains + cord/cloth + rigid shards + flock separation) sharing the exact same pool and SDF medium—only after the experiment below proves the target hardware can sustain it.

### The one experiment to run BEFORE writing the core
**A 2-day "Two-Mover Handoff & Interaction Spike" on two real phones** (e.g., iPhone 13/Safari + mid-range Android/Chrome):

- **Scene:** *Water pours into a cup (`PBF fluid`), a floating leaf (`recipe`) rides the rising surface, a hand (`recipe`) sweeps through the falling stream to part it, then on a beat the pooled water rises out of the cup and forms a glowing word (`recipe`).*
- **Build it twice (minimal throwaway code, no UI):**
  1. **All-CPU/WASM (30 Hz):** 16k total particles (6k PBF fluid + 10k recipe).
  2. **All-WebGPU Compute (30 Hz):** 24k total particles (10k PBF fluid + 14k recipe).
- **Measure:**
  1. Sustained `p95` frame time over 3 minutes (catches mobile thermal throttling).
  2. Visual quality of `recipe -> fluid` (pressure pop?), `fluid -> recipe` (Morton-sorted vs unsorted tangles?), `cup -> fluid` (wall tunneling?), and `fluid -> leaf` (surface stability?).
  3. Cold seek time to `t = 15s` and snapshot size/latency.
  4. Whether WebGPU runs cleanly without context loss on the oldest phone Craig cares about.
- **Decision it settles permanently:** Whether live computed physics fits in CPU/WASM, requires going **all-WebGPU**, or should be **baked offline** into a CPU/WASM recipe engine—and it validates the real `SharedMedium` + `added[]`/`removed[]` contract against Mover #2 *before* the core is locked.

---

## 6. Questions Only the Author Can Answer

1. **Interactive vs. authored heavy physics:** When you imagine water filling a cup, sand piling in an hourglass, or a mountain crumbling, does the *reader* need to poke or tilt it live—or is it a choreographed illustration that plays with your voice? (If choreographed, offline-baked playback delivers cinema-grade physics on every phone for 1/10th the engine complexity.)
2. **Aesthetic of dark vs. light (`L`):** Should particles ever be able to *hide* what is behind them (opaque ink, smoke blocking stars, sand burying a buried object) and cast shadows, or is Dotwork strictly luminous glowing dust on black?
3. **Human figures & hands:** When the map says *"a figure sitting down, bowing; two figures embracing; a hand opening,"* do you imagine hand-drawn traced sketches morphing between poses (art-directed, poetic), or 3D rigged particle puppets moving in full 3D space?
4. **Device floor for "no limits":** If live computed fluids/grains require WebGPU, are you willing to require modern WebGPU devices for those scenes (showing a baked clip or recipe fallback on older phones), or must every reader on a 4-year-old phone see identical live physics?
5. **Backwards time:** Is reversing a live physics scene (water un-pouring back into a pitcher) an actual story beat you want, or a nice-to-have? (Supporting reverse on stateful scenes requires a dedicated frame-recording budget.)
6. **Formula escape hatch:** When you prompt an effect that is not in the fixed recipe list (e.g., neural pulses traveling through a body, or harmonic standing waves), do you want the AI to write a tiny sandboxed math formula for the field/form, or do you prefer the Studio to say *"not supported yet"* until we add it to the engine?
