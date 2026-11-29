Dotwork particle engine review
1. Verdict
Keep one population, one owner per particle, and a score tied to the words. The proposed sentence explains how a gust moves dust, but it cannot decide which grain fills a letter, what keeps a rock rigid, or which past a still should reproduce. Keep form animation and timing directly evaluable from the clock, and retain simulation state where a scene can show its effect, particularly during handoffs and in a river responding to an obstacle. I would settle the continuity, replay, and allocation contracts before replacing the player.
2. Findings, most serious first
Reviewed the design, acceptance criteria, marker document, score and picture player at 4a958cd. Case means a conclusion from tracing the rules, source means a property of the existing player or cited system, and guess means a prediction that needs measurement or artistic judgment. All proposed limits below are trial targets. No implementation, device benchmark, or model evaluation was run.
1. A scene and a clock do not identify a picture
Case. Enter the fountain just after the cube explodes. Enter it again after the journey ends in black. At the first visible tick one history has bright particles moving outwards, the other has only sleepers. S.1 and P.3 preserve the difference. B.6 and B.7 cannot recover either particular history from the fountain and a time alone. Even the word “start” has two meanings here.
Change. Give live navigation and isolated preview distinct starting conditions. A page turn carries the actual world forward. An isolated still starts from a published, seeded background snapshot and resolved cue times. A seek that promises to reproduce a reading uses a snapshot of that reading and its ordered inputs. Save particle positions, velocities, owners, form slots, ages and fades, body poses, fluid state, active eases, transfer remainders and tick/seed state. Include view and quality settings where they affect the result. Invalidate snapshots after an edited cue or asset. A backward seek can restore state off screen and fade to it. It cannot simultaneously retrace history exactly and give every visible grain a continuous forward journey.
Source. Keep the existing division of labour. Marks identify pictures, scheduleOf supplies arrivals, playingAt supplies local time and departure, and at evaluates interrupted settings. The player also advances an idle phase while held, uses a visual clock for shimmer, and supplies voice and pointer inputs to written movements. A frozen score alone does not freeze its pixels. Specify a capture clock for every visual input. The existing capture deliberately crops the center, which would conceal failures at the edge of a moving view.
2. There is no spare pool hidden outside the view
Case. Give a visible river all 20,000 particles. Pan until a cloud asking for 8,000 comes into view with the whole river still on screen. Keeping all the river particles and drawing the requested cloud needs 28,000 owners. Borrowing, fading the exchange, and making the remaining points brighter all change the river or delay the cloud. Also, looking away from paper as it fills must not empty it. V.5 currently lets a camera movement alter the story.
Change. For a quality tier, budget the maximum simultaneous stage contents including the outgoing fade. Reserve a stable count for each visible subject across that interval. Under shortage, apply the same fraction of requested counts, apportion integer leftovers by stable ID, and report requested and granted counts. Define V.6 relative to those admitted counts. If a single grain must survive, protect that minimum when admitting the scene or report that the tier cannot depict it. Cull drawing freely. Recycle only interchangeable flow particles outside a padded view, after they fade. Keep the membership of the paper and the path of the leaf when off screen. Remove view-driven reassignment from the first version. None of N requires the camera to steal a particle.
3. A transfer can choose an owner. It cannot by itself stage an entrance or settle a dispute
Case. Two grains cross the same corner of an empty sheet during one tick. “On arrival” gives both the same nearest place. If the sheet's extent is derived from its members, neither can arrive at an empty sheet at all. A fast grain can cross the whole sheet between samples. S.1 has the converse problem when two new forms both want the nearest background grain. These are matching problems even when there is no fluid.
Change. Give forms stable, numbered sample places and receiving geometry independent of occupancy. Detect crossings along the travelled segment in the receiver's local frame, including receiver motion. Resolve competing transfers in declared order, then competing arrivals by tick and particle ID. For each arrival, claim the nearest free slot within a stated local radius, breaking ties by slot ID. With no local slot, continue in the source thing. Preserve position and velocity at the claim and ease the grain to its slot. Use the same reservation discipline for load and split. This makes local filling testable. If a stationary trickle at one corner must eventually fill distant corners, add an explicit spreading rule or author the stream to sweep the sheet. Local arrival alone cannot promise that outcome.
Case. A fountain nozzle can be far from every sleeping grain. P.3 and M.7 forbid placing a grain there instantly, irrespective of whether anyone can see it. On transfer to reserve, P.4 simultaneously asks for an undrawn grain and a visible fade. An explosion asks for both unchanged velocity and a push.
Change. Keep one ownership operation. Treat scheduling, choosing particles, and their entry/exit appearance as separate decisions. An awake handoff preserves position, velocity and instantaneous appearance. Fade out under the old owner, enter reserve at zero opacity, allow dormant placement and initialization at zero opacity, then fade in under the new owner. Reset lifetime on wake and keep a separate owner-entry tick for rules such as “smoke for two seconds.” Start an explosion with a finite outward force pulse after handoff. Keep a rainbow look on the fragments until it eases into the background look. The fountain exception weakens literal P.3/M.7 and should be written there. If sleeping grains must also travel continuously, the author must accept nozzle startup latency.
4. Hold conflates returning to a target with preserving distances
Case. Two points at rest a unit apart belong to a rock. A localized gust hits only the left point. A finite spring to each home deforms the rock. Snapping both points to exact homes on the tick hold becomes full violates P.3 if they arrive displaced. A rooted flower needs its base fixed and tip free at the same hold value. A thread whose head takes a hairpin cuts across the bend if every follower simply aims at its predecessor.
Change. A form supplies identifiable target places over time. Use a damped return with bounded response for loose material, with per-place attachment weights where needed. For an assembled solid apply one shared translation and rotation to fixed local places. Ease scattered members into attachment before promising rigidity. The authored hold dial can select these defaults, but define the full-hold endpoint and assembly transition separately. For N.9, place ordered points at arc-length offsets along the head's remembered path. Bound sample spacing and define what happens when the head stops. This needs a short path history, not general particle interactions. A changing silhouette needs correspondence between samples, even at partial hold.
Least settled 3 and 4. For walking, use one authored loop of corresponding foot, leg and body samples plus a translating form. Match ground speed to stride so a planted foot stays put. Bake a rigged clip to the same targets if it supplies better source art. An engine skeleton is optional until a story needs retargeting or a foot finding unexpected ground. For a free leaf, first transport one pose by local sheet velocity and ease its heading toward the local streamline tangent, retaining the last heading at near-zero speed. This gives the turn in N.4. Physical spin in shear would require samples across the leaf and angular dynamics. A translating current in a straight channel should not make a leaf spin. Delay general rigid-body contacts until a scene needs them.
5. Water, a blocker, and an additive force describe three different operations
Case. In a constant current, adding the current velocity as acceleration makes a tracer keep speeding up. A particle advected with the water instead covers equal distances in equal times. A rock imposes a boundary on the sheet before any tracer samples it. Adding a repulsive force to tracers can leave a hole in the drawing while the computed current still runs straight through the rock. Blocking gravity with the same outline would make a pebble suspended behind a hand.
Change. Give quantities units. Sum accelerations, relax a tracer's velocity toward a carrier velocity over a stated response time, and apply obstacle boundaries in the carrier. Define sheet-local coordinates, thickness of influence, inlet/outlet and bank conditions, and the intersection of a blocker with the sheet. At the ledge, stop sampling the sheet and keep the last world velocity under gravity. Use a sheet through the illustrated hand for N.11 if planar mist suffices. True volumetric displacement would be a different requirement. Releasing the plane field in F.6 also needs a depth-bearing target, velocity or disturbance. Points at rest on a plane have no reason to leave it.
6. A stage is editorial structure. A view is a camera
Case. Play the journey as one list of word cues. Start lift, strengthen the cloud's hold, start a cloud-to-rain transfer, enable the river, ease the view downriver, and fade the last grains out. No instant in that sequence requires swapping a whole roster. If a stage deletes the cloud before the last rain transfer has run, the result depends on a second lifetime rule.
Change. Declare named things and fields once, and use beats to activate, ease, transfer and retire them. Stage labels can group beats for the author and preview. Remove the stage machine from the player. At simultaneous beats use stable written order for the same setting. An interruption samples the current value, cancels pending operations from the old run, and drains outgoing owners before retirement. A loop repeats cue times with a new cycle number. It does not reset the world. Materials likewise expand to versioned setting bundles. A beat can ease a number or a colour, while a change of owner, source, or driver needs a defined handoff.
Case. The view follows the candle as its last grain goes dark. There need be no particles in the camera and no force exerted on it. Folding it into an ordinary thing would need exceptions for ownership, reserve, blocking and budget. Share pose, easing and follow math with forms. Keep the camera separate, give it projection and composition bounds, and hold its last pose if its subject retires. Fit the named subject bounds into the usable page area on resize. An unlimited river cannot all fit while the view follows a leaf.
7. Plain data is a viable boundary only if unsupported requests have an answer
Case. A candle glows until the reader gets quiet. Beats can anticipate a pause in a recording. They cannot observe an actual pause in the reader's voice. A string holding a shader or an unrestricted expression would satisfy a superficial “plain data” check while restoring the programming language A.1 meant to remove.
Change. Use a closed, versioned schema with typed units, named assets, finite ranges, referential checks, default materials, and diagnostics that identify the field and accepted values. Reject executable strings at the load boundary. Skip invalid operations and dependent references in stable order, preserve independent things, and fall back to the background for an unusable scene. Return “unsupported” or offer an authored approximation when the schema cannot express an intention. Log such requests before adding a primitive. Put trusted implementations of presets in the player. Version assets, sampling and preset expansions so an old still can be reproduced.
Source. Existing v2 layers may contain GLSL and read voice, pointer and progress. Shapes also carry point order used for drawing-in. Preserve marks, cue timing and shape assets. Inventory saved scenes before promising migration. For a shader outside the new vocabulary, keep a published still or retain the versioned old player for old pictures, subject to the author's decision. Silent replacement with a default movement loses authored work. A.1 can hold for the new format without claiming arbitrary old GLSL can be translated.
AI authoring — guess. A model should manage “let the moon rise on the word home” with a known shape, a beat and defaults. There is no evidence yet that it will select readable scale, stable point correspondence, camera padding, capture radius, drag, gust wavelength, or flow response from one sentence. A still of drifting snow is compatible with opposite velocities. A single frame cannot diagnose foot slip, a reversed current, a jump, or a delayed cue. Provide a full-framing strip with labeled times before, at and after the cue, plus a short fixed-clock clip for disputed movement. Expose the admitted counts and transfer failures. Keep grid resolution, pressure iterations and solver time step outside the author vocabulary.
Experiment. Give a model the N prompts and the new prompts below without worked solutions, with a small fixed asset catalog. Repeat with paraphrases and two seeds for generation. Count valid first attempts, correct “unsupported” answers, and edits that change unrelated things. Have the author judge motion and word timing blind. Compare corrections from one still with corrections from a strip, with the same two-edit budget. Record how many asset references, overrides, and independent choices the model needed. Thirty lines cannot measure that.
8. WebGL2 can express the proposed workload. Phone speed and seek latency are open
Source and inference. Stable particle IDs can address alternating state textures, one texel per particle, or transform-feedback buffers for independent particle updates. Render a sheet in local coordinates with texture passes for advection, divergence, pressure iterations and pressure-gradient subtraction, including the rock boundary. A few body poses can update on the CPU against a coarse CPU carrier or in a tiny GPU pass against the same GPU sheet. Avoid reading back the whole river every tick. Drawing tens of thousands of points already has a precedent here (picture.js initializes 820 × 38 ambient points), but the old vertex shader does not pay for fluid passes, allocation, or saved history. WebGL2 transform feedback · Float render-target formats · Harris, GPU Gems ch. 38, especially §§38.3 and 38.5.4
The difficult GPU operation is exclusive allocation. An owner update that depends only on the old particle is one write to its own slot. Finding the closest unused grain for every form place is a many-to-many search with competing writes. A fixed-rate transfer also needs an exact count across grains. Try seeded indexed quotas and deterministic small batches of candidate claims, resolving occupied cells locally in stable order. Test these against an exact small reference, especially when all arrivals hit one cell. A CPU copy of a few known entrance candidates is cheap only if their positions are available there. Measure GPU readback stalls and report any departure from literal nearest-first.
What would need WebGPU? None of the named scenes logically requires it. Even a small neighborhood can be gathered by sampling a texture. A specific implementation using compute workgroups, read/write storage buffers and integer atomics for spatial bins or concurrent slot claims needs facilities outside core WebGL2. Multipass sorting, a smaller CPU allocator, or a bounded ordered thread avoid that dependency. Unordered atomic winners are a poor choice for repeatable gathering even on WebGPU. Test render-to-texture formats and framebuffer completeness on the actual device, and supply a still on failure. WGSL compute, storage and atomics
Replay. At 60 simulation ticks per second, minute five is 18,000 dependent steps from a cold start. Skipping drawing still pays every pressure iteration and transfer. A universal subsecond cold replay for arbitrary duration is untenable. Use the directly evaluable score for authored poses, checkpoints for simulated runs, and cached canonical stills for cold requests. A checkpoint bounds work only if it already exists. Budget its memory, creation time and eviction. For scale, 32,768 particles at an illustrative 48 bytes per particle cost 1.5 MiB per copy before sheet, body and scheduler data. A snapshot every second of a five-minute run would spend 450 MiB on particles alone.
Determinism. Fix the simulation tick, seed, event ordering, tie breaks, input history, viewport, scene version and tier for same-device comparisons. A float on the opposite side of a slot boundary can change an owner and every subsequent arrival. Fixed ticks solve frame scheduling, not cross-GPU floating-point agreement. On one device, compare state and uncompressed frames twice from the same checkpoint, including a contested arrival. Across devices, require exact ownership on small, well-separated fixtures. For the full river, trial a 95% overlap of the leaf silhouette, tracer counts within 5% in each populated river section, and cue onset within one tick at a common resolution. Have the author compare clips near the cutoffs before adopting those numbers. If exact cross-device ownership or pixels are a publishing requirement, bake the relevant playback, or use a specified integer reference for decisions and a canonical renderer for exported stills. Khronos GLSL ES 3.00, precision and invariance
Least settled 5 and 7 — proposed experiment, not a benchmark result. Fix an iPhone 13/Safari and a Pixel 6a/Chrome as trial floors and record OS, browser, drawing size and device pixel ratio. Run the river/rock/leaf and the corner-fill collision for ten minutes within the page layout. Start at 32,768 particles, one 128² sheet, 16 pressure passes, three body poses, 30 fixed ticks/s, and a pixel ratio cap of 1.5. Compare with half the points, a 64² sheet and a path-only river. Measure p50/p95/p99 frame time, CPU/GPU time where available, missed ticks, memory, temperature-related slowdown and legibility. Trial gate: p95 frame time ≤33.3 ms after warm-up, with the river still visibly parting and rejoining. Separately time cold and checkpointed seeks at 5, 60 and 300 seconds, through first displayed frame, aiming at p95 ≤250 ms for a warm Studio seek. Compare the result with sequential playback. Vary checkpoint spacing under a fixed memory budget. Repeat seeded runs across devices and report event counts and image differences. These results decide the supported tier, sheet size, seek promise and whether a more complex backend buys anything.
What prior systems would let us leave out
System
Lesson for this book
Unity Visual Effect Graph
Its spawn, initialize, update and output contexts distinguish choosing how many particles enter from setting initial attributes and drawing them. Use that distinction internally for the fountain and fades. A general node editor would add work to a word-driven authoring task. Unity contexts
Unreal Niagara
Significance and culling are explicit scalability decisions. Decide what detail the illustrated page can lose under pressure, then test that tier. A fixed pool by itself expresses no such preference. Epic scalability guidance
p5.js / Shiffman's particle systems
Emitter origin, initial velocity and lifetime are explicit in a small creative-coding example. Keep those concepts even if a fixed pool replaces allocation. The example's code-per-effect approach would give up A.1. Multiple Particle Systems
Reynolds's boids
Flocking depends on the positions and velocities of nearby agents. A common swirl makes a flock-shaped picture, but removing half the birds cannot make the survivors change heading in response. Declare that distinction before adding neighbor search. Reynolds on boids
Müller et al., position-based dynamics
Pinning a root and preserving segment lengths are constraints on positions. They explain what a scalar spring misses. Use pinned sample weights or a path for the named scenes first, and introduce constraint solving only for a required interaction such as a taut cord. Position Based Dynamics
three.js
The current renderer's ecosystem already supplies alternating compute textures and clip playback for bones or morph targets. Prototype the stateful river and baked walk on it. Owning the scene semantics gives no reason to replace projection, rendering and asset playback wholesale. GPUComputationRenderer · Animation system
Acceptance audit
Each row gives checkability as written, then the derivation or missing rule and a test. Yes has a decisive observation, partial has an observable core but lacks a boundary or tolerance, and no lacks an oracle or asks for an impossible guarantee. The last column names conflicting criteria or conditions. A dash means no independent conflict found. These are design tests reasoned through on paper.
Particle
Check
Derivation, missing rule or test
Conflict
P.1
Yes
Record pool capacity and stable IDs across page/story churn. A fixed pool supplies this, even if other GPU resources resize.
—
P.2
Yes
Count exactly one valid owner per ID every tick. After unload drains, only background and reserve may remain. Define when unload is complete.
S.2 during drain
P.3
Partial
Position continuity alone allows arbitrarily fast travel. Specify world units, finite speed cap and tick duration. For each continuously visible ID bound displacement by the sum of per-tick speed bounds times tick length, including body rotation. Test the projected picture separately with a stationary camera.
M.2/M.7 hidden placement, T.1 snap, B.7 seek
P.4
Partial
Specify a fade time and the zero-alpha tick of entry/exit. Interrupt halfway and resume from current opacity. Reserve membership alone supplies neither fade.
M.6 instantaneous sleep
P.5
Partial
Equal counts and equal fractions give different results for a one-grain star and a 10,000-grain sky. Check the declared apportionment, rounding and shortage report.
V.5/V.6
P.6
Partial
Finiteness is inspectable for a run. Define bounded valid inputs, degenerate shape/zero-vector handling, elapsed time and overflow recovery. Try huge finite speeds, zero-width sheets and bad assets against every state buffer.
A.4 must localize rejection
T.1
Partial
Ignore form at zero, test settling after a gust in the middle and pairwise distances after assembly at full. Requires distinct attachment semantics.
P.3/M.7 at capture
T.2
Yes
Load one fixture per listed form including none. Thread needs order in addition to target points.
—
T.3
Partial
Pose and scale have direct tests. Morph unequal point counts and a glyph with a hole. Specify slot correspondence and distribution of excess points.
T.1 during morph
T.4
Partial
Uniform, bent and shearing flows distinguish translation, heading and spin. Needs persistent pose and an orientation rule.
—
T.5
Partial
Define tolerable spacing and corner error. Run a hairpin followed by a stop. Independent attraction to predecessors is insufficient.
—
T.6
No
Specify which carrier honors blockers, how to construct its closed outline and the smallest resolvable feature. A sub-cell gap cannot reliably block a grid.
F.1/F.2 if all forces block
T.7
Partial
A point/edge pin is testable with a root-displacement bound under gust. Needs a pin mask or a pivot plus authored deformation.
T.1 uniform hold
T.8
Partial
Inspect preset expansion and track IDs through a change. Ease numerical response and state when discrete settings switch. Material names alone give no visual oracle.
B.2/M.7
T.9
Yes
Follow identifiable colored slots through rotation and split. Requires a defined member coordinate or stable rank for the gradient.
—
T.10
Yes
Change only look and compare world trajectories on identical ticks. Direct if rendering has no feedback into allocation.
V.5 if visibility drives ownership
Field / transfer
Check
Derivation, missing rule or test
Conflict
F.1
Yes
Put equal tracers on each side of a field edge, then cross it. Check response/owner. Define coordinates and edge inclusion.
—
F.2
Partial
Compare acceleration under wind plus gravity with their sum. A sheet velocity and a pin correction need separate semantics and update order.
F.5/T.6 if summed literally
F.3
Partial
Sample the gust at two places over time. Specify a spatial scale relative to the flower spacing and a measurable phase or amplitude difference.
—
F.4
Partial
Measure speed, width and tangent tracking on a straight path and a hairpin. At a self-crossing the two tangents compete. Choose a branch by path progress or specify blending.
—
F.5
Partial
Set a fixed inlet flux, gap and grid. Check higher mean speed through the throat, low flux through the mask, downstream recirculation in a specified wake fixture, and equivalence after tilting. A wake needs suitable flow conditions.
T.6 arbitrary outlines
F.6
Partial
Test bounded distance to the plane after a settling interval. Release an exactly still, planar set: turning off attraction supplies no depth impulse. Specify the restoring 3D influence.
V.2
F.7
Yes
With no scene, measure drag after a kick and bounded background drift. Scope the drift/response to background members so a star held still is unaffected.
P.2 if “at rest” means zero speed
F.8
Partial
Compare direction of circulation at a known radius and define finite behavior on the axis. A point in 3D also needs a plane or axis.
P.6 at the center
M.1
Partial
Exercise burst/rate crossed with each selector. Specify fractional rate carry, eligibility, priority and exhaustion. Ownership alone supplies the commit.
P.5/M.4
M.2
Yes
Start entirely asleep. Count eased-in grains at the nozzle per simulated second until the pool is exhausted. Needs hidden initialization and a launch velocity or force.
P.3/M.7
M.3
Yes
Count cloud losses equal to rain gains before any return. Disable automatic top-up and apply gravity to the receiver.
V.5/V.6 if thinning is forbidden even when authored
M.4
Partial
Send two arrivals toward one slot, then hit a moving empty form and a full one. Check uniqueness, locality, segment crossing and overflow. Needs reservation.
T.1/M.7 if filling snaps
M.5
Partial
Measure positions and velocities immediately before and after transfer, then outward motion and decay. Specify pulse duration and a settling tolerance.
M.7 if push is instantaneous
M.6
Partial
Specify which age, threshold and region crossing, then count departures on the eligible ticks and check fades.
P.4
M.7
Yes
Compare world position/velocity at the ownership boundary before the next integration. Requires conversion from moving form coordinates and a rule for appearance.
M.2/M.5
M.8
Yes
Verify disjoint output sets whose union is the selected input, including an odd grain and empty destination. Requires deterministic split shares/remainders.
—
Time / scene
Check
Derivation, missing rule or test
Conflict
B.1
Yes
Resolve marked-word offsets, missing-timing fallback and a departure cue in the host, then test their tick indices. Scene end on manual navigation is an input.
L.4 if engine reads words
B.2
No
Numeric easing and transfer switching are checkable. There is no halfway value between two owner IDs or between a thread and no form. Enumerate continuous channels and discrete operations.
M.7/T.8
B.3
Partial
Compare the journey's ordered operations with and without stage labels. Labels can compile away. “AI slices narration” has no criterion for a good cut.
S.2 if stage deletion is immediate
B.4
Yes
Interrupt easing at 40%, including on the same tick. Verify value continuity, replacement order and cancellation of pending transfer work.
—
B.5
Yes
Run two cycles and count cues. Specify loop endpoint inclusion and whether a transfer repeats until its source empties. Walking also needs pose correspondence.
—
B.6
Partial
Replay identical initial state, version and inputs twice. Define image tolerance, same-device scope and cross-device semantic checks.
S.1/B.8 under different histories or tiers
B.7
No
“Well under” lacks a device, duration and cold/warm definition. Report seek percentiles separately for canonical start and an available checkpoint.
S.1 history and unbounded cold replay
B.8
Partial
Replay one input trace at 30/60/120 Hz with the same fixed simulation tick and tier, compare at tick boundaries. Specify overload and interpolation policy.
B.9 during suspension, L.2 degraded tiers
B.9
Partial
Suspend for 60 s with audio stopped, then with audio continuing. Freeze simulation time in the former. In the latter restore the target cue off screen and fade. Define allowed return latency.
B.8/P.3 if instant audio catch-up must also travel
S.1
Partial
Nearest to which slot, in what metric, with what tie rule? Test two equidistant donors and a black predecessor. Ease new field strengths from zero.
S.6 reserve-only start
S.2
Partial
Count released IDs, measure decaying field strength and bound speed at handoff. Need a drain lifetime, a drag time and a settling threshold.
S.6 intentional black
S.3
Partial
Interrupt a moving body and an in-flight gather by forward/back/skip. Assert the revised P.3 at each tick. Navigation can be one operation if an exact seek has its own contract.
B.6/B.7
S.4
Partial
After ten switches count IDs and stale emitters. Define “calm” by an interval and bounds after the final cue, or test only for unintended motion. The last scene may itself be an explosion.
M.5 if immediate calm required
S.5
Yes
Load an empty roster, let departures complete, inspect default ownership and drift.
S.6 needs explicit authored black
S.6
Partial
End in black, advance, and verify a nozzle wakes the requested reserve IDs. Needs a wake path when the background has no donors and a rule preserving black until next cue.
S.1/P.4
View / authoring / limits
Check
Derivation, missing rule or test
Conflict
V.1
Yes
Place identical grains at two unclipped depths. Perspective supplies apparent size, fading needs an explicit depth curve. Bound both near the camera.
—
V.2
Partial
Go from flat to deep with zero depth velocity. Needs a 3D target or field after release as well as F.6.
F.6 alone
V.3
Yes
Follow one translating form, interrupt midway and measure camera pose continuity. Define the target when the form is empty or retired.
—
V.4
No
Name the subjects and safe rectangle. Test their projected bounds in portrait/split and landscape. Off-screen river reaches are intentional.
V.3/V.5 if “nothing” means the entire world
V.5
Partial
Pan away and back while a leaf drifts and paper fills. Inspect persistent owners and edge pops. Requires quotas, off-screen policy and padded visibility.
P.3/P.5/V.6/B.6
V.6
No
Compare river density before/after the cloud appears in a fixed view. Only admitted counts have a guarantee. State density tolerance, viewing size and intentional thinning exception.
P.1/P.5/V.5
A.1
Yes
Accept only typed, bounded operations and declarative assets through every loader. Reject shader/expression payloads. Test existing v2 code via the chosen migration path.
Old shader scenes if parity promised
A.2
Partial
Count only after defining canonical formatting and what external assets/presets may hide. Also count decisions and overrides.
N.10/N.14 if complexity is merely moved to assets
A.3
Partial
Diff a working sheet scene before/after adding a blocker. A path-only river lacks obstacle boundaries. Specify the starting scene or let the carrier upgrade be explicit.
F.4/F.5
A.4
Partial
Supply invalid range, missing form and dangling target alongside a valid moon. Check diagnostic location, repair hint and independent playback. Cyclic or wholly invalid input needs a defined fallback.
P.6 if bad data reaches solver
A.5
Yes
Request an unmounted scene ID and cue times, inspect full-size framing and verify live state is untouched. Requires isolated rendering, assets and canonical start.
B.6 if expected to match an unknown reader history
A.6
Partial
Normalize units, orientation, sampling and IDs for sketch, text, trace and mesh. A static point set loses a rig's pose/skin correspondence. Test shape and animation separately.
N.10 if a static import must walk
L.1
No
Device, pool, frame deadline and sustained workload are open. Use the ten-minute trial above, including overdraw.
—
L.2
Partial
Disable float targets, deny a context, then lose one mid-page. Require readable text and an available fallback for each published scene. This is partly a host responsibility.
L.4 if engine must deliver the page
L.3
Yes
With reduced motion, compare successive positions and camera poses during transitions, background drift and a walk. Permit only crossfades of fixed pictures. Needs a distinct presentation path.
B.8/V.3 if unconditional
L.4
Yes
Feed scene, resolved cue times and clock from a minimal host. Manual navigation also supplies entry state and departure events. Keep token resolution and fallback page layout outside.
B.1/A.5 if taken as engine integrations
L.5
Partial
Compare a small CPU reference at fixed ticks for ownership, force response, flux at a blocker and interrupted assembly. Set numerical tolerances. A second implementation does not establish which rule is right.
B.6 if pixel identity required
The named scenes as acceptance tests
Here “partial” means an engineer could produce an illustration and still reasonably disagree about whether it passed. The observation in the last column would narrow that disagreement.
Scene
Check and derivation
Decisive case, missing rule or conflict
N.1 Spiral
Partial. A spiral form with authored turn suffices for a rotating spiral.
Track a colored point. If it must run outward along the spiral, specify a path flow and endpoint behavior instead.
N.2 River and rock
Partial. Needs the sheet solver and blocker.
Add the rock midway. Track flow on both sides and downstream circulation under the F.5 fixture. A gap in tracer density alone fails. A.3 depends on starting with the sheet.
N.3 Flowers
Partial. Spatial gusts supply different forcing.
Mark the roots and tips. Roots must remain fixed while tips move by differing amounts. Requires local pinning and a perceptible gust scale.
N.4 Leaf
Partial. A shared transported pose can supply it.
In an S-bend track the leaf's heading, centroid and fixed tip-to-stem distance. T.4 needs a rule for turning.
N.5 Idea cloud drifting in
Partial. Loose targets on a traveling form can supply it.
Measure cloud spread during arrival and after a gust. Establish an acceptable silhouette with the author. Pure free drift can disperse indefinitely.
N.6 Idea to paper
Partial. A curved path, two transfers and a glow describe the sequence.
Check that the near edge fills first, each slot once, and note whether the glow is word-timed or starts when the last slot fills. Only the former has a beat trigger. M.4 needs allocation.
N.7 Plane, sphere, cube, explosion
Partial. Plane field, 3D form targets, pose and a release suffice with explicit handoffs.
Track one off-center grain through flattening, morph and release. Test cube distances only after assembly. Give the pieces their rotational velocity plus a subsequent outward pulse. P.3, T.1, M.7 constrain the transitions.
N.8 Fountain
Yes for the basic event. Reserve, rate, launch and gravity can draw an arc.
Start fully black with every sleeper far from the nozzle. Requires the dormant-placement exception or a delayed entrance.
N.9 Golden thread
Partial. Ordered form and a head path place the line through rings.
Head doubles back through a ring. Check follower passage, order and maximum gap. Simple pursuit can cut the corner.
N.10 Animal walks
Partial. A loop of corresponding poses can satisfy a recognisable walk.
Track a foot in stance against the ground and look for a sudden jump at the cycle seam. A single translated animal silhouette fails this reading. Requires a suitable asset.
N.11 Hand in mist
Partial. Moving sheet boundary suffices for an illustrated slice.
Move the hand across an initially still mist. Trace displaced particles ahead and refilling behind. Masking out points inside the hand fails. A deep view around the fingers would require more than one planar boundary.
N.12 Leaf to rainbows
Partial. Ease river opacity separately, then release leaf members with a stable gradient.
Follow the same colored fragments after release. Immediate inheritance of the background look loses the rainbow. Clarify whether each fragment cycles through colors or the fragments together span a rainbow.
N.13 Water, wind, smoke
Partial. Versioned material presets can change the same IDs' field response.
Mark three grains. Inspect carrier following, lateral transport and buoyant rise at agreed beats. Clarify whether “wind” means visible carried dust or a field that pushes something else.
N.14 Journey
Partial. Beats suffice for the whole sequence; local capture, flow budget and wake rules still matter.
Check the ordered ownership changes at rain/river entry, downstream world velocity at the ledge and zero opacity before sleep. Pan back upstream mid-fall. The ledger must still balance.
N.15 Any interruption
Partial. General navigation needs continuing state and cancellation.
For each ordered pair of the first fourteen, interrupt during entry, transfer and departure where present. Check P.3/P.4, owner sum, stale callbacks and the destination after settling. Include reselecting the same scene. B.7 exact seek is a different operation.
The worked exercise X introduces no additional pass criteria. Its individual claims are tested above: X.1 in M.1–M.8, X.2 in T.8/N.13, X.3–X.4 in V.3/V.5/V.6, X.5 in F.1/N.14, X.6 in S.6, X.7 in T.9/N.12, and X.8 in B.3/N.14.
3. New scenes used to try to break the design
The middle column uses only the proposed parts, down to the point where the description runs out. The last column gives the result of tracing it. A missing capability is a reason to ask about the author's intent before enlarging the engine.
What an author might ask for
Attempt in the design vocabulary
Result
Two shutters open onto dawn. The light waits for the word “morning.”
Two drawn shutter forms, full hold, each anchored along its outer edge. A still gold sun thing behind them. At “morning” a beat turns each shutter about its anchored edge.
Expressible as motion. The pivots stay on their hinges. Conditional as a reveal. A sparse shutter of additive points can transmit the whole sun even when closed. Time the sun's look for a fixed view, or specify an occluding surface if the camera can move.
A tide of light passes through the word “remember,” one letter catching after another.
One word form with full hold. A beat eases its glow. Alternatively, give each letter a drawn form and ease their looks on successive beats.
Awkward. Whole-word glow has no traveling phase. Per-letter things work for a fixed word but require hand timing and typesetting. An ordered reveal over immutable form samples would also preserve the old player's drawing-in behavior.
A candle's reflection trembles in a cup as the candle drifts.
A free candle form in a slow field, another candle form below it with looser hold, a plane field at the cup, and beats that move the second form.
Cannot follow the free motion as specified. Two authored paths can agree for a rehearsal. Matching an unpredictable drift and its reversed orientation needs a mirrored pose or rendering the first thing a second time. Duplicating ownership spends twice the pool.
The last seed to land wakes the sleeping orchard.
A seed thing in gravity, an orchard form, a transfer on arrival, and a beat that eases the orchard's glow.
Cannot express “last.” An arrival can change that seed's owner. No beat observes that the source has emptied. A stray seed or an interruption exposes the timed imitation. Decide whether authored cue timing is sufficient before adding a completion trigger.
Two lanterns hang from the ends of one cord. Tug one and the other rises.
Two solid forms at full hold, one thread form, gravity, a beat that raises one lantern, another that lowers the other.
Expressible for a choreographed tug, not a responding cord. Thread following gives neither conserved length nor two endpoints attached to moving forms. Pull at a different moment or let a gust move a lantern to distinguish the requests.
Grains in an hourglass make a little hill.
Upper and lower sand things, a neck-shaped region, a rate transfer, gravity, a triangular lower form with hold, and transfer on arrival.
Awkward for a fixed silhouette, unavailable as a pile. A triangular target fills permitted slots, including an unsupported slot high on its flank. Sand settings provide no supporting contact or slope-dependent avalanche. Several authored growing forms may suffice for the book.
A monk walks past a wall. Each foot leaves a fading gold print exactly where it touched.
A walking monk form on a loop of beats. For each footfall a beat transfers reserve grains at a place to a footprint form and later fades its look.
Awkward. Preplaced prints work on a known route. If the route changes, the transfer has no foot pose to sample and preserve at contact. An offline sequence of footprint poses is enough for a fixed shot.
At a fork, half the pilgrims take each path, and one red pilgrim always goes left.
Gold and red pilgrim things, two path fields, a transfer from red to the left thing, and a split transfer from gold to both things.
Conditional. Reserve one place in the left quota for red. In the shared fork region give each destination zero response to the other path field. Changing the crowd size requires recomputing the gold split and rounding an odd total. A red look on an unnamed member of the gold thing alone cannot select it.
The constellations grow dim as the moon rises, but keep their places.
A star form at full hold and a moon form with an authored rise. One beat moves the moon and eases only the stars' glow.
Expressible. Reverse the glow halfway through without moving either form. Independent look and pose suffice. A visibility allocator that gives the dim stars to the moon would break this otherwise simple scene.
A little bell swings, and its shadow climbs a stone step.
A bell form anchored at one point, a drawn shadow form on the step and beats that turn the bell and move the shadow.
Expressible for an authored shot. Moving the shadow by hand survives a pause on any beat. If the author moves the light later, no relation updates the shadow. A general light solver buys nothing for the fixed shot.
A school of minnows opens for a stone and closes ranks behind it.
One loose minnow thing in a path flow and a sheet with a blocking stone. A beat strengthens the hold downstream.
Expressible as tracers closing a silhouette. Remove the lead fish. Its neighbors have exactly the same fields and targets as before. If they must turn toward their remaining neighbors, local sensing is missing. A wake alone cannot give that response.
A lantern brightens when the reader falls silent.
A lantern thing at full hold. A beat on the last marked word eases the glow upward.
Cannot respond to silence. An unexpected mid-line pause leaves the resolved cue unchanged. Needs a live input, an event threshold and a replay policy. If the silence belongs to recorded narration, place one beat at its known time.
Lift a veil and the red bead on its hem must remain the same bead.
A veil form held along an edge, one portion of its look red, wind, and a beat turning the form upward.
Conditional. Stable local places preserve the red mark while the view turns. Re-ranking colors among the currently visible members makes red move from grain to grain. This tests form identity without requiring another owner or a cloth solver.
4. Revised statement of the abstraction
Each particle belongs to one thing. A form gives its members places to follow, and fields change how they move. A beat can change a form, a field, the view, or who belongs where. The live world carries its state across beats and pages. Replaying it starts from a named state and the events that followed.
Keep the distinction between an illustration's description and the cost of playing it. Things, fields, transfers, camera and beats are enough author-facing concepts for the first version, once transfers have selection and capture rules. Stages are groups of beats, materials are presets, and a walk can be an asset. The two proposals I would test first are a clock-driven illustration interrupted halfway through assembly, and a simulated river that parts around a newly added rock while carrying a leaf. Together they decide whether this book needs a fluid solver and where it actually needs memory.
5. Questions for the author
	1	You arrive at the same fountain from an explosion and from a black page. Should its first second show where you came from? Which of those appearances should an editor seeking to that second see?
	2	In the paper scene, must each grain that touches an edge become that spot of paper, even after the reader looks away? Should the paper glow on a spoken word or wait for the final grain?
	3	If a phone can draw a legible leaf and a sparse river, or a full river and a barely visible leaf, which picture would you publish? Is a newly appearing subject allowed to come in slowly to protect the first one?
	4	In the river, hand and animal scenes, what must react when you change the illustration after it is written? Would a baked walk and a planar opening in the mist convey everything you want? Is a change to the rock supposed to move the eddy without any redrawing?
	5	When the reader pauses or returns from another tab while narration has advanced, should they see the motion they left, the picture belonging to the current word, or a fade between the two?
	6	If one of your existing shader pictures cannot be expressed as plain data, is retaining its original movement part of publishing the book? Would you accept a still or an explicitly redrawn interpretation?
