# A streak is the dot's own way: a proposal

**Status: history.** Withdrawn. What is true of the engine now:
`particle-blueprint.md`.

**WITHDRAWN, 25 November. Read section 10 first.** A reader who did
not write it found it bolted on, and I agree. It is kept as the
record of what was proposed and why it fell.

25 November 2026, for Craig. **A proposal. Nothing is built.**
Section 3 was measured outside the engine. The rest is read from the
code and reasoned.

## 1. What is wrong, measured

Craig, looking at the waves go to and fro: "the dots are technically
following the line within the to and fro that's moving, so they
should remain the same shape right? Not stretching" ... "or changing
direction".

The near wave's paint, running on its line:

| | A streak's length |
|---|---|
| The wave at rest | 0.040 |
| The wave going one way | 0.078 |
| The wave going the other way | 0.013 |

## 2. Why

A streak is drawn through where its dot was **on the page**. By then
two motions are already added together: the dot's run along its line,
and its wave's to and fro. The streak cannot tell them apart.

The one rule (4.39) says they are different: the dot was told to
flow; the wave was told to sway. The engine keeps that rule today as
one yes or no on a shape: its dots have a brush, or none. That holds
while a dot is either told or carried. In a tree it is both at once.

## 3. The proposal, in one line

**A dot says how far it has been carried. A streak leaves that out.**

A streak is drawn through where the dot was, less how far it had been
carried then, plus how far it is carried now. So it keeps the shape
its own motion gives it, and rides with its thing.

**Tried outside the engine, on the three waves, at three moments:**

| | At rest | As it is now | With this |
|---|---|---|---|
| Near wave, going one way | 0.0398 | 0.0776 | 0.0398 |
| Near wave, going the other | 0.0398 | 0.0132 | 0.0398 |
| Middle wave, going one way | 0.0237 | 0.0074 | 0.0237 |
| Far wave, going the other | 0.0137 | 0.0046 | 0.0137 |

Length and lean both come back to what they are at rest, in all nine
cases measured.

## 4. What changes, layer by layer

| Layer | Change |
|---|---|
| A dot (`dots.js`) | Two more numbers: how far it has been carried, across and down. Nothing, for a dot nothing carries |
| Where dots are (`held-at.js`) | It already works out how far each thing's motions have carried it, to place its dots. It writes that down for each dot as well |
| A picture (`picture.js`) | Hands the two numbers on, as it hands on every other |
| A page turn (`change-at.js`) | Nothing written for it. Every number a dot says already goes from one end to the other by the dot's own share of the way. These two go the same way |
| The streaks (`strokes.js`) | What it keeps of each past tick is where the dot was **less how far it had been carried**. What it hands on is that, plus how far the dot is carried now. Still two numbers a dot a tick |
| The graphics card | The same, said again: one more sheet for the two numbers; the scene's and the page turn's sums write it; the streaks' sum uses it |
| The drawing (`painter.js`) | Nothing |

## 5. What does not change

- Where any dot is. Which dot is which. What a page turn pairs.
- A dot that nothing carries: its two numbers are nothing, and its
  streak is exactly as today. So the book as it was, before the
  waves moved, is the same to the bit. That is the test.
- How long a streak reaches back (its brush).

## 6. Is it bolted on? The case for and against

**For: it follows three patterns that are already there.**

- *A dot says it.* The brush became a number a dot says, so that the
  streaks need not know what a thing is. This is the same move.
- *Every number goes from one end to the other.* A page turn needs no
  rule of its own for these.
- *The streaks ask one question:* where was this dot at that tick?
  They still ask only that. They hear a fuller answer.

**For: it is the rule, said more exactly.** "Who was told to move"
becomes "how much of where a dot is was it told, and how much was it
carried". A yes or no becomes an amount.

**Against, honestly:**

1. **It only covers being carried sideways.** A thing that turns (the
   boat rocking, a wing) carries its dots round, and "how far across
   and down" is right for that only at one instant. Today such dots
   have no streak at all, by the yes or no. So after this there are
   **two ways of saying one rule**: an amount for motions, a yes or
   no for swings. That is not yet one clean thing.
2. **`slide`, the clouds' carrying, is a third.** It would want to
   say the same two numbers. If it does not, a cloud with paint on a
   line would stretch as the waves do. Nothing in the book has that.
3. **The card pays again.** One more sheet, three sums touched. It is
   mechanical, but it is the cost I keep naming.
4. **I was sure on paper earlier today and wrong.** This one is
   measured, but only outside the engine and only at rest in a page,
   not through a page turn.

## 7. What would make it one clean thing, later

If every way a dot is carried (a motion, a slide, a swing) reported
into "how far it has been carried", then a carried dot would have no
streak by itself, and the yes or no on a shape could go. One rule,
one place. **I would not do that in this step.** I name it so that
this step is seen as the first half of something, not a patch.

## 8. How I would know it is right

Tests first:

- The three waves: a streak's length and lean, moving, are what they
  are at rest.
