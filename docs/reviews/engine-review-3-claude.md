# Particle engine design review 3 · Claude · 20 November 2026

Read: `engine.md`, `engine-format.md`, `engine-behaviours.md` (A to K) at
`7858d80`, and every file in `docs/reviews/`. Everything below is worked
by hand. Nothing was run and no phone was measured. Counts and steady
states are deductions from the written rules. What something will look
like is marked **[Guess]**.

Codex's third review is in this folder. I agree with it on these and do
not repeat them: the sea is 100 short and must wake them; counts must be
shared out before any particle is awarded; fading particles need an owner
and must be reclaimable; H.6 contradicts C.6; a boat travelling along an
open path is not a state. Where I disagree with it, I say so.

## Verdict

Comparing two scenes is the right single operation, and the rules for
things are one sharing rule and a longer lineage away from complete. The
rules for particles are not: a loose material has nothing connecting it
to its shape, "nearest first" picks the wrong partners and folds bodies
inside out in cases that will come up in the first hour, and for any
short-lived material "the same particles carry on" is true in the counts
and invisible on the screen. Step 2 should not start until how a particle
travels, how a loose thing refills, and what becoming means for a
material that dies every second are written down as rules, because those
three decide what all three sequences look like.

## Findings, most serious first

### 1. For a short-lived material, rebirth is a teleport, so becoming is a dissolve

**Case.** Sequence 1, wind to fire. 12,000 particles are spread over the
frame. Fire lives about a second and is reborn on a line along the
bottom. Within `arrive` plus one life, three seconds, every particle has
faded where it was and reappeared on that line. Where it had been as wind
no longer matters. What is seen is wind thinning everywhere while a fire
grows at the bottom. That is a cross-dissolve, which decision 7 says the
engine does not have.

Between the change and its first death, each particle is eased toward
fire's colour-by-age. In a real fire, age and height go together: white
at the base, red at the tip. Here age is a random phase at a random place.
**[Guess]** The frame fills with white, gold and red dots for about a
second before any flame exists.

Fire to smoke is worse. Smoke is `rebirth: home`, so smoke appears all
over the frame at once, not from where the fire was. Smoke to water has
no answer at all (finding 2).

The counts say 12,000 throughout, so K.7 and A.1 pass. They test nothing
here. Decision 5 and "a visible particle moves on from where it is" hold
for one lifetime.

**Change.** Say what becoming means when the new material has a finite
life. Split the traits into two groups.

- **Numbers a living particle can ease:** hold, weight, carry, drag,
  wander, glow.
- **The life cycle:** life, where it is reborn, colour and size over
  life, entering, leaving. A particle keeps the cycle it was born with
  and takes the new one at its next rebirth. These are never eased.

Then decide the one thing that makes this flow instead of dissolve:
whether a particle travels to the new source before it is reborn there.
Proposed: at the change, a particle of the old material is drawn toward
the nearest point of the new source for its remaining time (the rule
under "Life" below), and is reborn there when it arrives or its time runs
out. Water becoming fire then drains toward the line and lights there.
The cheaper alternative is to accept the dissolve and write it into the
behaviours as what these changes look like. Either is a decision. The
design has made neither.

### 2. A loose thing has no connection to its shape, and the first scene of the first sequence cannot go on

Codex found that hold-none water has nothing pulling it onto a path. The
recycling rule is broken as well, and differently.

**Case.** Sequence 1, `water`. The path runs from x = -1.2 to 1.2. Home
is the frame by default. A particle past x = 1 has left home, so it
"fades and is reborn inside". Water has no rebirth setting. Two readings:

- Reborn at the thing's source, the start of the path at x = -1.2. That
  is outside home. It fades again at once. Particles pile up invisible at
  the start.
- Reborn anywhere in home. It reappears somewhere in the frame, off the
  path, with no hold to bring it back.

The path is 2.4 units and the band runs at 0.2 frame-widths a second, so
one traversal takes six seconds. After six seconds there is no river
under either reading. C.1 and C.3 fail on the first scene, and no load
check in the design would report it.

