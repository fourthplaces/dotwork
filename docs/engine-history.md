# The particle engine: how the design got here

The working record of the design conversation of 19 and 20 Nov 2026,
kept as it was written, including ideas since dropped (the sheet of
water, movers, stages, spending the pool by view, anything shaped by the
book). The current design is [engine.md](engine.md). Links below that say
"engine.md" meant this file when they were written.


Status: **reviewed once; changes proposed under "After review". Nothing
here is built.** (20 Nov 2026)

Dotwork is a storybook whose pictures are made of particles. The aim
of this engine: the author describes a scene in words ("a river flowing
around a rock", "a leaf that explodes into rainbows"), an AI turns that
into a scene description, and the engine makes it live. The particles are
always there; one scene flows into the next. A living storybook.

See also [engine-storytelling.md](engine-storytelling.md), a map of
everything the particles might be asked to do and what each would take.

Read with [engine-acceptance.md](engine-acceptance.md), which states the
same design as things that can be checked, and includes a worked example.

## Decided by Craig (20 Nov)

These override anything below that disagrees.

1. **The engine is designed in isolation.** It is a storytelling particle
   engine, not a part of Dotwork. No intention from the book, its
   subject or its practices shapes it. Dotwork is one host that will
   use it. Examples drawn from the book in these documents are examples
   only.
2. **Scenes are choreographed from text.** The reader does not disturb
   them. Nothing has to respond live to touch or tilt. (So heavy physics
   may be worked out ahead and played back.)
3. **Only the particles matter.** There is no lighting, shadow or one
   thing covering another. The backdrop (dark, light, a colour, an image)
   belongs to the host. Depth is a consequence of the model: farther
   particles are smaller and more transparent; the view can move in and
   out.
4. **Particles are reused.** A particle that exists carries on into
   whatever comes next. It can move in three dimensions, change colour,
   live and die. When more are needed, more come onto the scene.
5. **What happens on pause is not the engine's question.** It follows the
   clock it is given.
6. **Next exercise, not yet started:** a very small studio for the engine
   alone. Text and an AI: write some narration, say what should happen,
   watch the particles, feel it. No book, no audio, no pages.

7. **Flow is the centre.** What Craig tells is the flow of things, hence
   the flow of particles. The engine should be best at movement, streams,
   gathering and dispersing, one state passing into another. Figures,
   skeletons and walking are secondary and can wait.

Still open, and now low priority: whether figures are sketches moving
between poses or puppets with depth.

## For a reviewer

This is an attempt to find the smallest abstraction that covers the scenes
in the acceptance doc (section N and the journey in section X). Please
attack it. The most useful findings:

- A scene the author would plausibly ask for that cannot be said with
  things, fields, transfers and the view.
- Two ideas here that are really one, or one that is really two.
- A rule that cannot be made deterministic, or cannot run on a phone.
- Anything an AI could not write reliably from a sentence, or could not
  correct after seeing a still.
- The points listed under "Least settled" below.

What exists today, for context (see [particles.md](particles.md)): scenes
are attached to words in the text by marks; a cue sheet says which scene
plays when, from the audio's word timings; the present player is a
function of time with no state (each particle's place is computed from the
clock), drawn with three.js. That player is what this design would
replace. The marks and the cue sheet stay.

## The through line

> A particle is held by the thing it belongs to and pushed by the fields
> it is in. A scene says which things and fields exist, when they change,
> and when particles move between them.

## The parts

**Particles.** One fixed pool, made once, shared by every page and story.
Each particle has a position and a velocity that carry from moment to
moment, a look, an age, and the one thing it belongs to. Nothing is
created or destroyed while running.

**Things.** A thing is:

- a *membership*: which particles belong to it;
- a *form*: where each member wants to be. A drawn shape, a traced image,
  words, a solid, a thread (each member follows the one ahead), or none;
- a *hold*: how firmly members are kept to the form. One dial. At nothing
  they ignore it (water); in the middle they sway and return (a flower);
  at full they move as one (a rock);
- *who moves the form*: the author, over time (a spiral turning, a hand),
  or the world, which carries it as one body (a leaf on a stream);
- a *look*: colour, size, glow, which may vary across the members;
- a few properties: anchored or free, blocks fields or not, how much each
  field catches it.

A *material* is a named bundle of those settings: water, steam, smoke,
wind, sand. "Now act like smoke" changes the material.

Two things always exist. The **background** has a very loose form and
holds whatever no scene is using: this is the resting state. The
**reserve** holds particles that are asleep and not drawn.

**Fields.** Pushes that exist in a region of space and act on whichever
particles are there: wind (gusting), gravity, lift, a flow along a path,
turbulence, a swirl, a pull onto a plane, and a *sheet of water*. Fields
add up. A sheet of water is a fluid solved in two dimensions on a surface
placed anywhere in the world; it speeds through gaps, parts around things
that block it, and curls behind them. There is no fluid filling a volume
and no particle pushing on another particle.

**Transfers.** The one way particles change which thing they belong to:
from one thing to another, all at once or at a rate, at a place, or on
arrival. A fountain is a transfer from the reserve. Rain is a transfer
from a cloud. Energy gathering into a sheet of paper is a transfer on
arrival. An explosion is a transfer to the background, all at once, with a
push. Dissolving is a transfer to the reserve. Loading and unloading a
scene are transfers from and to the background.

**The view.** The world is 3D always and larger than the screen. The view
has a place, can turn and travel, and can follow a thing. Nearer particles
are larger; farther ones smaller and fainter. "Flat" is not a mode: it is
the plane field pulling everything onto one surface.

**Time.** A scene is told in *stages* (the "frames" of earlier notes). A
stage is which things and fields exist. Within and between stages, *beats*
tied to the words ease settings to new values and start transfers. Any
beat or stage can interrupt any other; everything carries on from where it
is.

## Why this shape

- **Transitions are not a feature.** Because particles have state and are
  only ever pushed, any change, at any moment, continues from where things
  are. Next scene, previous scene, a jump across pages: one operation.
- **Explicit and physical scenes are the same.** A spiral and a river
  differ in the hold and in who moves the form, nothing else.
- **The AI describes, it does not animate.** A scene is plain data in this
  vocabulary. The intent is that no scene needs written code.
- **The engine stands alone.** It knows nothing of pages, audio, the
  server or the Studio. It is given a scene, a stage and a clock.

## What it costs

- No exact "what does it look like at 4.2s" without running from the
  scene's start. Stills and seeking use a fast replay without drawing.
- Harder to test without a browser. A slow reference version in plain
  code is kept to compare against.
- More tuning than fixed paths. The AI leans on seeing its own stills.

## How it would be made (proposed, undecided)

- Our own small engine in this one package, in place of three.js: one
  population of points, a simulation step, a draw.
- Order: forces and authored fields; then the sheet of water; particle to
  particle forces only if a scene needs what the sheet cannot give.
- WebGL covers the first two. WebGPU (now in Chrome, Edge, Safari 26, and
  Firefox on Windows and Apple-silicon Macs) would be needed for the
  third, with a fallback.
- 3D models as one more kind of source, sampled into a form as sketches
  are traced now. Most useful where a model brings a skeleton and a walk.
  Licences vary by library and need checking. Not first.

## After review (20 Nov): proposed changes, awaiting Craig

Two outside reviews at `4a958cd`: [Astra](reviews/engine-review-astra.md)
and [Gemini](reviews/engine-review-gemini.md). The sections above are
left as reviewed; this section says what should change. Nothing is decided
until Craig answers the questions at the end.

**The refined through line.** Both reviews point the same way:

> State lives only in the particles. Everything that acts on them, the
> forms, the fields, the view and the timeline, is worked out from the
> clock.

**Both reviews agree, and so do we:**

1. *A scene and a clock do not identify a picture.* "Carry on from
   wherever you were" and "same picture every time" cannot both hold.
   Two contracts: live reading continues from the actual state; a still,
   a preview or a seek starts from a named state and may cross-fade.
   Checkpoints of particle state every few seconds bound a seek.
2. *No spending the pool by view.* Each thing declares a count. A shortage
   scales every thing by the same fraction and is reported. The camera
   never changes who owns a particle. (Replaces V.5; V.6 then holds.)
3. *Hold was three things.* It becomes a return time in seconds toward a
   place, weighted per place (root firm, tip free). A solid moves as one
   by a shared turn and travel of its places. A thread is places along the
   head's remembered path, not each particle chasing the one ahead.
4. *A form is a function*: place number and phase in, position, weight,
   order and look out. Shapes, matched morphs, threads, a walk cycle and
   a rigged model all sit behind it. The present player's walking figures
   are already this.
5. *Stages are labels on beats*, not a second mechanism. The view stays
   its own part.
6. *Transfer stays the author's word but is three decisions inside*:
   waking and sleeping (which place and start a particle, with a fade),
   reassigning an awake particle (keeps position and velocity), and what
   triggers either (a beat, a rate, entering a region).
7. *Gathering fills a form in a fixed order* worked out ahead from the
   edge the particles arrive by. No search for the nearest free place.
8. *The leaf is a carried frame*, one position and heading moved by the
   flow at its centre. No rigid-body simulation.
9. *Units an author can picture*: seconds to return, screen-widths per
   second, "below the cloud" in place of coordinates.
10. *The AI needs to see motion*: a strip of frames around a cue, and
    counts (how many arrived, did the source run dry), not one still.
11. *Keep three.js* for drawing and for rigged models. The case for our
    own renderer was weaker than stated above.
12. *Bug:* releasing the plane does not bring depth back; something has to
    pull particles off it.

**Where the reviews differ, and our lean:**

- *Water.* Gemini: drop the solved sheet; use flow worked out from noise
  that bends around obstacle outlines (Bridson's curl noise). No memory,
  works in 3D, cheap to replay. Astra: a sheet can work if defined as a
  carrier and measured. Lean: Gemini's first. Caveat: its eddies are
  shaped noise, not a wake computed from the rock. Likely enough for a
  storybook; a solved sheet stays possible later.
- *Where it runs.* Gemini: simulate in plain code on the processor at a
  fixed 30 steps a second, 16 to 24 thousand particles, draw on the card.
  Same result on every device, tests run the real thing, gathering becomes
  easy. Astra: the card can do it; measure. Lean: processor first, settled
  by a benchmark on two real phones.
- *Written code.* Astra: closed vocabulary; say "unsupported". Gemini:
  allow a small written formula for a field or a form, never for state.
  Craig's call (question 3).

**Left out by mistake, to restore:** the reader's voice and pointer and
reading progress as inputs; drawing-in along a form's growth order; a pull
toward or push from a point; fields and sources that ride on a moving
thing; look that changes with a particle's age (embers, twinkling).

**Proposed as out of scope, unless Craig wants them:** particles piling
(sand, snow drifts), flocking, ripples on a pond, lights and shadows that
follow, a cord that pulls back, events caused by the simulation ("when the
last seed lands").

**Questions for Craig**

1. Is flow that looks right enough, or must water be computed?
2. On a seek, or returning to a hidden tab: cross-fade to the picture for
   the current word?
3. May the AI write a small formula when the vocabulary runs out?
4. Voice and pointer: still wanted?
5. Is the out-of-scope list acceptable?
6. Oldest phone that must work, and is 16 to 24 thousand particles enough?
7. Existing pictures with written movements: keep the old player for
   them, redraw them, or publish stills?

## Tempo, life, and phenomena as recipes (20 Nov, proposed)

Craig, on whether pages are gentle or physical: it depends on the scene's
intention. A scene has a tempo (a calm river, a tornado). Particles have
their own pace and their own life: fade in slowly, flash, pop, burn up.

- **Tempo** is one setting on a scene, and on a thing: it scales speeds,
  return times and turbulence together. A calm river and a torrent are the
  same scene at different tempos.
- **Life** is per thing: how a particle enters (fade time; none is a pop;
  a flash is bright then settling), how long it lives, how it leaves, and
  how its look changes with its age.
- **A phenomenon is a recipe**, not a solver: a named arrangement of the
  same parts (a form function, fields, life, triggers).

| Phenomenon | Recipe | Honest limit |
|---|---|---|
| River, stream | Noise flow along a path, bending round outlines | Eddies are shaped, not computed |
| Mist, smoke, steam | Lift, turbulence, long life, growing and fading | None that matters |
| Tornado | Swirl about a line, lift, a pull inward, high tempo | None that matters |
| Fire | Source at the base; lift and turbulence; short life; look by age from white through yellow, orange, red to dark; a few longer-lived embers; old flame becomes smoke | Does not spread by itself; where it burns is authored |
| Burning a page | The page's drawing-in run backwards, with a fire source riding the edge | Same |
| Rain, snow falling | Source above, gravity, wind, sleep at a region | Does not pile up |
| Ocean swell | A form: the classic wave formula, particles circling as crests pass | Waves do not respond to the seabed |
| Waves breaking | The swell lets go of particles at a steep crest; they fly on with their speed, fall, and are taken back by the surface | The break is placed by the formula, not found by the water |
| Waves on a rock | As above, plus a burst up the rock's face when a crest reaches it | Water does not wrap the rock's true outline |
| Water filling a cup, pooling, splashing that settles to a level | Not possible | Needs particles pushing on each other |

The boundary: anything where the water must fill, pile, or keep a level
needs particle-to-particle forces. Everything that flows, rises, falls,
burns or breaks can be a recipe.

## The picture is sparse on purpose (20 Nov, a hunch to test)

Craig: this is not an accurate 3D renderer. It is spacious, abstract
particles that behave like physics, and that may be what makes the
performance question tractable. Reasons to think so:

- **Plausible, not accurate.** Computed fluids are costly mainly because
  they must keep a smooth surface and an exact volume. Scattered points
  show neither, so coarse steps and few correction passes may be enough.
- **Simulate few, draw many.** A few thousand simulated particles can each
  carry several drawn points. Cost follows the simulated count; richness
  follows the drawn count.
- **Simulated size need not be drawn size.** Particles can be fat for the
  purposes of pushing on each other and still be drawn as fine points, so
  water can hold a level without being packed solid on screen.
- **Looser sameness.** Two phones need to show the same event at the same
  word, not the same particle in the same place.
- **Drawing is cheap in kind**: no surfaces, lighting or textures. The
  cost that remains is many glowing points overlapping on a phone.

What it does not help: finding neighbours is still needed for computed
kinds; depth multiplies neighbours; and the contradictions the reviews
found (replay, ownership, the contract between movers) are not
performance problems.

If true, a computed fluid of a few thousand particles might run in plain
code on the processor, with no new graphics layer. A guess until measured:
pour a few thousand fat particles into a cup on a phone and see whether it
reads as water.

## Rigs: what the AI directs (20 Nov, proposed)

Craig: the engine needs an intelligent way of defining overall shapes that
the particles coalesce around. An elephant is lines joined together, like
bones; the trunk is a chain of lines that moves as the scene goes on. The
AI directs those; the particles move on their own.

This is what 3D tools call a rig, and the present player already has a
small one (its walking figures are capsules along bones). Proposed as the
general idea behind every form:

- **A rig is a thing's handles**: a few points, lines and outlines. For a
  creature, bones and joints. For a river, its path. For a cloud, a blob.
  For a thread, the head's path. For a sheet of paper, four corners.
- **Particles are bound to the rig**: each has a place on a bone or
  outline (which part, how far along, how far out). Move the rig and the
  places move; the hold decides how closely the particles keep up, so they
  coalesce, trail, or scatter and reform.
- **The AI never addresses a particle.** It directs handles, tens of
  numbers, and the engine moves thousands of points.
- **A move is a named motion of a rig**, as a material is a named
  behaviour: walk, sway, reach, turn the head, breathe, travel along a
  path. Each takes a tempo. The engine supplies them; the AI chooses and
  times them, and may pose handles directly for anything unnamed.

The knobs given to the AI, complete as understood today:

1. **Things**: what exists and how many particles each asks for.
2. **Rig**: the handles, and where the thing is.
3. **Hold**: how closely particles keep to the rig, per part.
4. **Material**: how the particles behave (water, smoke, ember).
5. **Moves**: named motions of the rig, with tempo; or poses over time.
6. **Fields**: wind, flow, lift, gravity, swirl, pull, plane.
7. **Life**: how particles enter, age and leave.
8. **Look**: colour, size, glow, across the thing and over age.
9. **Transfers**: particles moving between things, and what triggers it.
10. **View**: where we look from, and what it follows.
11. **Beats**: when any of the above changes, tied to the words.

Honest limits: a walk that convinces is hard to pose by hand or by AI, so
named moves (gaits) carry most of it; a side-view rig is flat, and turning
the elephant to face us needs a rig with depth.

## Parked: images as models (20 Nov)

To dig into later, not part of the engine. Craig's idea: the AI finds a
reference image (openly licensed), reads it, and sets up the scene from
it, so it is not imagining what a river or an elephant looks like.

- An image gives shape and composition, and lets the AI label regions
  (water, rock, bank) instead of inventing them. It gives no motion.
- For a creature, the AI would place the rig's joints on the image. Tools
  that find a skeleton in a picture work well for people and less well for
  animals; unproven here.
- Rights: keep to openly licensed sources, Craig's photos, or his
  sketches. Style: photos as particles beside hand-drawn pages.
- A cheap test exists (give a model a photo, ask for regions, materials,
  flows and joints) and is deferred at Craig's request.
- What the engine must do so this can come later: accept a rig and its
  binding as plain data from any source. Nothing more.

## After the second review (20 Nov): proposed, awaiting Craig

Second-round reviews at `673eacd`:
[Astra](reviews/engine-review-2-astra.md),
[Gemini](reviews/engine-review-2-gemini.md). They reviewed the
storytelling map and the core-and-movers proposal; rigs and the knob list
came after and are not yet reviewed.

**Both reject the mover socket as proposed.** "A mover per thing, agreeing
only on position and velocity" fails on paper:

1. *The boundary was in the wrong place.* Gold water and blue water poured
   into one cup must share one water level and still be told apart later.
   So: a **thing** is what the author names; a **group** is what is
   simulated together. Several things can share a group.
2. *Position and velocity are not enough at a handoff.* A tightly drawn
   word released into water bursts like popcorn on the next step; water
   called into a word crosses itself in a tangle. The receiving side must
   **admit** particles: at a spacing it can take, over several steps if
   needed, into places matched by position.
3. *Things with different movers are blind to each other.* A leaf cannot
   feel the water; a flock cannot see a hand. Groups must **publish what
   others may observe** (an outline and its motion, a surface, a flow, an
   anchor). One-way influence works with a step's delay. Where two
   materials must push back on each other, they belong in one group.
4. *"The core does not care where a mover runs" is false.* Passing
   particles between processor and graphics card every step stalls or
   lags. Everything that interacts must live in one place.
5. *"State lives only in the particles" is false too.* A carried leaf, a
   thread's path, a transfer waiting to be admitted, a torn cloth: a
   checkpoint must hold whatever decides the next step, not just the
   picture.
6. *"R" on the map was overloaded.* The recipe mover has memory, so it
   cannot simply run backwards; and "a figure sitting down" is animation
   work, not a recipe. Tags should say what must respond and what must
   persist, not guess at cost.
7. *Tempo and particle count now change the physics.* Half the fluid
   particles must not mean half the water. Narration time, a gesture's
   phase and simulation time are three clocks.

**Both now favour a small written formula** for a form or a field (Astra
changed position): bounded, no memory, cannot touch ownership or other
particles.

**Both say the book's heart is not computed physics.** It is the
invisible made visible, becoming, words, tempo, continuity across pages,
and the craft of drawing: identity of a stroke, a mark that stays on the
body as it bows, contrast, stillness, dark as well as light.

**The new idea: baked physics** (Gemini; Astra agrees as one path, not the
only one). For a scene that is choreographed to the voice and that the
reader does not touch, compute the physics once in the Studio, at any
cost, and play the result back in the Reader. Every phone gets it, it
seeks instantly, it is the same every time. It cannot answer a reader's
touch, and each clip is a file (a guess: a few megabytes per ten seconds).
Live computed physics would then be needed only where the reader must be
able to disturb the scene.

**Revised shape (proposed):**

- Core: particles with stable identity, things, the timeline, the view,
  the look, a ledger of who owns what and every accepted transfer.
- A live recipe group: rigs and forms, fields, noise flow around
  outlines, life, transfers with admission. Covers the heart of the book.
- Baked clips as one more kind of form, for heavy authored physics.
- Published observations between groups.
- One live computed solver for several materials, later, and only if a
  scene must respond to the reader. Not five sockets.
- Everything that interacts runs in one place.

**Both ask for one experiment before the core is fixed**, and describe
nearly the same one: pour a drawn word into a bowl as water, float a leaf
on it, disturb it, call the water back into a word, save and restore
midway. It tests admission, observation and restore against a second kind
of motion. Nothing is to be built until Craig says so.

**Missed by the map:** particles composing with the page's own text and
with empty space; dark ink that covers; rooms, doorways and vessels;
sensation located on a moving body; the act of drawing (order, pressure,
hesitation, erasure); memory left on a surface; one event causing the
next; several rhythms at once (the body breathes while the voice pauses).

**Questions for Craig**

1. Must the reader be able to touch or tilt the physical scenes, or are
   they choreographed to the voice?
2. Light only, or dark as well: may particles hide what is behind them?
3. Figures: traced sketches moving between poses, or puppets in 3D?
4. When gold water becomes handwriting again, the same grains, or the
   same stroke and amount?
5. What in the drawings carries the feeling: stroke order, pressure, a
   tremor, an unfinished edge, the empty space?
6. When the reader pauses in a passage about breath, does the body keep
   breathing?

## Least settled (as reviewed)

1. **Who gets the particles.** One pool, a world bigger than the screen.
   Proposal: things ask for a share; the engine gives particles to what
   the view can see; flowing things wake particles where they enter the
   view and sleep them where they leave. Risk: a river thins when a cloud
   shares the screen.
2. **Gathering.** Handing out places in a form as particles arrive is the
   only rule where belonging depends on position.
3. **Walking.** Fits as a form that changes on a loop; a walk that looks
   alive needs a skeleton, a new kind of form.
4. **Free forms.** A leaf carried by the stream means things, not only
   particles, have their own motion: a small second simulation.
5. **Replay.** Whether running from a scene's start is fast enough for
   seeking and for stills.
6. **Written behaviours.** Today the AI may write a small piece of code
   per layer. This design aims to make that unnecessary. If a scene cannot
   be said, either the vocabulary grows or code returns.
7. **Limits.** Pool size and frame rate on a phone are not yet numbers.

## Open decisions

- WebGPU with a fallback, or WebGL only for now.
- Whether the home page becomes a scene, or keeps its sphere and poem.
- Pause: hold still, or let the scene run on.
- A scrubber in the Studio (needs a mockup first).
- `packages/stage` is in the repo, unwired, built before this design: one
  pool and travel between arrangements, without forces. Keep as a start
  or remove.

## Log

- **19 Nov.** Craig: the engine is global; scenes, and frames within them;
  select words, narrate, the AI writes the steps. The library is the first
  package to get right. Reuse the background particles; move gracefully
  from any state. `packages/stage` built ahead of the design; halted.
- **20 Nov.** Design only. Craig: scenes load behaviour, explicit or
  physical or mixed; particles keep velocity on unload and return to
  homeostasis. Moved to state and forces.
- **20 Nov.** Own engine and fluids: a sheet of water gives fluid
  behaviour without particles colliding; WebGPU noted.
- **20 Nov.** Craig: describe any scene; flat and 3D both; life cycle;
  following; forms that turn and explode; 3D models as skeletons.
- **20 Nov.** Acceptance criteria drafted to find the abstraction:
  particles, things, fields, beats.
- **20 Nov.** The journey exercise (line, steam, cloud, rain, river,
  ledge, black): transfers unify sources, gathering, release and sleep;
  materials; the view; stages. Doc consolidated for outside review.
- **20 Nov.** Reviews from Astra and Gemini saved in `reviews/`. Changes
  proposed under "After review"; seven questions for Craig.
- **20 Nov.** Craig: tempo and life cycles depend on the scene; asked
  about fire and crashing waves. Phenomena as recipes; the boundary is
  water that must fill or pile.
- **20 Nov.** Craig: push the limits, no corners cut; explore every way
  of telling and showing. Map written in `engine-storytelling.md`.
  Proposed: a small core that knows no physics, with movers per thing
  (recipe first; fluid, grains, flock, cord later) and the handoff as the
  contract.
- **20 Nov.** Craig's hunch: sparse, abstract particles make performance
  tractable. Recorded with reasons and a test.
- **20 Nov.** Craig asked for candour; recorded concerns: scope has grown
  with nothing measured, the mover socket is untested, the design should
  be tried against real passages. Images as models parked. Rigs proposed
  as what the AI directs; the list of knobs written down.
- **20 Nov.** Second reviews saved. The mover socket as proposed is
  rejected by both: things versus groups, admission, published
  observations, one place to run. Baked physics raised. Six questions.
- **20 Nov.** Craig's decisions recorded at the top: the engine stands
  alone; choreographed from text; only particles; reuse; a mini studio as
  the next exercise.
- **20 Nov.** Craig: flow is the centre; no body-sensation exercises.
  Figures and rigs with depth drop in priority.