- A dot nothing carries: its streak is the same to the bit as before.
- The book before the waves moved: every number of every dot the
  same, and the two new ones nothing.
- A child of a thing that moves: its paint's streaks keep their shape.
- Through a page turn, between a page where a thing moves and one
  where it does not: no streak jumps.
- The card and the processor agree.
- Any tick, in any order, the same streaks.

## 9. What I need from Craig

- Is "an amount, not a yes or no" the rule as he means it?
- Is it right to do motions now and leave swings and `slide` on the
  old yes or no, said plainly as unfinished?

## 10. Read cold, and withdrawn (25 November)

Craig: "I would like to check ourselves to make sure that we are
confident about that and making sure that it's not bolted on. No
bolted-on stuff. No patched stuff." A reader who did not write this
was given the page and the code and asked to break it.

**Its verdict: bolted on, as written.** I checked its two main
findings myself and they hold.

| # | What it found | Mine to say |
|---|---|---|
| 1 | **Through a page turn it makes streaks worse than today.** A dot leaving a moving wave: "how far carried", mixed from one end to the other, falls from the wave's whole displacement to nothing as the dot leaves. That fall is the dot's own leaving. The proposal takes it out of the streak anyway. Measured: the streak's tail stands off the dot's real path by 20 to 40 in 100 of its length, and one dot in ten by more than the whole streak | True. I worked the sum through: it takes out the wrong amount, by how much of the way the dot went during the streak, times how far the wave is carried. Section 4's "a page turn needs nothing written for it" is true of the code and false of the result. Mending it would need a rule of its own for travelling dots, which is a patch |
| 2 | **Section 7's clean end cannot be reached.** For a thing that turns, two numbers move a whole past streak sideways; they do not turn it. Its lean is wrong by the swing's angle: about 3 degrees for the boat, about 45 for the gull lifting | True. I had named this as a doubt and still wrote section 7 as where it leads |
| 3 | **Dots told and carried at once exist today, outside any tree.** The maple's three shapes slide along their brush and sway. Section 6 said swinging dots have no streak at all | True. I was wrong |
| 4 | **The card:** a fourth sheet is the most this kind of card promises. And what is kept of a past tick is a plain copy, which cannot subtract: it needs a sum in its place, or a second set of kept sheets, or the name said twice | Read by it, not run. I had called it mechanical |
| 5 | **The measurement proves little.** A place is own place plus carried, so taking the carried off gives the at-rest place by construction. Nine cases are one identity nine times. It never went through the engine's streaks or a page turn | True |
| 6 | **A fault in what was built today:** turning the motion knob left stale streaks, since a picture never said it had been retold. 2,911 of 10,604 streaks differed from a fresh start | True, and mended the same day, test first: a picture now says when it has been retold |

**What held when it tried to break it:** nothing jumps at a tap, at
setting out, or at landing; dots that only come or only go; a dot
nothing carries is the same to the bit; a child's motions include its
parent's.

**What it proposed instead, in its words made plain.** The streak's
real question is: where was this dot then, **with its thing held as
it is now**? So ask with two clocks: the dot's own motion at the past
tick, the carrying at the present tick. A page turn then mixes its
two ends, each carried as now. A swing, a slide and a child all go on
the second clock, turning included, with no new number on a dot and
no new sheet; and the yes or no on a shape could then go. The price:
what is kept of past ticks could no longer be reused from one picture
to the next, so a streak's few places are asked for afresh at each
picture. **That price has not been measured.**

I had thought of the two clocks while writing this page, and set it
aside for its cost without measuring it. That was the wrong way
round.

## 11. What two clocks would cost, measured (25 November)

Craig: "Yes, measure it". Nothing built. What was timed is asking a
page afresh at each place of a streak, in place of once; that is what
two clocks would do. A streak has 3 places when the longest brush is
a tenth of a second, and 6 with the water's three tenths.

**On the graphics card, in the real browser on Craig's machine,** a
full page of 48,000 dots, in thousandths of a second a picture:

| | Asked once (today) | At 3 places | At 6 places |
|---|---|---|---|
| The sea page | 0.25 | 0.47 | 0.76 |
| The valley | 0.20 | 0.44 | 0.82 |
| A page turn | 0.28 | 0.64 | 1.03 |

A picture at 120 a second has 8.3 to spend. So on this machine two
clocks cost about half a thousandth to three quarters more, at the
longest brush the book has.

**On the processor,** the same: 4 asked once; 12 at 3 places; 25 at
6; and a page turn 10, 31 and 61. Far over. The processor is what the
tests run and what `?processor` shows, not what the page draws with.
Tests use few dots, so they would still be quick. The processor's
view of a full page would crawl.

**Not measured:**

- **A phone.** This is a desk machine's card. A phone's may be many
  times slower.
- **What is saved.** Today's streaks keep where every dot was for
  every tick they look back over: the card's largest memory. Two
  clocks would keep none of it, and that code is the most intricate
  in the engine. Not weighed here.
- **Two clocks itself.** Asking afresh at another tick stood in for
  it. The real sum asks each thing with its carrying held: likely the
  same work, not shown.