**Case.** Sequence 1, `wind`. Life is forever, the field pushes right,
rebirth is anywhere in home. Births are uniform across the frame and
everything drifts the same way, so the number of particles at a point is
proportional to its distance from the upwind edge: none at the left edge,
twice the average at the right. That is a deduction, not a guess. It
holds for every immortal loose material with a steady drift: dust is
thin at the top, mist thin at the bottom. Codex showed this wedge for a
river. It is general. It is what "reborn anywhere in its home" means.

**Is home enough without looking like a wall?** When home is the frame
the wall is at the frame's edge and cannot be seen. Only the wedge shows.
When home is smaller than the frame, the fade at the edge is not what
shows. The pile-up against the downwind edge shows, followed by nothing:
a slab with one hard side. A fade band blurs that edge and leaves the
slab.

**Change.** Four rules, and one setting fewer.

1. **For a thing with a shape, the shape is its home.** Drop `home` as a
   separate setting on shaped things. Keep the frame as home only for a
   thing with no shape. Sequence 1's `fire` has a region and a home that
   differ and nothing says what the region does.
2. **A particle that leaves re-enters where the motion enters.** On a
   path, the end wraps to the start. In a region, it re-enters at the
   opposite edge, faded across the seam. Wrapping keeps a steady drift
   evenly full. "Anywhere" is right only when life is short compared with
   the time to cross, which is smoke and fire.
3. **A loose shape pulls its strays back.** Inside the shape, no force.
   Outside, a pull that grows with distance, by formula. The design
   already has this as "a pull onto a plane"; point it at the thing's own
   shape. Hold then stays what the table says, a particle's grip on one
   spot, and loose things still have shapes.
4. **Arriving is a temporary hold, for every material.** For the length
   of `arrive`, each particle is drawn to a spot sampled in its new
   shape, and that pull decays to the material's own hold. This is what
   makes "the river's 8,000 spread into the sea" happen. It bounds the
   time to settle, and it makes C.6 true for loose things, which at
   present it is not.

### 3. Stay, Become and Pair are one rule, and two of them claim the same particles

**They are one rule.** In sequence 1 the band "stays" through four
materials and three shapes. That is becoming, done by Stay. With the
third finer point ("places are kept only where the shape is the same")
nothing separates the two operations. Pair is the same again with a
weaker key. The table has five rows and three operations: match things
by the strongest key they share (id, then ancestry, then kind); share
particles between matched things; let the rest leave.

**Case: two rules, same particles.** Sequence 5 below: an oak that stays,
and a wren that says it came from the oak. Stay says the oak keeps its
500. "A thing that becomes takes its source's particles first" gives the
same 500 to the wren. Stay first, and the wren is built from a hill
leaving at the far side of the frame, flying past the tree it came from.
Become first, and a river relabelled as wind takes all 8,000 from a river
that stays, which is then rebuilt from nothing, against G.1. Codex chose
Stay first. I disagree. A source that stays beside its descendant is the
budding case: a bird out of a tree, a spark out of a fire, a drop from a
cloud. Stay first makes `from` do nothing exactly there.

**Change.** A source's particles are shared among everything that
descends from it, itself included, in proportion to what each asks for.
Each then tops up by reuse. This is the same rule Codex proposes for two
descendants, with the source counted as a claimant.

**Case: lineage is one hop.** Page 1 has `river`. Page 2 has `sea`,
`from: river`. Page 3 has `lake`, `from: sea`. Jump from 1 to 3. The lake
names the sea, the sea is not on page 1, and no rule matches. If page 1
has trees nearer the lake, the lake is made of trees and the river
leaves. Sequence 3 advertises a jump over one page working. A jump over
two fails silently.

**Change.** `from` is the whole chain, and two things match if their
chains share any ancestor. That also matches siblings: a sea and a lake
both relabelled from the river.

**Case: two things cannot become one.** `from` holds one id. Two rivers
meeting in a sea cannot be written.

