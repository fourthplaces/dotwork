# The middle layer: the transition

**Status: history.** Superseded. What is true of the engine now:
`particle-blueprint.md`.

24 November. A draft by Claude for Craig to push on. One page.

**Superseded.** This layer was built
(`playground/demos/particle-engine/transition.js`) and Craig judged the
approach "fundamentally incorrect". The code and its tests were
removed in the clean-up of 24 November and were never committed. The
page that is built now is `particle-named-dots.md`. This page is kept
as the record of what was tried.

Craig, of the two layers playing: "movement on the screen is great."
"The transitions" are "completely off." "You know what I think it was
- we set paths as soon as we transitioned from one thing to the next.
During transition what if we create paths with a top layer and then
render that?" "As part of the transition layer we can define how we
want pills to render from one state to the next." And: "the
transition layer can essentially define the paths for the watercolors
and how it transitions from one thing to the next, and so this can go
on for any kind of rendering system."

---

## 1. Three layers now

```
what is held   ->   the transition   ->   the rendering
(entities,          (how to get from      (dots of paint today;
 shapes, lines)      one state to          watercolour, or anything,
                     the next)             another day)
```

Each hands the next the same kind of thing: **points, with names and
places.** The rendering cannot tell whether a point came from the top
layer or from a transition. That is the whole trick.

## 2. What the transition layer is

**At rest it does nothing.** What is held goes straight through.

**At a change of scene** it is given two states: what was held just
before, and what is held now. For the length of the change it answers
in their place. Its answer is the same kind of answer: what points
there are, and where each is. When the change is over, it is out of
the way again.

**It is a pure function** of the state before, the state after, and
how far through the change it is. Nothing is set at the tap and left
to run. Ask it about the middle of a page turn twice, or backward, and
the answer is the same.

## 3. What it hands down

For each point, what the top layer hands down, and one thing more:

| | |
|---|---|
| its name, where it is, its colour, its look | as from the top layer |
| **how present it is** | from nothing to wholly. At rest, always wholly |

"How present" is all a transition ever says about how a point should
look. It never says how that is shown. Dots of paint show it by being
dimmer. Watercolour might show it by a thinner wash.

**The promise is the same as the top layer's:** a name lasts as long
as it is the same point, and a named point never leaps.

## 4. What one transition says

A transition is a row of data with a name. There may be thirty. Each
answers:

1. **Which points of the old state become which of the new.** None;
   only where the book says one entity takes another's; or all that
   can. (Its own colour first, the nearest first.)
2. **The path between them.** The wind's streams: the five winds,
   kept. Paint near other paint runs as one stroke.
3. **Who sets out first.**
4. **How present a point is on its way.**
5. **What becomes of a point that goes nowhere,** and where a new one
   comes from: it stays put, drifts, rises, falls, scatters.
6. **Its timing.** How far along its path a point is, for how far
   through the change it is. Added 24 November: see 8b.

**How each case is said, with nothing but points:**

| | In the transition's answer |
|---|---|
| a point in both states | passes through, untouched |
| a point that becomes another | the new point is there from when it sets out: it begins where the old one is, and follows its path home. Until then the old point goes on being what it was |
| a point that only goes | it stays, or follows its way out, less and less present; then it is not there |
| a point that only comes | it is in its place, not present at first |

**One thing is not a transition's to choose.** An entity that becomes
another picture of itself keeps its points: each goes to a place near
its own, inside the entity, wholly present all the way.

## 5. What this takes out of the rendering

Routes, winds, who goes where, waiting a turn. All of it. What is left
down there is small:

- **A dot stays on its point.**
- **A dot is as much seen as its point is present,** and gets there
  smoothly: that one rule is coming up, decaying, and dimming on the
  way.
- **Its stroke** is where it has just been. A travelling point is now
  a point like any other, so its stroke is any stroke.
- **Its restlessness.**

So the two things measured as wrong go without being mended. Travelling
paint was too fast because its route was squeezed in at the tap; here
the path has the whole change. Its strokes were too long because the
rendering guessed them; here it does not have to.

## 6. Any rendering

Because a transition speaks only of points, places and how present,
the same transition serves any rendering made from points: dots of
paint, watercolour marks, anything. The rendering owns how a point
looks. The transition owns where it is on its way.

**The limit, said plainly.** This holds for a rendering that paints
from points. One that is not made of points at all (a true fluid, say)
would need more than points handed down, and that would be a change to
all three layers, not to one.

## 7. What it can never do

1. Change what is held at rest.
2. Make a named point leap.
3. Outlast the length of the change.
4. Say anything about how a point is drawn.

