# A dot comes, and a dot goes

**Status: history.** A design that was built. What is true of the
engine now: `particle-blueprint.md`.

**Status: built (24 November), as the third and simplest draft says.
How it looks is Craig's to judge.** What building it showed is in
section 10.

For the new engine only: the top layer (`particle-engine/held.js`) and
the transition room (`transition-room/`).

## 1. The problem, and only the problem

Craig: "there is no fading in, fading out of particles as they arrive
on the scene and leave the scene. They just appear and then
disappear."

Measured, every row of every page, every tick: 5 to 381 dots a second
arrive and as many leave, depending on the page, and every one does it
at full strength.

Craig, of the second draft: "Is there a simpler design that satisfies
exactly the problem that we're solving?" Yes. This is it. The second
draft also changed a rule in the change of page, for a fault he had
not raised. That is taken out of this page: see section 6.

## 2. The idea

**In this engine nothing ends by surprise.** Where every dot is comes
from the tick alone. So when a dot will end is known before it ends.

So a dot is not faded out after it has gone. **It falls out of sight
over its last moments, while it is still there, and is gone when it
ends.** And it rises over its first moments.

Nothing is remembered. Nothing is drawn that the layers above have
stopped holding. There are never two dots for one place.

## 3. The whole of it

| Layer | What it gains |
|---|---|
| **What is held** (the top layer) | One more fact for each point: **how near it is to the beginning or the end of its time**, whichever is nearer. A point that does not run in rounds says "never near". It still says nothing about being seen. |
| **A dot** | One more number beside its sight: **how much of it is here**, from none to all. |
| **The drawing** | It paints a dot's sight times how much of it is here. |

And one number, for Craig to set by eye: **how long a dot takes to
come or to go**. To begin with, half a second.

```
how much of it is here  =  how near it is to either end of its time  /  how long a dot takes to come or go
                           (and never more than all of it)
```