**Change.** `from` is a list. The new thing takes from each source in
proportion to its size.

**G.5 contradicts G.14.** G.5 says a scene inside a scene is the flat
scene and the engine cannot tell. G.14 and the table say a part pairs
within its paired whole. The format has no way to say what is part of
what. Either `rides` means "part of" or a setting is missing.

### 4. "Nearest first" is the wrong rule for things and for particles

**Case: things.** Sequence 4 below: four lanterns in a row, and the same
row moved along by a little more than half its spacing, with new ids.
Nearest first pairs three lanterns with the neighbour behind them and
sends the fourth across the whole frame. Nudge the row 0.05 less and all
four pair correctly. The result flips at exactly half a spacing. A rule
whose outcome jumps when the author drags something a hair further is a
rule nobody can learn. Every count scenario passes either way.

**Change.** Among things of one kind, take the pairing with the least
total squared distance. Things are few, so this costs nothing. Squared
distance always prefers a row moving together to one member flying.

**Case: particles.** Ocean to sky. 300 rabbit particles become a bird
0.7 away. If places are given nearest first, the closest pair is the
rabbit's near side to the bird's near side, and the last is far side to
far side. The order along the line of travel is reversed. If all arrive
together, each particle is at the same point along that line halfway
there: the body collapses flat mid-flight and opens out mirrored. This
is a deduction along the travel axis; **[Guess]** it reads as the rabbit
folding through itself. B.7 (birds into trees) does the same.

**Case: the mapping is not stated at all.** For Become between different
shapes, and for Pair between different bones, the design does not say
which particle takes which place. "Nearest first" is written only for
Reuse.

**Change.** Two steps instead of one.

1. **Who.** The firmest things choose first, since a loose thing does not
   care which particles it gets and a frame-wide region is at distance
   zero from everything. Each takes the particles nearest its shape.
2. **Where.** Line the two bodies up at their anchors, sort the particles
   and the places along the same coordinate, and pair them in order.
   Neighbours stay neighbours and nothing crosses.

Promise that, not "nearest": each particle goes to a place near it,
neighbours stay neighbours, no two share a place.

**Places need a fixed order.** Tree-b has 400 and becomes tree-c with
500. If the 500 places are a fresh sampling, all 400 shuffle. Under E.1 a
rabbit given two thirds must not lose its head. Make the places of a
shape one ordered list in which every prefix covers the shape evenly. A
thing with count n uses the first n. Growing adds places, shrinking
removes them, shortage thins evenly.

### 5. A once-move is a timeline inside a state

**Case.** A scene with a rabbit whose move is "fall, once". Reached from
a scene where the rabbit sits, it falls. Reached from a scene with no
rabbit, does it gather upright and fall, or gather already fallen?
`still(scene)` must draw the end of a fall with no fall to run. A burst
that happens once ends wherever its particles happened to stop, which
depends on where they started, so C.6 fails. The move has progress, and
progress is a clock, which decision 6 says the engine does not have.

**Change.** A scene describes only the end state: the rabbit lying down.
The fall is how that thing arrives, a setting like entering and leaving,
used when the thing changes and ignored when it stays. Then `still` is
defined, C.6 holds, B.1 holds, and an interruption is only a different
starting point. Ongoing moves must repeat. A move that neither repeats
nor ends cannot be written.

### 6. What a leaving particle does is not said

**Case.** Page-1 to page-3: 8,400 particles leave. A tree's bones are
gone from the new scene, so its particles have no places. Do they keep
the tree's shape while fading, or let go and drift? The first is a
cross-fade of a tree. The second is a tree coming apart. Does a leaving
river keep running along a path that no longer exists? Do the new scene's
fields act on them? Each answer is a different picture of the largest
event in sequence 3, and A.4 has no category for them.

**Change.** Decide and write it. Proposed: a leaving particle keeps its
last traits except hold, which goes to none; the new scene's fields act
on it; it fades over the leaving time of its old material. The old
picture is then swept away by the new scene instead of lingering as a
ghost.

### 7. "Nothing jumps" is not yet a promise