## 8. Three things I am not sure of

1. **How fast along the path.** Paint on a line goes at an even speed,
   which is part of why it reads well. But every travelling point must
   arrive within the one length, so a long way must be gone faster
   than a short one. I would keep the kept journey's pace (it sets out
   as the point was going, and arrives at rest) and give it the whole
   change. To be seen.
2. **Time.** This layer is like the top one: a function of the moment.
   Only the rendering counts steps.
3. **Words.** The top layer's test forbids "wind" and "journey" in it.
   They would now live here, which is neither the top nor the
   rendering, so the test's list stays true for both.

## 8a. Built (24 November), and what building it showed

Craig: "Yes, build it." It is `playground/demos/particle-engine/transition.js`,
with its tests (`packages/particle-game/test/transition.test.mjs`,
written first). The paint layer lost its routes, winds and handing on,
and is about a third smaller.

- **A path is settled once, when its change begins**, from the two
  states as they are then; only its end follows its home after that.
  This page said nothing is set at the tap. That was wrong for the
  path's shape: worked out afresh at each moment, a point changed
  streams when its home moved, and leapt. It is still a pure function:
  the same two states give the same paths, and nothing is left to run.
- **A point sets out from where its old point was when the change
  began**, not from where that point is now. A point of paint on a
  line begins again elsewhere when its round ends, and a path that
  followed it leapt with it.
- **A change part-way through another needed no rule.** What a change
  takes its points from is this layer's own answer for the state
  before, wherever those points had got to.
- **The top layer keeps what ended for as long as its change lasts**,
  and can say where those points would be now. That is new in it.
- **A leap and a fast point are different things.** The book's test
  now sets each step against the one before and the one after.

**Measured (Claude), the valley to the sea, paint seen on its way, the
old engine against the three layers, stepped alike.**

| | Old engine | Three layers |
|---|---|---|
| longest stroke drawn, with the painter allowing 0.04 | 0.04 | 0.04 |
| paint on its way: half go slower than | 0.4 to 1.0 a second | 0.2 to 0.7 |
| ... and one in twenty faster than | 1.05 to 1.1 | 1.8 to 4.1 |
| the change is over at | past 2.5 s | 2.0 s, then it comes up |
| a step at rest | 2.7 thousandths of a second | 3.3 |
| a step during the change | 3.0 | 7.5 |

So the strokes are right now. The fastest paint is still two to four
times faster than the old engine's, which holds every point to 1.1 a
second and lets the far ones arrive late. Here every point must be
home when the change ends, so the far ones go fast. That is the first
thing in section 8, and it is Craig's to judge. And a step during a
change costs two and a half times the old engine's.

## 8b. Timing (24 November)

Craig, of paint on its way: "it looks like we need an ease in and ease
out function. I suspect that this is just a timing function ... right
now it feels really abrupt." "It appears there's zero ease." "I want
to make sure this is an easy affordance. Basically just a function
call right?" "I think tweening engines work like this too." "A
tweening engine is basically just a function on a clock. All we need
to do is just take the functions without the clock."

**Measured before.** Paint on its way went 0.9 a second, then 0.4, then
1.25, then braked. A path is a curve past ten points, not evenly
apart, and a point was taken past them at a steady count: fast where
they are far apart, slow where the wind had drawn them close.

**What it is now.**

```
where a point is  =  its path( its timing( how far through the change ) )
```

- **The path** says where. It knows how long it is all along itself
  (measured once, when it is settled), so "half way" means half the
  distance.
- **The timing** says when. It is a function from 0 to 1 to 0 to 1,
  with no clock in it: the usual ones by their usual names (linear,
  easeIn, easeOut, easeInOut, and the quad and cubic ones), or a
  transition's own. Unless a transition says, easeInOut.
- Changing either does not touch the other.

**Measured after,** the same change: on average 0.24 a second, 0.45,
0.63, 0.69, 0.68, 0.69, 0.82, 0.75, 0.45, 0.08. One rise and one fall.

**What it does not change.** How far a point has to go. One in twenty
still goes at about 3 a second at the middle of the change, and the
farthest at 5 to 8, where the old engine holds every point to 1.1.
That is still the first thing in section 8.

**Not yet the same call:** an entity gliding from one place to another
has its own ease built into the top layer. It could take a timing the
same way.

## 9. What happens to what is built

`held.js` stays as it is. `paint.js` loses its routes, its winds and
its handing on, and keeps the rest; its tests for those move here.
This layer is written fresh from this page, tests first, and judged
by eye: with the plain viewer first (points on paths, popping in and
out), then with paint.