- **Its size is not touched** (Craig, 23 November: "Particles should
  not get smaller than they actually are").
- **With that one number at nothing, every picture is, number for
  number, what it is today.** That is what makes it an addition.

## 4. Why nothing else has to change

- **A change of page learns nothing new.** The line already carries
  everything about a dot from one scene to the next: where it is, its
  colour, its sight. "How much of it is here" is one more name in that
  list. A travelling dot's is the mix of its two ends', by the same
  line.
- **The drag is not touched.**
- **"Here" is its own number, not folded into a dot's sight**, because
  a change works out how much to dim a travelling dot once, at the
  tap, from its sight then. Folded in, a dot still rising at the tap
  would be dimmed too little. (I had this wrong in the second draft
  and found it going through the page again.)

The top layer once had "since when" and I took it out this morning as
not needed. This is the same kind of fact, and now something reads it.

## 5. What it will look like, that only Craig can judge

1. **A dot is already dim when it reaches the end of its line.** The
   river thins over its last half second and fills over its first.
   This is what the home page's river does since this morning.
2. **How long: half a second**, or longer, or shorter. The shortest
   life of any dot in the book is 2.5 seconds, so there is room.
3. **Paint that lives a short time is a little dimmer over all.** A
   dot that lives 2.5 seconds spends a second of it coming or going:
   on average it is four fifths as seen as now. Long-lived paint is
   not changed to speak of.

## 6. What it leaves as it is, on purpose

- *(Cured the same day, on Craig's "please fix": section 11.)*
  **Travelling dots that are cut short in a change.** 1 to 7 in a
  hundred, measured: the place they left, or the one they are going
  to, begins again, and they vanish on the way. This design softens
  it without trying to: the half of such a dot that belongs to the
  place that is ending fades with that place. It does not cure it.
  The cure is a rule in the change (a dot travels only if it and the
  dot it is going to will both last the window). It was in the second
  draft. It is its own piece, for when Craig has seen it and minds.
- **One length for both coming and going.** Two could be had later by
  the top layer saying two facts instead of one.
- **The drag at the end of a window.** *(Corrected, 24 November, after
  measuring: I had written that the drag starts again at the tap and
  at the end of a window. At the tap it does not: a change, asked
  about a tick before the tap, says where its dots were. At the end of
  the window it does jump: the next picture is asked where its own
  dots were, not where the travelling ones came from. With a stroke of
  12 ticks, 3 to 12 in a hundred of all the stroke there is goes in
  one tick; with 40 ticks, 12 to 43.)* Separate, and small only while
  the drag is short.

## 7. The tests, written first

- **What is held**: a point on a running line is nearest an end of its
  time when it begins and when it ends, and farthest half way; from
  one tick to the next that changes by one tick's worth and no more. A
  still point says "never near".
- **A dot**: it is not here at all on the tick it begins, wholly here
  half a second on, and not here on the tick it ends. Its sight is as
  it was.
- **The book at rest**: on all twelve pages, no dot arrives or leaves
  at more than one step of "here". (Today: every one at full.)
- **A change**: across the tap and the end of the window, no dot's
  "here" moves by more than a step.
- **An addition**: with the number at nothing, every picture of the
  book and four changes are number for number as before.

## 8. What was considered, and set aside

- **Draw a dot for a while after it has gone** (the old paint layer's
  way). It needs room for two dots in one place, something
  remembered, and names that hold across a page turn.
- **Work it out by comparing one tick with the last.** It would only
  know a dot had gone once it had.
- **Put it in the drawing, beside the drag** (the first draft). Then a
  change needed five kinds of dot each with its own answer.
- **Change the rule that cuts a travelling dot short** (the second
  draft). A good change, but for another fault: section 6.
- **Fold it into a dot's sight**, or into the top layer's "strong".
  Section 4; and the top layer must not say how much a point is seen.

## 9. What is not known until it is built

- **Speed.** One more number carried for each dot. A change of page is
  already too slow; this must be measured, not assumed.
- **It assumes the pace does not change** while a dot is coming or
  going.

## 10. Built (24 November), and what building it showed

Craig: "Yes, build it". Tests first: they failed, then the code.

**Where it is.**

| Layer | File | What was added |
|---|---|---|
| What is held | `particle-engine/held.js` | `BEEN` and `LEFT`, beside a point's place and look: how long it has been and how long it has left, in the count of time it is asked in. (One fact at first, `NEAR`, the lesser of the two. Two since section 11, which needs the second by itself.) |
| A dot | `transition-room/transition.js` | a ninth prop, `here`. A dot made by hand is wholly here |
| A picture | `transition-room/picture.js` | `here` from `NEAR`, and the number `PICTURE.comes`: half a second. A book of pictures has one `comes`, which a page may turn |
| The drawing | `transition-room/painter.js` | paints sight times `here` |
| The page | `transition-room/book.html` | a slider: "comes and goes, in seconds" |

The change (`whole.js`), the strokes and the rivers are not touched.

**Measured (Claude).**

- **At rest, on every page, the most that is painted of a dot at the
  moment it arrives or leaves is 0.017**: one step. It was full
  strength, every one.
- **In the middle of a change**, of the rows that come to hold another
  dot, half are now painted at 0.03 or less at that moment, where it
  was about a half. Some still go at full strength: the travellers
  that are cut short. Softened, not cured, as section 6 says.
- **Over all, a page is 99.3 to 99.9 in a hundred as much here as
  before.** The dimming of short-lived paint (section 5, point 3) is
  true of those dots and too small to count over a page.
- **With no time to come or go it is number for number as before**:
  five pages and four changes, 10.2 million numbers, none differ from
  the last commit.
- **Speed: 2 to 5 in a hundred slower.** A tick of a change 30.5 ms
  then, 31.9 now; a page at rest 11.9 then, 12.3 now (worked out the
  way the tests run it, which is slower than a browser).

**What building it showed.**

- **A picture's answer for a place that held nothing depended on what
  had been asked before.** It set such a place's sight and where it
  was to nothing, and left its depth, colour and size as they last
  were. Nothing painted them, but it was not "the tick alone". Found
  by the new test, and mended: such a place now says nothing at all.
- **Two words cost a fifth of the top layer's time.** Written the
  plain way, the new fact made the top layer 28 in a hundred slower.
  It was not the arithmetic: where the tests run the engine, looking
  up `Infinity` and `Math` by name at every point is slow. Said once,
  outside the loop, the cost went. The engine says `Math` at every
  point in many places. That is worth knowing for the work on speed,
  and it means times taken this way overstate what a browser does.

**Not seen by me.** Whether a dot dim at the end of its line is
right, and whether half a second is. The slider goes from nothing to
two seconds.

## 11. A dot sets out only if it will last the journey (24 November)

Craig, told the edges were the drag snapping at the end of a page turn
and dots cut short on the way, and that both came from one old rule:
"please fix".

**The old rule.** A dot set out regardless. On the way it was cut
short if the place it left, or the place it was going to, began again
with another dot. So that no stroke joined it to what came after, it
had a name of its own on the way ("of the two it goes between") and
was named again when it arrived.

**The rule now.** Each dot says how many ticks it has left (the top
layer's `LEFT`, carried by a dot as `left`; not a prop, nothing is
mixed). At the tap:

- **A dot and the dot it would become travel as one only if both will
  last the window.** If either will not, they are not paired: the old
  one goes where it is, as it would have at rest, and the new one comes
  where it is.
- **A travelling dot has one name all the way: the name of the dot it
  becomes.** Nothing is named again on arrival.
- **It is the dot its place held at the tap.** Asked about a tick
  before that dot began (a stroke looks back across the tap), the row
  holds no dot.
- A dot that says nothing of how long it has left lasts for ever.

The watching for a cut, every tick, for both places, is gone. So is
the name "of the two".

**And when a change is let go.** Not at the end of its window. A
stroke looks back some ticks, and the scene being come to can only say
where its own dots were then, not where a travelling one was. So the
page keeps a change until no stroke looks back into its window. It
can, because once its window is over a change shows its new scene with
each dot under the same name.

**Measured (Claude).**

| | Before | Now |
|---|---|---|
| Travelling dots cut short on the way | 1 to 7 in a hundred | none |
| The most that is painted of a dot at the moment its row comes to hold another, mid-change | all of it | 0.02 |
| All the stroke there is, lost in the one tick the window ends (stroke of 12 ticks) | 3 to 12 in a hundred | under 1, as on any tick |
| The same, with a stroke of 40 ticks | 12 to 43 in a hundred | 1 to 3, as on any tick |
| A tick of a change, to work out | 30.9 ms | 30.6 ms |
| A tick of a page at rest | 12.1 ms | 12.5 ms |

**What it costs.** Dots that will not last the window stay where they
are. For five seconds: 0.2 to 5 in a hundred of a page; for eight, up
to 6.

**Two things I got wrong on the way, and say plainly.**

- **I said the renaming was what made the drag snap.** It was half of
  it. With one name all the way the snap was exactly as big as before:
  the other half was the page letting go of the change too soon. Both
  were needed.
- **My first version let a leap back in at the tap.** Naming a
  travelling dot only by where it was going, a stroke looking back
  across the tap was drawn from where the dot *before* it had ended: 54
  of them with a stroke of 12 ticks, 433 with 38, the longest nearly
  the whole picture. I saw one in a still, as a long straight line.
  Mended (the third point above), and a test on the book holds it.

## 12. A stroke that bends (24 November)

Craig, with the stroke turned up to 38 ticks: "as these pills follow
their path ... they're a little bit stiff and so they need to curve to
their path."

**Measured.** A stroke was a straight line from where its dot was to
where it is, so it cut across any bend the dot came round. How far a
stroke's middle was off the way its dot really came (a dot is about
0.006 wide):

| Stroke | Straight: off by more than a dot's width | Bent, as it is now |
|---|---|---|
| 12 ticks | none | none |
| 24 ticks | 3 in 10 | none |
| 40 ticks | 8 or 9 in 10 | 2 in a hundred |

(Looked at a quarter, a half and three quarters of the way along each
stroke. At 40 ticks half of the bent strokes are within a sixth of a
dot's width of the way their dot came; the worst is 0.029.)

**Done.** The strokes layer also says where each dot was half way
back. The drawing draws one ribbon along the curve through the three
places: round at both ends, as wide all along. One ribbon and not
pieces end to end, since pieces would lie over each other at each join
and partly seen paint would show darker there. A dot at rest is a
round dot, as it was. Asking costs no more: the layer already kept
every tick back to the stroke's length.

**What I am not happy with, in sections 11 and 12** (Craig: "Happy
with the fixes?").

- *(Mended in the clean-up the same evening: the strokes layer says
  when a change may be let go, `strokes.over`, with its own test; the
  page asks it.)* **"Kept until no stroke looks back" is in the page,
  not in a layer.** It is right, but another page that shows a change would
  have to remember it, and the test holds a copy of the rule and not
  the page's own line. What is shown over time has no owner but the
  page.
- **The drawing of the ribbon has no test.** It runs on the graphics
  card. It is checked by two stills and by the measuring above, which
  measures the curve and not what is painted.
- **What a long stroke costs in a browser is not measured.**
- **A page at rest is 3 to 10 in a hundred slower**, from the top
  layer saying two facts where it said none this morning.
- **The top layer's answer changed twice in a day**: one fact, then
  two.

## 13. Pills "chunking in" as they arrive: what was measured, and proposed

Craig: "as these pills follow their path, they're kind of chunking in
again. This is especially when fading in."

**Measured, and it is partly my doing.**

- A travelling dot goes from a quarter seen to four fifths seen in
  about 170 thousandths of a second (a tenth of them in under 110).
  Before I turned "how soon it fades" from 20 to 160 to stop the
  shooting stars, it took about 430.
- They come up in bunches: in the busiest twentieth of a second, 190
  to 400 dots, where 40 to 90 would come if they came evenly. That is
  the gusts: all the dots of one stream arrive together.

**Why one number cannot mend both.** "How soon it fades" is one
number for both ends of a journey. High, and paint is out of sight
before it dashes (no shooting stars) but comes up late and all at once
(chunking). Low, and it comes up gently but while it is still dashing.

**What I would do, for Craig to judge first.** His words of 22 and 23
November: fade out, then go, and "the colors should only fade in when
they're actually in position". So: a dot arrives a little before its
own time is up, and comes up *where it is*, over the same half second
any dot takes to come. And it fades *where it is* before it sets out.
Then "how soon it fades" is not needed at all: one notion of coming
and going, at rest and in a change. It changes how a journey's time is
spent, so it is his to say yes to.

## 14. Built: it goes out where it is, goes, and comes up where it lands (24 November)

Craig, to the proposal in section 13: "Yes, do it".

**How a travelling dot's time is spent now.**

1. **It goes out of sight where it is.** For a little while after it is
   due to set out it has not moved, and its old place is less and less
   seen, down to "seen on its way".
2. **It goes**, as little seen as that all the way, by its river.
3. **It comes up where it lands.** It is in its new place a little
   before its time is up, and comes up there, in that place's colour.

The little while is the same at both ends: `HOW.comes`, 60 ticks, and
never more than a third of the dot's own time. The page gives it the
same number as a dot at rest takes to come or go, so one slider,
"comes and goes", sets both.

**Where it is.**

- **The line** (`through`): a dot may rest at each end of its time
  (`way.rests`). For that long it is still where it was, and for as
  long at the end it is already where it is going.
- **The change** (`whole.js`): a dimmed travelling dot rests `comes`
  ticks at each end, and its two ends say how seen they are: the old
  place less and less as it is let go of, the new place as little
  until the dot has landed. The line mixes them as it mixes anything.
- **Taken out**: "how soon it fades" (`HOW.fades`), its slider, and
  this morning's way of saying one place many times over (`{ place,
  times }`), with their tests. Nothing uses them.

**Measured (Claude).**

| | "fades" 20 | "fades" 160 | Now |
|---|---|---|---|
| Fast strokes painted at over a fifth (tree to valley) | 658 | 56 | none |
| From a quarter seen to four fifths, as it arrives | 430 ms, still moving | 170 ms | 225 ms, in its place |
| The same with "comes and goes" at one second | | | 440 ms |
| A tick of a change | 30.9 ms | 30.9 ms | 30.9 ms |

A test on the book holds the rule itself: whenever more of a
travelling dot is painted than is seen on its way, it is exactly where
its old place or its new place is.

**What is not changed, and may still read as chunking.**

- **Dots land in bunches.** In the busiest twentieth of a second 190
  to 400 land, where 40 to 90 would if they came evenly. That is the
  gusts: all the dots of one stream set out and land together. Each
  now comes up over a quarter of a second or more where it popped, but
  a whole stream still comes up together. The number is `PACES.gusts`.
- **The wind on its way is quicker.** The window is the same, and each
  dot now stands for half a second at each end of its own time, so it
  has a second less to travel in. A longer window gives it back.

**The stroke slider** on the page now goes to 120 ticks (Craig: "I
want to make these strokes longer"). A stroke bends through one place
half way back; at 40 ticks that was within a dot's width for 98 in a
hundred. At 120 it has not been measured, and will cut more corners.

## 15. A long stroke, and a new dot's stroke (24 November)

Craig: "I want to be able to set drag to 500 please." Then, with a
long stroke: "also strokes are not fading in on birth", "they are just
appearing".

**The slider goes to 500 ticks**, a little over four seconds.

- **What it keeps is bounded.** A stroke needs what was said at every
  tick back to its length. For 500 ticks and 30,000 dots that is about
  190 megabytes. So the strokes layer keeps no more than 64 of them:
  every tick while a stroke is short, every few when it is long, and
  where a dot was between two of those is worked out between them, as
  it already was when a screen skips ticks.
- **A ribbon's curve is drawn in 16 pieces**, where it was 8.

**A new dot's stroke grows from where it began.** Before, a dot had no
stroke at all until it was as old as a stroke is long, and then the
whole of it at once. With a stroke of 12 ticks nobody could see that:
the dot was still coming up. With a long one it was plain. Now a dot
younger than its stroke is long is drawn from where it began.

| A stroke of | Strokes that appeared all at once, page 8 at rest, 5 seconds | The most one grew in a tick |
|---|---|---|
| 38 ticks, before | none over 0.02 | 0.018 |
| 120 ticks, before | 337 | 0.058 |
| 500 ticks, before | 337 | 0.240, a tenth of the picture |
| any of them, now | none | 0.010 at most, its own step |

**What that costs the design, said plainly.** Until now the strokes
layer remembered nothing: asked afresh it gave the same answer as
asked tick after tick. That is still so for every dot as old as its
stroke is long. But where a *younger* dot began is something it can
only know by having kept it. Asked afresh (stopped, and stepped to
another tick), it draws such a dot as a dot. The layer's own page and
its tests say so.

**Not good at 500, and known.**

- **A stroke bends through one place only**, half way back. Over four
  seconds a dot may go round several bends; the ribbon is one smooth
  arc and will cut across them. More places along the stroke would
  mend it, and is not done.
- **For as long as the stroke is, after every tap, the page works
  harder**: it has not yet kept far enough back, and asks the scene
  three times a tick. In a browser: about 50 ms a picture for the four
  seconds after a tap at 500 ticks, where it is 6 at rest once it has
  what it needs.

## 16. The way a dot came: a long stroke follows it (24 November, night)

Craig: "Fix everything that's open." One of those: very long pills cut
across bends.

**Measured first.** A stroke bent through one place half way back, as
section 12 left it, against the way its dot really came (looked at
every eighth of the way along; a dot is about 0.006 wide):

| Stroke | Off by more than a dot's width, one place | Through the places it has now |
|---|---|---|
| 12 ticks | none | 0.5 in a hundred |
| 40 ticks | 19 to 24 in a hundred | 2.3 |
| 120 ticks | 85 to 91 | 2.7 |
| 240 ticks | 98 or 99 | 4.6 |
| 500 ticks | all of them | 2.4 |

(Section 12 says 2 in a hundred at 40 ticks for one place. That was
looked at only at the quarters of a stroke, where it is best. Looked
at every eighth it is 19 to 24. The table above is the truer one.)

**Corrected, 24 November, after Astra's review.** The right-hand
column was wrong for what the page showed. I measured it with the
strokes asked about the change all along. The page does not play it
so: it shows the scene, then the change, and at that swap the strokes
let go of all they had kept. So for as long as a stroke is, after
every tap, the page drew the old one-place curve. At 500 ticks that
was most of a page turn: 49 to 100 strokes in a hundred off their
dot's way, not 2.4. Section 20 has the measurement and the mending;
since then the right-hand column is true of the page.

**Done.**

- **The strokes layer says the way a dot came as places along it**,
  evenly apart in time: one for about every eight ticks of stroke,
  three at the least (as a short stroke always had), thirty-three at
  the most. And how long the way is. A new dot's places are spread
  over the time it has been.
- **The drawing draws one ribbon through all of them.** The places go
  to the graphics card as a sheet of numbers, since a dot can be given
  only a few numbers of its own.
- **What it costs**, worked out the way the tests run it: nothing at
  12 ticks; 4 ms a tick more at 120; 10 more at 500, on a tick of 31.

## 17. The drawing has a test (24 November, night)

`playground/demos/transition-room/painter-test.html`. The painter paints a
few strokes it knows the answer for, the page reads the picture back,
and says what it found: twelve things, each "yes" or "NO". A dot at
rest; a straight stroke, and its round ends; a stroke round a bend,
painted on the bend and not on the straight line between its ends; a
dot half here, half seen, not here at all; and among five thousand
dots, that each reads its own way. All twelve say yes.

It is a page, and not part of `npm test`: it needs a browser. It is on
the home page under the new engine.

## 18. What keeps the layout so (24 November, night)

`packages/particle-game/test/layout.test.mjs`, part of `npm test`: no
line of the new engine or its pages over 131 characters; past a
file's opening comment none over 120, and hardly any over 100; and a
page keeps the backslash in a closing script tag it writes. A wide
line now fails the tests. The formatter is still not part of the
project.

## 19. Looked into, and not mended (24 November, night)

**How long a page turn takes to work out.** In a browser, on this
machine, for the turn from page 8 to 9 (33,000 dots):

| | A tick |
|---|---|
| The top layer, one page | 3.3 to 3.6 ms |
| A picture of it (the top layer and its dots) | 4.3 ms |
| A change (two pictures, and the line between) | 12.7 ms |
| With the strokes and the drawing | 13.9 ms |

At 120 ticks a second there are 8.3 ms. So a page turn is drawn at
every other tick. Where the time goes, in the top layer: on page 8,
21,000 of its 30,000 points sway, and those are two thirds of its
time; 4,700 run along lines, and are the other third; the 4,200 that
do not move cost nothing. (I tried writing the still ones as one
piece. It bought nothing, for that reason, and I took it out again.)
Each swaying point asks its shape where it is, through a function made
for any shape. Making that quick means working inside how a scene is
written, which the old pages read too. That is a piece of its own.

**Dots landing in bunches.** A slider is on the page, "a stream lands
together". But measuring it showed the streams are the lesser part.
With it at nothing, 212 dots still land in the busiest twentieth of a
second where 79 would if they came evenly; at one, 297. The rest is
that every dot must be in by the end of the window, and a long way
cannot end early: so more land late than early. That is what one
window means, and it is his rule.

## 20. Astra's review, and what was mended (24 November)

Craig: "I would love for a review by Astra." "I just want to see how
Astro feels about our code." Astra reviewed the new engine at commit
`9207faf` and changed nothing. Six findings. I ran each myself before
touching anything: five held, and the sixth is a judgement I share.
Craig: "Yes, fix them." And: "I want to make sure that we're not doing
any patchwork."

### What was found, and measured

| # | Finding | Measured |
|---|---|---|
| 1 | The strokes let go of all they kept when the page swaps what it shows | At a stroke of 500 ticks: 22 in a hundred of all the stroke lost in the tick of the tap, 19 when the change is let go; about 1,200 strokes became dots each time; and between, 49 to 100 in a hundred off their dot's way |
| 2 | The ease turned part-way: the stroke points backward | Head at 0.125, its other end kept at 0.300; asked afresh, 0.027 |
| 3 | "The nearest" not always the nearest | 20 turns of 45,381; the worst a tenth too far |
| 4 | Stopped at a tick, "comes" turned: the change does not ask again | 1,176 of 12,479 rows as before, wrong by up to 0.75 |
| 5 | An ID is not a whole identity | Page 8: 29,984 dots, four different IDs |
| 6 | `twoEnds` is the hardest part to read | A judgement; I agree |

At 12 and 40 ticks finding 1 costs under 2 in a hundred, and the tests
went no longer than 40. That is why none caught it.

### The roots, and what was done at each

**1 and 5 are one thing.** `particle-named-dots.md` says an ID is who
holds the point, which place of theirs, and which round, and that
"Nothing may use a row as an ID." The code's ID is only the round; the
row says the rest. Within one thing that is the same, because a row
there is always the same place. Between two things it is not: a scene
and a change keep the same dots in different rows.

- **A change says which of its rows are which of another's**
  (`rowsIn`): of the scene it left and of the scene it goes to. It
  had the facts already; it is how it pairs dots.
- **The strokes carry what they kept across by that**, dot for dot.
  Of a thing that is nothing to the last one, they begin again.
- **Two accounts must not disagree.** What is carried has to be what
  the change itself would say if asked about those ticks. It was not
  quite: before the tap a change named a travelling dot by the place
  it was going to *as that place was then*. So a dot beginning there,
  in a scene not yet shown, cut the stroke of a dot in plain sight.
  Now, before the tap, a travelling dot is the dot it is at the tap,
  where the scene it left had it; and a dot that only comes is not
  there before the tap. A test holds that carried and asked afresh
  are the same, to a hundred-thousandth.
- **The ID was not made whole.** A travelling dot takes a new name at
  the tap, so the change must say which was which either way. A note
  on `particle-named-dots.md` says what is true.

**2 and 4 are one thing.** Craig's rule: "Pure with memoization." Two
things that were kept went by the tick alone, while the page can turn
a knob at that same tick.

- **A change keeps nothing from one asking to the next.** One
  working-out serves both ends of the line, and that is all.
- **A thing whose way is turned says it has been retold** (`retold`),
  and the strokes let go of what it said before.

**3.** It stopped looking one ring of cells past the first that held
anything. Now it stops when no ring still to look at can hold a nearer
place.

**6.** A table in `whole.js`, above `twoEnds`: for each of the five
kinds of dot, its two ends, which dot it is, and when it is drawn
aside.

**And one line of the page.** Stepping a tick back went into the
change by another rule than the one it was let go by. Now the same.

### After

| | Before | Now |
|---|---|---|
| Stroke lost at the tap, 500 ticks | 22 in a hundred | none (0.06 more) |
| Stroke lost when the change is let go | 19 in a hundred | none |
| The same two at 120 ticks | 5 and 4 | none |
| Off their dot's way, mid-turn, 500 ticks | 49 to 100 in a hundred | 0 to 4 |
| The ease turned: where the stroke begins | 0.300 | 0.027, as asked afresh |
| Turns that did not take the nearest | 20 of 45,381 | none |
| Rows stale after "comes" is turned, stopped | 1,176 | none |
| A tick in the 300 after a tap, 500 ticks (in node, which runs slow) | 123 ms | 39 ms |
| The tick of the tap itself (the same) | 135 ms | 45 ms |

The last two fell because the strokes no longer ask the scene three
times a tick after every tap. Making a change costs what it did.

**On the page itself**, in a browser, at 120 pictures a second, 30,652
dots, a stroke of 500 ticks, page 8 to 9: all the stroke at the tap
went from 1408.1 to 1408.2, and when the change was let go from 3639.1
to 3638.0. No errors. The tap took 99 ms.

**Tests.** 130, all passing: the 120 from before and ten new, each
written first and seen to fail.

**Not seen by me.** How long strokes look through a page turn now.
That is Craig's to judge by eye.

**Still so.** Two things that hold the same dots but say nothing of
each other: the strokes begin again. Astra's circle (6.27 to 4.00) is
that case, and is right as it stands: nothing told them which dot was
which.

## 21. "Let's fix it all" (24 November)

Asked how I liked the code after Astra's review, I named what I did
not like. Craig: "let's fix it all". Each thing, and what became of it.
Every rewrite was checked number for number against the commit before
it: every dot and every stroke of a page turn, at four lengths of
stroke, a change asked about before its tap, a change set out from a
change, and three other pages. The same throughout.

| What I did not like | What became of it |
|---|---|
| `twoEnds`: five kinds of dot tracked through six lists of flags | **Rewritten.** An end stands on a place, and one rule says where: on its own place if that holds its dot; if not on the other end's, unseen. The rule is written once and used for both ends. Which dot a row holds is one small function. The kinds have names in the code, not numbers |
| The strokes layer had state all through it | **One named memory**, "what was said", with three rules written at the top of the file: it is only so as not to ask twice; it stands only while the thing would say it again; it goes with the dots. Two look-ups that did the same became one, and three ways of laying a stroke's places became two |
| What a scene or a change "may say" was in comments in three files | **One place**, in `transition.js`: "WHAT CAN BE ASKED". Two tests hold it: each thing says what it must, in the shape written; and nobody asks a thing for a name that is not written there |
| The tests were hard to read | **Laid out**, as the engine was: 289 of their lines had been over 200 wide. The layout test now holds them too. Only a test's name may be long: it is one sentence |
| The comments carried history | **Taken out**, into the studio page. The code says what it does now |
| The ID: the page said one thing, the code another | **The page reworded** (`particle-named-dots.md`, section 2). Craig has not read the new wording |
| My tests tested what I had thought of | The stroke test now runs **at every length the slider allows**, 12 to 500 ticks, where it stopped at 40 |
| My wrong number came from a script nobody could run | **The measuring scripts are in the project**: `packages/particle-game/measure/`, run by `npm run measure`. Each says which section of this page it stands behind |
| A page turn takes longer to work out than a tick | **Quicker, and still too slow.** See below |

**One more thing found on the way.** The list of what a change may be
told (`HOW`, in `whole.js`) had been left unreadable by my own
laying-out earlier: its comments were split round the lines they spoke
of. Rewritten by hand, each line under its whole comment.

### Speed

Measured as a browser runs it (the scripts are loaded the same way),
on the turn from page 8 to page 9, about 30,000 dots:

| | Before | Now |
|---|---|---|
| The top layer, one page | 4.7 ms | 4.5 |
| A picture of it | 6.0 | 5.0 |
| A change (two pictures, and the line between) | 14.5 | 12.0 |
| On the page itself, mid-turn (not the same turn both times) | 12.7 to 13.9 | 11.2 |

**What was found.** A picture wrote eleven rows of numbers at once for
each point. Written a row at a time, the same work takes a fifth as
long: 1.1 ms a picture became 0.2. That is nearly all of the gain. Two
smaller things: what is the same for every point at a moment is worked
out once, not once a point.

**Still too slow.** At 120 ticks a second there are 8.3 ms, and a
page turn takes 12. So a page turn is still drawn at every other
tick. Where the 12 ms go now:

| | Share of a tick |
|---|---|
| The scene file both engines read (`layers.js`): where each painted point is | 47 in a hundred |
| The top layer | 24 |
| The line between the two scenes | 11 |
| The two ends | 9 |
| A picture's own part | 4 |

Nothing in the scene file stands out. I took out, on a copy, the part
I most suspected (what is painted behind what): it was 0.3 ms of 4.3.
The time is spread through many small functions, each called once a
point. Two things would make a real difference, and neither is done:

- **Ask each scene only for the dots that still matter.** A dot that
  has arrived no longer needs the scene it left; one that has not set
  out does not yet need the scene it goes to. By my count that is a
  quarter of both scenes' work. It changes what a scene can be asked,
  so it is a design to agree, not a tightening.
- **Rewrite how the scene file places a point**, so that it works on
  rows of numbers and not one point at a time. The old engine reads
  that file too.

**Not slower anywhere but one place.** The strokes layer, rewritten,
is as quick as it was at short strokes, and about a twentieth slower
at 500 ticks (9.4 ms against 8.9, in node): the plainer code looks at
each dot's name where the old had a short cut.

**And a long stroke at rest is over a tick too**: 11 ms at 500 ticks,
7.6 at 120, 5.4 at 12.

### How closely a stroke follows its dot, as the page plays it

From `measure/follows.mjs`, strokes off their dot's way in a hundred,
at five moments through a turn:

| Stroke | 90 ticks after the tap | 210 | 330 | 450 | 570 |
|---|---|---|---|---|---|
| 12 ticks | 0 | 0 | 0 | 1 | - |
| 40 | 18 | 3 | 2 | 1 | 0 |
| 120 | 0 | 3 | 5 | 2 | 0 |
| 240 | 0 | 4 | 8 | 8 | 3 |
| 500 | 0 | 0 | 1 | 3 | 4 |

(The 18 is of few strokes: 90 ticks in, little has set out.)

### Tests

133, all passing: 130 before, and three new (what a thing says; what
is asked of a thing; the layout of the tests). The stroke test over
the slider's range replaces the one at 200 ticks. The drawing's page:
twelve, all yes. The three other pages of the new engine open without
error.
