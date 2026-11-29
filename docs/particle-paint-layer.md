# The layer underneath: paint

**Status: history.** Superseded. What is true of the engine now:
`particle-blueprint.md`.

24 November. A draft by Claude for Craig to push on. One page.

**Superseded.** This layer was built (`paint.js`, `played.js`) and its
transitions were judged "completely off". The code and its tests were
removed in the clean-up of 24 November; they are in the history before
that. The page that is built now is `particle-named-dots.md`. This page
is kept as the record of what was tried.

Craig: "the rendering engine underneath that handles what refreshes
might look like. Including transitions ... it can be anything we want.
If we wanted to have like watercolors, for example, we could." And of
the top layer, played as plain dots: "Yes, it reads."

This page is one such layer: paint as dots. Another could replace it
without the top layer knowing.

---

## 1. What it is, in one sentence

It has dots of paint, and it keeps them on the points the top layer
holds. **Paint follows names.**

It never asks what a point is, or why it moved. It sees only names:
which are there, where each is, and which have begun or ended.

## 1a. How it runs: a tick (Craig, 24 November)

Craig: "decouple the bottom layer from even the timer. It should be
almost like on tick ... Given ... the frames at the top at any
particular point. Render what is below that. This also takes into
consideration ... the previous state ... if we tick from one state on
the top layer, and then all of a sudden an entity is dead. We know
based off of the previous state that there was a death. And then we
can store that. And then transition."

So this layer is one function, and it has no clock:

```
paint after  =  tick( paint before,  what the top layer holds now )
```

- It is given what is held, from whatever moment the caller chooses.
  It does not know or ask what time it is.
- It finds out what began and what ended by comparing with the paint
  it had. It writes that down in the paint, and carries on from there.
- The same paint before and the same answer from the top layer give
  the same paint after. Everything it remembers is in the paint, in
  plain sight, and can be saved.

- **It has no seconds in it.** A decay takes so many ticks, a journey
  so many ticks. Whoever calls it decides how often to tick. Time is
  in the top layer (which moment) and in the caller (how often), and
  nowhere here.

- **A step goes forward or back.** Craig: "we can just run a tick next
  or tick previous." Every dot that is fading or finding a new home
  carries one count: how many steps into it it is. A step forward adds
  one. A step back takes one away, and at nothing the dot is where it
  was before it began. So stepping back along the way it came is a
  true step back, with no second set of rules.
- **Who calls it is free.** A page may take one step for each picture
  the screen draws, which is honest about the device. A slow device
  may take two. A fade may be set to take fewer steps. Craig: "we can
  also adjust the steps based off of the user's device."

**Its shape, in Craig's words:** "Run on interval: let nextFrame =
next(frame);"

```
frame      =  { which step, what the top layer holds at it, the paint }
next(frame)      gives the frame one step on
previous(frame)  gives the frame one step back
draw(frame)      paints it; it changes nothing
```

A page that plays the book does only this, on every picture the screen
draws: `frame = next(frame); draw(frame)`.

