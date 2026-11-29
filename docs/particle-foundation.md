# The new engine's foundation: what is right, what is wrong, and the order to mend it

**Status: history.** A reading of the engine on 25 November and the
order to mend it. Done or overtaken. What is true of the engine now:
`particle-blueprint.md`.

**For Craig. Written 25 November, after the engine was moved onto the
graphics card and read cold.** This page is about the new engine only
(`packages/particle-engine`).

Craig: "Is the engine design right?" "is everything fixable?" "great
let's save this plan and knock them out one by one"

---

## 1. What is right

| | Why I think so |
|---|---|
| Everything is worked out from the tick | It is what lets any tick be asked in any order, and what let the graphics card take the work |
| One small contract: a thing that holds dots, asked for its dots at a tick | A scene, a change and the card's sheets all fit it |
| Four owners, each handing the next dots, none reaching back | It came through the move to the card without bending |

---

## 2. Three joints that are wrong, and can be mended

In the order they will be done.

### Fix 1. The same tick is the same strokes, however it was come to

- **What was wrong.** The strokes remembered the last ticks they
  happened to be asked about. What they drew depended on that. Stepped
  to a tick, with nothing remembered, a young dot was a dot, and an
  old dot's way was a curve guessed through three places. Played up to
  the same tick, the young dot had a stroke and the way was the way.
- **What that broke.** Your rule: the same tick is the same picture
  however it was come to.
- **What I first wrote here, and why it was not the mend.** "A dot
  carries how long it has been." That would have told where a young
  dot began. It would not have told the way an old dot came, which
  differed too. The root was the memory, not the dot.
- **The right design.** Which ticks the strokes look back at is fixed
  by the tick asked about, and by nothing else. Any of them not
  remembered is asked for. Remembering is then only so as not to ask
  twice, which is what it always said it was.
- **Size.** Small.
- **You would see.** A stroke the same whether the tick was played up
  to or stepped to. Nothing else changes.

### Fix 2. A stroke's length is told in seconds

- **What is wrong.** A change is told in seconds. A stroke's length is
  told in ticks, and a tick is one picture of whatever screen is
  showing it.
- **Measured.** A stroke of 12 ticks, page 9 at rest: on a screen of
  120 pictures a second, the middle moving stroke is 0.0037 long. On
  one of 60, it is 0.0074: exactly twice.
- **The right design.** Told in seconds, and made ticks by the screen's
  rate, where a change's seconds are.
- **Size.** Small.
- **You would see.** On this machine, nothing, if today's length is
  kept (12 ticks at 120 a second is a tenth of a second). On a slower
  screen, strokes half as long as they are now, which is the length
  you judged.

### Fix 3. Once, and every tick, kept apart

- **What is wrong.** What is worked out once (making a scene, pairing
  dots at a tap) and what is worked out at every tick (where each dot
  is) are mixed in the same functions. To put a layer on the card,
  each thing had to hand over "what it is made of" beside that. So a
  thing is described twice on the processor's side, and three files
  are heavy: `change.js`, `layer.js`, `held.js`.
- **The right design.** A thing is a record of what it is made of. A
  sum at a tick reads only that record, on the processor and on the
  card alike. One description, two workers-out.
- **Size.** Large. How a scene, a change and a top layer are put
  together is written again, on both sides.
- **You would see.** Nothing. Every dot is held against today's, as
  before.

---

## 3. The floor: not designed yet

The engine reads a book written for the older engine. This is where
four lines of the record come unstuck:

| The record | Today |
|---|---|
| Depth is real (4.2) | A dot's depth is carried and read by nobody |
| Hills part for the river (contract B6) | Not done |
| Each thing its own dot count (8.1) | One share for the whole book |
| Which dot is the same dot | Worked out by comparing all a layer says; not said by the book |

