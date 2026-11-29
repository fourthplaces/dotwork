# The shape of the code: where each rule lives

**Status: current.** The agreed shape of the code: the processor's
copy is the specification, the card's the implementation.

26 November 2026, for Craig. **A design of the architecture.** Rows 1
and 2 of section 3 were built the same day (the streak mend).

He asked that the foundation be brought into consideration and a
clear design made before more is built: "The most important part is
how well the code is shaped. What falls out of that is performance."

## 1. The question

Every rule for where a dot is lives twice in the engine: once worked
out by the processor, once by the graphics card. I have named that as
a cost a dozen times and never treated it as a design question. This
page does.

## 2. The facts

Counted on 26 November.

| The same job | Processor | Card |
|---|---|---|
| Where a scene's dots are | 737 lines | 647 |
| A page turn | 552 | 260 |
| The streaks | 438 | 312 |
| **Together** | **1,727** | **1,219** |

The engine is 7,327 lines. So four lines in ten are one of three jobs
written twice.

**What uses the processor's copy when the book is shown:** one thing.
At a tap, a page turn is made from where both pages' dots are at that
tick. Everything else the page shows comes from the card.

**What uses it otherwise:** the tests. About 230 of 294 ask a thing
for its dots, in node, with no screen. And every reader who checked a
design this week did it by changing the processor's copy and
measuring, in minutes.

## 3. The shape. PROPOSED

**The processor's copy is the specification. The card's copy is the
implementation. A check holds the second to the first.**

That is not two copies of one thing. They are two different things,
with two different jobs, and the seam between them is real:

| | The specification (processor) | The implementation (card) |
|---|---|---|
| Its job | To say what is right, plainly | To do it fast |
| Written for | Being read, and being changed | Speed |
| Runs | In node, with no screen | On the graphics card |
| Decides | Every rule | Nothing |
| Held by | Tests, written first | Checks against the specification, layer by layer, by one command |

Five rules follow.

1. **Every rule is decided in the specification, once.** Which motion
   is a dot's own and which carries it; what a dot is named; how long
   it has been. Said plainly, with a test.
2. **The card decides nothing.** It reproduces the specification's
   numbers. A rule that exists only on the card is a fault.
3. **The specification is never written for speed.** No memory of
   earlier ticks, no shortcuts. It may be slow. Nothing the reader
   sees waits on it but a tap.
4. **What the card needs for its own reasons is said as that.** It
   counts to seven digits, so it is told its clocks already wrapped.
   Those are the implementation's concerns, named as such, and they
   never change an answer.
5. **The check is as strict as the tests** and is run by one command.

## 4. Where today's code breaks that shape

This is the part that matters. The split is already there; it was
agreed on 24 November ("the processor's working-out stays ... as the
one that is right"). But the code does not keep to it.

| # | Where | What is wrong |
|---|---|---|
| 1 | **The processor's streaks** (`strokes.js`, 438 lines then; 127 since the mend) | Written for speed. It remembers earlier ticks, carries that from a page to a turn to the next page, and has four rules for when to trust it. That was right when the processor drew the page. It no longer does. The specification of a streak should be a few lines |
| 2 | **The card's streaks** (`card-strokes.js`, 312 lines then; 95 since) | The same remembering, again, on the card |
| 3 | **The processor's pictures** | Smaller things of the same kind: answers kept for a tick, places kept for what stands still, sums laid out row by row "five times" faster |
| 4 | **Rules said twice, as rules.** Naming a dot in a page turn; how long it has been (added yesterday) | Each is a list of cases written out in both places. The card should not be deciding cases; it is, because that is how the turn was first built there |
| 5 | **The check is a page**, run by its own command | Not by `npm test`. It is run less than the tests are |

Rows 1 and 2 are 750 lines between them, and they are the most
intricate code in the engine: the part where reviewers have found the
most faults.

## 5. What it means for the streak mend

Under this shape the mend is not "thread a second clock through both
copies". It is:

- **In the specification:** a streak is its dot's own way, with all
  that carries it held as now. Each thing is asked where a dot was at
  a moment, with its carrying held. The streak layer asks at each of
  a streak's places and keeps nothing. A few dozen lines, in place of
  438. Slow, and that is allowed (rule 3).
- **In the implementation:** the card gives each dot's way, however
  is fastest, to the specification's numbers.
- **What a reader found as a cost stops being one.** "The processor
  would take 25 to 61 thousandths of a second a picture" was a count
  against the mend. Under rule 3 it is not: nothing waits on it.

So the mend deletes rows 1 and 2 of section 4. That is the shape
being put right, and the streaks coming out right is what falls out
of it.

## 6. What I considered and did not choose

| | For | Against |
|---|---|---|
| **One source, from which both are made.** Each sum written once in a small form, turned into processor code and card code | Each sum truly once | A piece of machinery in the middle that every sum must pass through, and that must itself be right. The code a person reads is no longer the code that runs. Looked at on 24 November and set aside for the same reason |
| **The card only.** No processor copy; tests run on the card; a tap reads the card back | One copy, and the smallest engine | The tests would need a browser and a graphics card. "The engine can be tested with no screen" was agreed, and it is why three readers could try a design in minutes this week |
| **As it is, held more strictly** | Nothing to do | It leaves rows 1 to 4 of section 4 standing |

The first is the one I am least sure about rejecting. If the cases in
row 4 of section 4 cannot be got out of the card's code cleanly, it
is the option to come back to.

## 7. How it is judged

By the rule (`README.md` of the engine): the formula, then the shape,
then performance.

- **The formula:** untouched. This is about where its lines are
  written down, not what they say.
- **The shape:** one place where each rule is decided. A real seam
  between saying what is right and doing it fast. About 750 lines of
  remembering deleted, and the specification made plainer.
- **Performance:** the card is free to be as fast as it can, since it
  no longer has to mirror how the processor does a thing. A trial of
  the card's half of the streak mend has been run on copies: section
  9.

## 8. What is not settled

- **Row 4 of section 4.** I do not yet know how the card can be kept
  from deciding cases in a page turn. It may be that the processor
  works the cases out once, when a turn is made, and hands the card
  numbers. Not designed.
- **The tap** still waits on the specification: 27 to 30 thousandths
  of a second today. Rule 3 says the specification may be slow. That
  is one place where slow would be felt.
- **The card trial** has reported: section 9.

## 9. The card trial, read by this page's rules (26 November)

The trial is in `particle-two-clocks.md`, section 15. Read here only
for what it says about the shape.

- **It fits the shape.** The specification of a streak came out as 37
  lines that keep nothing. The card reproduced its numbers to a
  millionth of the page. No rule ended up only on the card.
- **It deleted more than it added,** before the two largest deletions
  are counted: 319 lines in, 337 out, with 438 more to go.
- **It sharpened rule 1.** The trial's first try answered two
  questions through one door, and the specification's own code bent
  to fit. The answer is two doors: a thing is asked for its dots, or
  for its dots' ways. Each rule once also means each question once.
- **It shows where the next tangle is.** The page turn's file on the
  card becomes the most intricate there. That is row 4 of section 4,
  not a fault of the mend, and it is the same thing found on the
  processor's side (`particle-two-clocks.md`, 14): the page turn is a
  list of cases. It needs its own design.