**Case.** D.1: "a visible particle never moves farther in a step than
its speed allows". That is true of any motion, including a jump. And
"it travels there" does not say how: on a spring whose strength is hold
(then loose things never travel and firm ones overshoot), or over
`arrive` seconds (then a particle with far to go streaks).

**Change.** Position and velocity are continuous across `show`. Speed
has a ceiling. Travel takes `arrive`, whatever the distance, with starts
staggered. Hold carries its own damping, so a held particle with low drag
does not ring.

### 8. Carry is two traits

**Case.** The valley. The breeze names no targets, so it acts on
everything. Water has high carry because it must follow its river. The
same number means the breeze, at 0.2, pushes the river about as hard as
its own current at 0.3. The river is blown out of its bed by a wind meant
for trees.

**Change.** A thing's own `runs` moves its own particles fully. Carry is
only the response to fields and to other things' flows. Water's carry is
then low.

### 9. Three things a storyteller asks for in the first session

- **Something that gives off something else.** Smoke from the boat's
  chimney, rain from a cloud that moves, a comet's tail. A source is a
  fixed line in the frame. It must be able to be another thing's shape,
  with the particles free once born. C.2 cannot be written without it.
- **Fast things drawn as streaks.** A dot moving two frame-heights a
  second lands 3% of the frame apart on successive pictures. It reads as
  flicker. Rain, sparks and fast water need a look trait that stretches
  a particle along its motion. For an engine whose centre is flow this is
  the one trait I would add.
- **Landing.** Snow that settles, rain that stops at the sea. Nothing
  stops a falling particle. Piling is rightly deferred. Stopping at a
  surface and fading there is cheap and is not piling.

## The three sequences, run by hand

"No answer", "two answers" and "bad answer" mark where the rules fail.
Starting from the resting state has **no answer** for counts: the resting
state's count is not given.

### Sequence 1: the band (12,000 throughout; none wakes, none sleeps)

| Change | What happens | Where the rules fail |
|---|---|---|
| `water` held | Band runs right at 0.2. About 2,000 are outside the frame at any moment (a sixth of the path). | **Bad answer.** Gone in six seconds (finding 2). |
| water to wind | Stay. Path gives way to the frame. `runs` eases to nothing. Gusts appear. Weight eases to none. | **No answer** for how the band fills the frame: only the gusts and rebirth move it. Then the wedge (finding 2). |
| wind to fire | Stay. All 12,000 start to rise where they are, across the whole frame. Each dies once and reappears on the bottom line. | **Bad answer.** A dissolve (finding 1). **No answer** for how the gusts end: at once, or eased. |
| fire to smoke | Stay, over four seconds. Births move from the line to the whole frame. | **Two answers.** A line and "anywhere" have no midpoint: blend the odds per birth, or switch per particle. **Bad answer** either way: smoke appears everywhere, not from the fire. |
| smoke to water | Stay. Lift ends. Particles all over the frame become immortal and fall. | **No answer.** Nothing takes them to the path. If reborn at the start of the path, the river fills from the left over six seconds while `arrive` says two. |

### Sequence 2: valley, ocean, sky

| Change | Thing | What happens | Count |
|---|---|---|---|
| valley to ocean | `sea` | Becomes from `river`: 8,000. Takes both trees: 900. **Wakes 100.** The worked example says none wake; 8,000 + 900 is 8,900. | 9,000 |
| | `boat` | Stays. Mount changes to the sea's surface. **No answer** for where along the surface: wherever it was on the river when the button was pressed, so the picture depends on timing. | 300 |
| | `rabbit` | Stays. | 300 |
| | trees | Reused whole. | 0 |
| | Total | 9,500 to 9,600. Wake 100, sleep 0. | |
| ocean to sky | `sea` | Stays. Its `from: river` is ignored. | 9,000 |
| | `bird` | Becomes from `rabbit`. **No answer** for which particle takes which place (finding 4). | 300 |
| | `boat` | Leaves. **No answer** for whether it keeps its shape or keeps riding while it fades (finding 6). | 0 |
| | Total | 9,600 to 9,300. Wake 0, sleep 300. | |