It is fixable, and it is a different kind of fix: what the book says
is yours. I will draft it from the record (ledger 2.4 has the
beginnings of the book's own language) and show you before anything is
built.

---

## 4. What is not fixable, only chosen

Every sum is written twice: once for the processor, once for the card.
That is the price of the card. Fix 3 makes it as cheap as it can be.

---

## 5. How each fix is done

A test first. Then the code. Then: the engine's tests, every dot
against the commit before, and every check of the card
(`transition-room/checks.html`). Then the record. Committed when you
say.

## 6. How it went

*(Filled in as each is done.)*

### Fix 1: done, 25 November. Not committed.

- **The test, written first:** the same tick, come to four ways
  (played, stepped straight to, come back to, with ticks passed over),
  gives the same strokes. For strokes of 12, 120 and 500 ticks. It
  failed before, and passes.
- **Taken out:** the curve guessed through three places, and the
  second way of asking that fed it. On the processor and on the card.
- **Held:** 206 tests. No dot is anywhere else (1.27 million looked
  at through four page turns). `checks.html`: six checks, all yes, the
  card's strokes against the processor's among them.
- **What it costs, measured** (processor, page 9 at rest, a picture):

  | | before | after |
  | --- | --- | --- |
  | every tick, stroke of 12 | 1.3 ms | 1.3 ms |
  | every tick, stroke of 500 | 5.6 ms | 3.4 ms |
  | every second tick, stroke of 12 | 1.3 ms | 2.4 ms |
  | stepped far, stroke of 12, once | 4.6 ms | 15 ms |
  | stepped far, stroke of 500, once | 5.9 ms | 73 ms |

  The dearer rows are the price of being right: before, those were
  the cases that drew something else. The card was not timed here: my
  tab is hidden and its timings are not to be trusted.

### Fix 2: done, 25 November. Not committed.

- **The test, written first:** the same stroke, told in seconds, on a
  screen of 60 pictures a second and on one of 120: all the stroke is
  as long (within a fiftieth), and a change is let go the same time
  after its window. It failed before, and passes.
- **What changed.** What is shown is told `stroke`, in seconds, and
  makes it ticks by the book's rate. The strokes themselves still
  count ticks, since they keep by the tick; they must now be told how
  many, and settle none of their own. One number is judged, in one
  place: a tenth of a second (your 12 ticks, on your screen of 120).
- **The slider** on the book's page reads "a stroke, in seconds", 0 to
  4.2. 4.2 is your 500 ticks.
- **Measured again.** Page 9 at rest, the middle moving stroke: 0.0037
  long at 60, and 0.0037 at 120. Half way through a turn, a travelling
  dot's: 0.0403 and 0.0400.
- **Held:** 208 tests. No dot is anywhere else. `checks.html`: all yes.

### Fix 3: done, 25 November. Not committed.

- **The tests, written first** (`test/made.test.mjs`). For a change, a
  shape, what a top layer holds, and a picture: worked out again from
  what the thing says it is made of, and nothing else, every dot is
  the same. The record is read through its listed names, so a sum that
  reached for anything not in the record would be refused. And two
  tests hold that the files that make a layer and a top layer say no
  "moment" at all.
- **What changed.** Each thing now builds its record first, and its
  answer at a tick is worked out from that record:

  | Made once | Worked out at every tick |
  | --- | --- |
  | `layer.js` (466 lines, was 586) | `shape-at.js` (187) |
  | `held.js` (228, was 401) | `held-at.js` (196) |
  | `change.js` (543, was 730) | `change-at.js` (223) |
  | `picture.js`, upper half | `picture.js`, "pictureAt" |

  A wiring test holds that no every-tick file takes from a file that
  makes.
- **Smaller than I said.** I wrote "large: written again on both
  sides". The card needed three lines changed: it already read the
  record. The work was all on the processor's side, where the record
  had been a second description beside the code. Now it is the only
  one.
- **Two things that were said twice are said once.** How wide a
  stream is along its line (the processor asked a function, the card
  read the numbers under it). A change's ease (the change kept one,
  and handed the card another made from it).
- **Held:** 214 tests. No dot is anywhere else (1.27 million looked
  at). `checks.html`: all six yes.
- **Speed, measured** (processor, page 9 at rest): 1.31 ms a picture
  before, 1.35 after. Twice run; the difference is about the size of
  the scatter between runs.
- **Left as it is, and why.** A drawn line (`drawn-line.js`) still
  makes itself and says where it is in one file of 130 lines. The line
  between two things (`line.js`) was already only an every-tick sum.

### The floor: drafted, 25 November. Not built.

`particle-floor.md`. What the book says today, measured; what is wrong
in the design and what is only not made yet; a proposal; six things
that are yours to decide; and the draft checked against the ledger,
with three places it is thin.

### The floor: built, 25 November. Not committed.

Craig, of the draft: "Yes, this shape". What was built, what changed
in the pictures, and what is still open: `particle-floor.md`,
section 9.