**The caller as built first got this wrong, and Craig saw it** ("It's
still chunky", 24 November). It took sixty steps to a second whatever
the screen. On his screen, which draws 120 pictures a second, that was
a step in every other picture and none between: every position was
shown twice. Now it takes one step in every picture, asks the layers
above about the moment of that picture, and tells the rendering what a
step is worth on this screen: how many steps a dot takes to come up,
how often to keep where a dot has been, how quickly it roams.

**One limit.** Stepping back is exact along the way it came. If the
caller jumps to some unrelated moment, this layer sees names gone and
names new, and treats it as any change.

This settles the first of the three things in section 7.

## 2. The whole of what can happen

Only three things can happen to a name, so only three things can
happen to paint.

| The name | Its dot of paint |
|---|---|
| **goes on** | stays with it. Nothing else happens to it. |
| **ends** | is let go. It **decays**: it dims, going on a moment as it was going. |
| **begins** | a dot **comes up** there: the decay, backward. |

That is all there is at rest. A star twinkling, a leaf falling, the
galaxy's paint beginning again: each is a name ending and another
beginning, and needs nothing of its own. This is what the built engine
got wrong, and it is why its galaxy shot.

## 3. A change of scene

At a tap many names end and many begin, at the same moment. So there
is one more thing paint may do, and only then:

**A dot let go by a name that ended may be given to a name that
began.** Then it does not simply decay: it dims where it is, finds its
new home, and comes up there. Craig: "decay -> find new home."

Whether that happens, and how it looks, is the **transition**. Its
five answers, as before:

1. How much paint is handed on: none; only where the book says one
   entity takes another's; or all that can be.
2. The streams it travels in (the five winds, kept).
3. Who sets out first; and whether paint comes up as it arrives or all
   together at the end.
4. How much of it is seen on its way.
5. How paint that is not handed on goes: fade, dust, rise, fall,
   scatter.

**One case is not the transition's.** When an entity becomes another
picture of itself, its old names end and its new ones begin, in the
same entity. Its paint is always handed across, and seen all the way.
Craig: "particles shouldn't leave that live entity."

## 4. What is this layer's own

Things the top layer knows nothing of, and that live only here:

- **Decay**: how long paint takes to dim, and to come up. One for a
  change.
- **Being seen**: every dot, how much.
- **Restlessness**: a dot rests a little off its point and roams about
  it, more for a thinner entity. So a still page is calm, not dead.
- **Strokes**: a dot drawn out along where it has just been. Only its
  own path counts, so an entity gliding does not smear.
- **The route** of a dot finding a new home (the journey, kept), and
  who is given to whom (its own colour first, the nearest first).

## 4a. What it owes the painter

One thing, and it was missing from this page until Craig saw the
picture flash (24 November): **a dot is the same dot to the painter
for as long as it lives.** The painter gives each dab its angle, its
length and its thickness by the row it is handed in. So a dot keeps
one row from the step it comes to the step it is gone, and keeps it
when it is handed from one name to another.

## 5. What it can never do

1. Move a name's dot away from its point, while the name goes on.
2. Show paint at full strength anywhere but on a point that is held.
3. Change anything a reader sees at a stroke.
4. Outlast the length of a change: when it is over, every dot is on a
   point, or gone.
5. Ask the top layer anything but what it holds, and when.

## 6. How it is checked

**By tests**, from outside: a dot on a name that goes on is exactly
where the plain viewer has it, but for its restlessness; a name that
ends is never left with paint at full strength; no dot leaps; when a
change is over nothing is left on its way; a tap part-way goes on from
what is showing.

**By eye**, against the plain viewer and the old engine, side by side.
The plain viewer is what is true. This layer may only soften how it
arrives.

## 7. Three things I am not sure of

1. **Settled: it is a tick** (section 1a). Claude then asked for each
   tick to be told how much time it stood for. Craig: "I think here's
   the thing that's bleeding in here is that we're bleeding in time
   again." He is right, and it is withdrawn. **This layer has no time
   in it at all. It counts ticks.** A decay takes so many ticks. How
   often a tick happens is the caller's, and the caller's alone.
2. **Two dots for one place, for a moment.** When a name ends and
   another begins in its place, the old dot is still decaying while the
   new one comes up. So this layer needs some room beyond what the top
   layer holds. At a change with nothing handed on, it needs room for
   both scenes: the built engine ran out of exactly this at your
   window size.
3. **Where roaming belongs** is settled here by the top layer's page.
   If you would rather a place itself wandered, it moves up.

## 7a. Built (24 November), and what building it showed

Craig: "Great, let's try this, please." It is
`playground/demos/particle-engine/paint.js`, with its tests
(`packages/particle-game/test/paint.test.mjs`, written first), and a
caller, `played.js`, which is the only place that turns time into
steps: sixty to a second of the story.

- **A step back needed nothing of its own.** Every dot is a row, and
  what happens to it is written on the row with the step it happened
  at. What a dot is at a step is read off that. So `previous` is only
  the step number going back, and what was written for the steps
  ahead is still there when it comes on again. It remembers 240 steps.
- **If the future changes, it is forgotten.** Step back, show another
  scene, step on: what was written for those steps is dropped and
  found out afresh.
- **A change is told apart from a round** by one thing the top layer
  says: that who is held changed at this step. Only then is paint
  handed from names that ended to names that began.
- **Where it differs from the old engine on purpose:** a dot waiting
  its turn stands still (its name is gone, so nothing says how it
  should move); paint dims where it is and then sets out.
- **Not built:** paint handed on in sight from a named part or colour.
  Coming up all together is built and not yet looked at.

## 8. What happens to what is built

`held.js` stays as it is: you have judged it. `engine.js`, the mixed
one, is not built on. This layer is written fresh from this page, to
ask the top layer and nothing else; what is sound in the mixed engine
(the move's three parts, who is given to whom) is carried across by
hand, not by keeping the file.