Also in the valley: **bad answer**, the breeze blows the river (finding
8). And in the ocean: the sea is hold-none water in a region with a
swell. The swell moves an edge the particles ignore, so the boat bobs on
a surface with no visible water following it.

Going back, sky to valley, is 9,300 to 9,500 with 200 woken under either
reading of `from`. Read one way only, the rabbit is made of the nearest
sea water and the bird fades. Read both ways, the rabbit is made of the
bird. The table's wording allows both. Counts cannot tell them apart.

### Sequence 3: pages and a jump

| Change | What happens | Count |
|---|---|---|
| page-1 to page-2 | River stays. Boat, trees and rabbit leave. The breeze goes, so the river's motion changes. | 9,500 to 8,000. Sleep 1,500. |
| page-2 to page-3 | `lark` takes the 600 nearest its places: about a fifth of a unit of river, bitten out of the stretch below it. `tree-c` takes 500 more near x = 0.7. The rest leave. **No answer** for which of the two chooses first. | 8,000 to 1,100. Sleep 6,900. |
| page-1 to page-3 | `lark` as above. `tree-c` pairs with `tree-b` (0.36 away; `tree-a` is 1.3) and needs 100 more. The format says tree-a, boat and rabbit leave; in fact the 100 come from the nearest free particles, probably river, possibly the boat if it happens to be passing. | 9,500 to 1,100. Sleep 8,400. |

## Three more sequences

### Sequence 4: the row of lanterns (same kind, nearest is wrong)

```yaml
dusk:
  things:
    - { id: l1, kind: lantern, count: 200, shape: { bones: lantern, at: [-0.6, 0.2], size: 0.1 }, material: solid }
    - { id: l2, kind: lantern, count: 200, shape: { bones: lantern, at: [-0.2, 0.2], size: 0.1 }, material: solid }
    - { id: l3, kind: lantern, count: 200, shape: { bones: lantern, at: [0.2, 0.2], size: 0.1 }, material: solid }
    - { id: l4, kind: lantern, count: 200, shape: { bones: lantern, at: [0.6, 0.2], size: 0.1 }, material: solid }

night:             # drawn on a fresh page, so the ids are new
  things:
    - { id: m1, kind: lantern, count: 200, shape: { bones: lantern, at: [-0.36, 0.2], size: 0.1 }, material: solid }
    - { id: m2, kind: lantern, count: 200, shape: { bones: lantern, at: [0.04, 0.2], size: 0.1 }, material: solid }
    - { id: m3, kind: lantern, count: 200, shape: { bones: lantern, at: [0.44, 0.2], size: 0.1 }, material: solid }
    - { id: m4, kind: lantern, count: 200, shape: { bones: lantern, at: [0.84, 0.2], size: 0.1 }, material: solid }
```

The row has moved right by 0.24. The spacing is 0.4.

| Pairing | Distances | Total | Total squared |
|---|---|---|---|
| Nearest first: l2-m1, l3-m2, l4-m3, then l1-m4 | 0.16, 0.16, 0.16, 1.44 | 1.92 | 2.15 |
| Intended: l1-m1, l2-m2, l3-m3, l4-m4 | 0.24 each | 0.96 | 0.23 |

**What it showed.** Three lanterns step left and one crosses the frame.
800 to 800, none wakes, none sleeps: nothing in `report()` shows it.
Move the row by 0.19 instead and nearest first gets it right. The report
needs to say who paired with whom and how far each travelled, and a test
needs a limit on that distance.

### Sequence 5: a bird leaves the tree (one thing becomes two)

```yaml
tree:
  things:
    - { id: oak, kind: tree, count: 500, shape: { bones: tree, at: [0.0, -0.2], size: 0.5 }, material: solid, move: sway }
    - { id: hill, kind: hill, count: 800, shape: { outline: hill, at: [-0.8, -0.8], size: 0.4 }, material: solid }

flight:
  things:
    - { id: oak, kind: tree, count: 500, shape: { bones: tree, at: [0.0, -0.2], size: 0.5 }, material: solid, move: sway }
    - { id: wren, kind: bird, from: oak, count: 300, shape: { bones: bird, at: [0.5, 0.5], size: 0.1 }, material: solid, move: flap }
```

| Reading | The oak | The wren | The hill |
|---|---|---|---|
| Stay first | Keeps its 500 | 300 from the hill | 500 leave |
| Become first | Keeps 200, takes 300 from the hill | 300 from the oak | 500 leave |
| Shared (proposed) | Keeps 312, takes 188 from the hill | 188 from the oak, 112 from the hill | 500 leave |

**What it showed.** 1,300 to 800, none wakes, 500 sleep, under all three.
Two rules claim the same 500 and the design does not choose. Stay first
ignores `from`. Become first, with a descendant as large as its source,
empties a thing that was meant to be undisturbed. G.3 is the only
scenario that tests `from`, and its source leaves. Add one where the
source stays.

### Sequence 6: turned back (a change interrupted by another)

```yaml
left:
  things:
    - { id: a, kind: lantern, count: 300, shape: { bones: lantern, at: [-0.8, 0.0], size: 0.1 }, material: solid }

right:
  arrive: 4
  things:
    - { id: b, kind: lantern, count: 300, shape: { bones: lantern, at: [0.8, 0.0], size: 0.1 }, material: solid }

both:
  things:
    - { id: c, kind: lantern, count: 300, shape: { bones: lantern, at: [-0.8, 0.0], size: 0.1 }, material: solid }
    - { id: d, kind: lantern, count: 300, shape: { bones: lantern, at: [0.8, 0.0], size: 0.1 }, material: solid }
```

Hold `left`. Show `right`. Half a second later, with the lantern about
0.1 on its way, show `both`.

| "The scene showing" is | Pairing | What is seen |
|---|---|---|
| `right` as described: `b` at 0.8 | `b` pairs `d`, distance 0 | The lantern carries on across the frame. A new one fades in on the spot it has barely left, on top of it. |
| The lantern where it is: -0.7 | `b` pairs `c`, distance 0.1 | The lantern turns back. A new one gathers on the right. |

**What it showed.** 300, then 600, with 300 woken, either way. The eye
expects the second. So "the scene showing" is two things: the things and
owners of the last scene asked for, and the positions as they are now.
J.1 and "it compares the two scenes and nothing else" are false as
written for Pair and for Reuse: add "and where things are". Codex reached
the same split from the supply side; this is the pairing side.

**Is a scene the same however reached?** Not for water to fire and back.
Interrupt water to fire at one second and show water again. Half the
band has died and been reborn on the fire's line, far from the path.
B.11 holds only if finding 2's pull brings them back.

**Do not ease on a timer.** If each eased value starts from what the
particle has at that moment, there is no "halfway" to be in. At `show`,
each particle writes down its present values, and eases from those. Ten
shows in a second (B.13) then cost ten snapshots and nothing builds up.
K.2 should read "from the particle's present value", not "from water's
value".

## Traits

**Size of the list.** About right in number, wrong in definition. "A
trait is one number" is true of six of the thirteen. The table also has
no column for drag or rebirth, so water's rebirth and solid's drag are
not defined anywhere.

**Pairs that are one.** Codex names carry with drag, and leaving with
fading. Others:

- **Wander and the turbulence field.** If wander is each particle
  jittering on its own, smoke and fire at "high" are **[Guess]** rising
  static. What makes smoke look like smoke is neighbours curling
  together. That is turbulence. Make wander a particle's response to one
  always-present turbulence, and drop the field.
- **Lift and gravity** are one field with a sign. **Pull and push** are
  one field with a sign. The eight fields are five.
- **A region and a home** (finding 2).
- **`arrive` and entering/leaving** both set how long a fade takes. "At
  once" also contradicts D.3.
- **"Rebirth: nowhere"** is either meaningless (life is forever) or a
  scene that runs dry. Remove it.
- **Wind and dust** differ by one trait. One of them is a setting of the
  other.

**Carry is two** (finding 8).

**Easing every particle in step.** Nine of the 28 pairs go from falling
to rising or back. Eased together, every particle's weight passes
through nothing at the same instant and the whole body turns round as
one. **[Guess]** That reads as a mechanical pause. Start each particle's
change at its own moment within `arrive`, in order of distance from the
new source or shape, so the change passes through the body as a front.
K.6 already requires this for life. It should be the rule for every
trait.

**Life.** Do not ease it. Halfway between forever and one second is
forever.

1. At the change, each particle gets a deadline spread evenly over
   `arrive`, nearest the new source first.
2. Until then it looks like the old material and moves more and more
   like the new one. Its own remaining life still ends it sooner if that
   is shorter.
3. At its deadline it fades by its old leaving, and is reborn as the new
   material with the new life.
4. Its first new life is cut short by a random fraction. Otherwise, when
   `arrive` is shorter than the life, the whole body dies together every
   cycle for ever. Particles woken at a change (B.5) need the same.

One second to forever is the same rule: each particle finishes its
present life and its next is forever. Codex's renewal rate is a sound
alternative for the timing. It does not say what a particle looks like
between the change and its first death, which is the visible question.

**Midpoints.** As the design stands: every trait eased, all particles in
step. All descriptions are **[Guess]**. "Cycle" means the life-cycle
traits of finding 1.

| Pair | Halfway | Is independent easing right? |
|---|---|---|
| Water, Wind | Paler band, falling at half rate, drifting | Yes |
| Water, Mist | The body stops falling and hangs, soft and pale | Numbers yes, not in step |
| Water, Smoke | Blue-grey dots swelling, hanging | No: cycle |
| Water, Fire | Pale dots hanging, flickering faintly; nothing has died yet | No: cycle. Two populations is the honest midpoint |
| Water, Ember | Slow fall, a dull colour neither material has | No: averaging colours makes mud |
| Water, Dust | Fainter, gentler fall | Yes |
| Water, Solid | A sagging outline tightening | Yes, if hold leads and weight follows |
| Wind, Mist | Faint veil, starting to lift | Yes |
| Wind, Smoke | Greying, swelling, rising | No: cycle |
| Wind, Fire | Faint dots brightening, random colours | No: cycle |
| Wind, Ember | Faint orange, starting to sink | Numbers yes; cycle no |
| Wind, Dust | Almost no visible change | Yes |
| Wind, Solid | Outline gathering, strays blown | Yes, hold leading |
| Mist, Smoke | Thicker, greyer, rising faster | No: mist's long life makes the change take as long as mist lives, unless the deadline rule cuts it short |
| Mist, Fire | Soft cloud starting to flicker | No: cycle |
| Mist, Ember | Warm haze that hangs | Numbers yes, not in step |
| Mist, Dust | Faint, hanging | Yes |
| Mist, Solid | Soft silhouette condensing | Yes, hold leading |
| Smoke, Fire | Orange-grey, rising | Either works; the source cannot ease |
| Smoke, Ember | Column stalls, grey-orange | Not in step; cycle |
| Smoke, Dust | Half-faded, half-grown dots | No: a particle caught mid-fade becomes immortal like that |
| Smoke, Solid | Grey outline with drifting edges | No: as above |
| Fire, Ember | Sparks slow, arc over and fall | Yes. The one pair where turning in step looks right |
| Fire, Dust | Flicker dying to faint specks | No: as Smoke, Dust |
| Fire, Solid | Flickering outline | No: reborn on the fire's line, a particle leaves its place |
| Ember, Dust | Orange dimming, same gentle fall | Numbers yes; cycle no |
| Ember, Solid | Falling flecks caught into an outline | Hold leading; cycle no |
| Dust, Solid | Grains gathering | Yes, hold leading |

## Feasibility

All times are **[Guess]** until measured.

**At a change.**

- Matching things: tens of things. Free, including least-squared pairing.
- Assigning particles literally nearest first means ordering every pair:
  20,000 by 20,000 is 400 million distances. Not at a click.
- Finding 4's two steps are cheap. *Who*: one pass giving each free
  particle its distance to a shape of some tens of bones, then pick the k
  smallest: about 400,000 distance sums for 20,000 particles. *Where*:
  two sorts of at most 20,000. Together perhaps under 10 ms on a phone:
  one late frame, once. If it proves slower, plan across two or three
  steps while the particles carry on under the old owners, and plan only
  the last `show` in any step.

**Each step.**

| Work | Cost | Where |
|---|---|---|
| Look traits | A snapshot per particle written at the change, the thing's values, and one progress number, mixed where the particle is drawn | Graphics card. No cost per step on the processor |
| Motion traits, fields, integration | A few tens of sums per particle | Processor |
| Wander and turbulence | The expensive one if noise is worked out per particle. Read it from a small moving grid instead | Processor |
| Hold on moving bones | Bones once per thing; one transform per particle | Processor |
| Flow around blockers | One formula per particle per nearby blocker. Speeding through a gap comes free if the flow is written as streamlines squeezed by the blocker, in the thing's own flat plane | Processor |
| Riding | Once per rider | Processor |

**Processor or graphics card.** Processor for step 2. The assignment, the
report and every count-and-position test need positions in ordinary
memory. Moving the simulation to the card and reading positions back at
each change costs more than it saves at these counts. Drawing will
probably bind first: tens of thousands of soft overlapping dots is a cost
in pixels, not particles.

**Depth.** Say whether a particle has its own depth. For step 2: each
thing has one depth, a particle's depth eases between things, and flows
are worked out flat.

**One experiment.** Sequence 1's `smoke` (whole frame, largest dots, most
overlap) on the oldest phone to be supported, with a slider for the count
and a graph of the time per picture. Hold each count for three minutes so
the phone heats and slows. Run it again with drawing off. The first run
gives the count; the second says whether drawing or moving set it. Then
time `show` for page-1 to page-3 at that count.

## Missing for step 2

Codex lists the fixture data. These are decisions:

1. A number, with a unit, for every trait of every material, drag and
   rebirth included. Whether gravity exists when no field names it.
2. How a particle travels (finding 7) and how a loose one arrives
   (finding 2).
3. How paths and regions refill (finding 2).
4. Who chooses particles first, and how particles map to places
   (finding 4). Ordered places.
5. What a leaving particle does, and for how long (finding 6).
6. Where a rider sits on its mount.
7. The bones and points for boat, tree, rabbit and bird. Formulas for
   sway, flap and swell. Where a swell's surface is.
8. The resting state's count. Whether an empty scene is empty (I.14) or
   is the resting state ("what shows when nothing else does").
9. The size of the pool, the length of a step, and "settled" as a number.
10. A seed. "Everything else can be checked from counts and positions"
    needs the same run to give the same positions.
11. What `report()` says after a change: who matched whom and by which
    key, how many came from each source, woke and slept, the longest
    distance travelled.
12. How dots are combined when drawn. If the order of drawing matters,
    the picture depends on which particles a thing happened to get, and
    C.6 fails for a reason that has nothing to do with motion.

## Questions only the author can answer

1. A bird leaves a tree that stays. Is the bird made of the tree, with
   the tree refilling, or does it gather beside a tree that is not
   touched?
2. Water becomes fire somewhere else in the frame. Should the water go to
   where the fire burns and light there, or fade where it is while the
   fire grows?
3. A tree leaves and nothing takes its particles. Does it fade as a
   tree, or come apart and drift as it fades?
4. Is "the rabbit falls" a scene, or the way the scene "the rabbit is
   lying down" arrives?
5. The lake was relabelled from the sea, and the sea from the river. A
   reader jumps from the river's page to the lake's. Is the lake the
   river?
6. Should a thing ever cross the whole frame to pair with another of its
   kind, or is there a distance beyond which one should leave and another
   gather?
