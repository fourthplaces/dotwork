# Where the engine is papered over, and the plan to mend it

**Status: history.** A plan of 25 November for mending the engine;
most of it was built. What is true of the engine now: `particle-
blueprint.md`.

25 November. By Claude, for Craig to judge. **Nothing here is built.**

Craig: "I want to make sure that the architecture holds, that
everything is nice and clean and sharp ... that nothing is bolted on.
I think it's papered over." He is right, in places. The three
cleanings were about names. This is about structure.

Checked against the ledger in section 7.

---

## 1. What is sound

- The four owners, and what passes between them (ledger 2.1).
- A change settled once at the tap, then worked out from the tick
  alone (2.8).
- The same tick gives the same strokes however it was come to.
- The book is plain data, with every word in one list.

None of the below moves these.

---

## 2. The three that are structure

### A. The card is the default, and nothing holds it without my hand

**What is so.** The book's page is worked out on the graphics card.
The processor is "the one that is right". The card is held against it
by six pages that I open in a hidden tab. The 221 tests cannot run the
card. A sum changed on one side and not the other passes every test.

**Measured today.** The browser already on this machine runs all six
pages with no window, by one command, in 62 seconds: "all 6 yes".
Nothing was downloaded.

**The mend.** One command beside the tests: it serves the pages, runs
each with no window, reads what each says, and fails if any says no.

**Size.** Small. **You would see:** nothing.

**Its limit, said now.** It is this machine's graphics card. Another
card may round differently. That is still unheld.

**Why first.** B and C both change what the card is given. This is
what will say whether they broke it.

### B. The record is not data

**What is so.** Fix 3 says each thing has one record, and the
processor and the card both work from it. But the record holds
functions.

**Measured.** The book has 245 holdings and 400,220 places. Every one
of the 245 records has between six and ten functions in it:

| In the record | What it is | How many records |
|---|---|---|
| where a dot was painted, across and down | a function of the dot | 123 |
| which way the brush went; its own share of a turn | functions | 123 |
| a dot's nudge in depth; its share of a bulge | functions | 245 |
| the colour of any spot | a function | 245 |
| where a drawn line is; the place on it nearest a point | functions | 122 |
| how long a line is along a spot's way | a function that measures on first asking, at a tick | 81 |
| where a round begins again | a function | 2 |

The card calls each once and copies the answers into rows. So the
description is code, and only the processor reads it as it is.

**The mend.** A record is numbers and names: rows of numbers, and
small plain things. Each function above becomes a row, worked out
when the scene is made. Lines are measured then too (ledger 2.10:
"preparing, once, before the first page").

```
a shape that stays, as data:
  sum: 'stays'
  across[], down[], lie[], ownTurn[], nudge[], thick[], colour[]   one number a dot
  slide, stretch, runs, slides, swings[], carries[]                as today

where a spot is, at a moment:
  read the rows; no function is called
on the card:
  the same rows, handed over as they are
```

**The test, written first.** A record is copied by the machine's own
way of copying data, which refuses a function. Worked out again from
the copy, every dot is the same. Today that test cannot even be
written: the copy fails.

**What it buys.** Fix 3 becomes true. The card's own copying code
goes. An editor could read a record. A sum's inputs are the same rows
on both sides, so a test can say so.

**Size.** Medium. `painted.js`, `shape-at.js`, `held.js`,
`held-at.js`, and the half of `card-scene.js` that copies.

**You would see:** nothing. Held dot for dot against the book as it
was.

**A risk, said now.** Rows on the card are kept to seven digits; the
processor works to sixteen. To keep every dot exactly where it is, the
processor's rows stay at sixteen and the card rounds on the way in, as
it does now.

**Measured since, before any of B is built** (a trial away from the
engine's files):

- **A record does not copy as data today.** The machine's own copying
  refuses it at the first function it meets.
- **I had the rows wrong.** The functions are defined over every dot
  of a painting: 8.4 million numbers for the book, 68 megabytes. But a
  scene holds only some of those dots, its places: 400,220 at a full
  page. So a row is **one number a place**, about 26 megabytes for the
  whole book at a full page, and a quarter of that on a small screen.
- **Two shapes need a row a dot, for a reason.** The galaxy's two
  arms take their places again by chance at each round, from any of
  about 6,700 dots each. Nothing else in the book does.
- **Measuring every line when a scene is made** costs 738 thousandths
  of a second for the whole book, 107 for the slowest page.
- **The card already does all of this.** It cannot call a function,
  so when a scene is made it measures every line and copies every
  number into rows. So B is not a new design. It is: the rows the
  card builds are the record, and the processor reads them too.

### C. The floor stops at the door

**What is so.** The book says entities, forms and scenes. `said.js`
reads that and then flattens each entity in a scene into one flat
thing: its painting, its motion, and where it is. That is the old
layer. Everything below still makes a shape afresh for every scene it
is in.

**Measured.** Across its twelve pages the book places an entity 123
times, in 39 different forms. So a form is made about three times
over. Counted as shapes: 73 different ones, made 245 times. And each
time, where it stands is worked into its insides: its size, its
middle and its depth are in the record of "where a place is".

**What your contracts say.** B1: "A thing has a frame: where, which
way, how big, how deep." B3: "Inside a thing, nothing depends on where
the thing is or how big it is shown." Today the inside does depend on
it.

**The mend.** Two things, kept apart:

- **A form**, made once for the book: its places, in its entity's own
  measure. Nothing in it knows a scene.
- **A frame**, said by a scene: where, which way, how big, how deep.
  It is applied when a point is asked for.

So an entity on six pages is one form and six frames. Sameness is no
longer a comparing of names: it is the same form.

**What it buys.** It is where the six waiting words have a home.
Moving within a page is a frame changing over time. An entity that
turns is one form becoming another. Its own dot count is the form's.
Paint handed on is between two forms.

**Size.** Large. How a shape is made, how a point is placed, the
card's sum for placing.

**You would see:** nothing, if it is done right.

**Two things that stand in the way, and are yours.** A tilted entity
is drawn as the old camera would see it from the page's middle, so
its inside depends on where it stands. And paint runs slower the
farther back its layer. Both were carried over from the old scene
file (`particle-clean.md`, section 9). Each makes the inside lean on
the frame. I would need your word on each before C.

---

## 3. The four that are features, to design with you

Not tidying. Each wants a design you judge.

| | What is so | Where it would live after C |
|---|---|---|
| Six words that wait | The book may say them; nothing is done | Each in a frame, a form, or a change |
| Painting order | One whole entity before another. Your contract says "where the other's paint is". In a change the order is not defined | A rule of the painter, by depth and place |
| Depth seen | Two sliders with the old camera's numbers, and no camera | Decided with the tilted view, or taken out |
| Two lifetimes | In a run of quick taps the card lets old changes go; the processor keeps every one | One rule for how far back a show may be stepped |

---

## 4. The order

1. **A**: the card's checks by one command.
2. **B**: the record as data.
3. **C**: form and frame. After your word on the two things in its
   way.

Each the way the fixes were done: a test first, then the code, then
the engine's tests, the book as it was, the card's checks, the
record. Committed when you say.

**After each, a reader who did not do the work reads it cold.** Twice
now a pass of mine was right in the code and wrong around it.

---

## 5. What I would not do

- Not B and C together. B is held dot for dot; C changes how a point
  is placed and wants B's rows under it.
- Not the four features inside these. They change what you see.
- Not another pass over names.

---

## 6. What this plan cannot promise

- That there is no paper I have not seen. I found these by doing the
  work; a cold reader asked about structure, not names, may find
  more. I would ask one before B, not after.
- That C leaves every dot where it is. Placing a point by a frame
  does the sums in another order. It may differ in the last digit. If
  it does, I will say so and show how much, and not hide it in a
  looser test.

---

## 7. Checked against the ledger

| Ledger | What it says | Here |
|---|---|---|
| 2.1 | Four owners; each hands the next plain facts | Kept. B makes "plain facts" true of a record |
| 2.2 | "Pure with memoization." "No hidden state within functions" | B: a line measured at a tick, kept inside a record, is hidden state. It goes |
| 2.3 | Scenes and entities are the same abstraction: frames | C |
| 2.8 | The same moment is the same picture however it was come to | Kept |
| 2.10 | Preparing once, before the first page | B: lines are measured then |
| 2.47 to 2.49 | The card works out where dots are, in passes | Kept. A holds it |
| 3.2, 3.3 | An entity keeps its paint; has pictures of itself | C: one form, many frames |
| 3.5 to 3.7 | Faces either way; seen from many sides; moves smoothly | C gives them a home. Not built here |
| 8.1 | Each thing its own dot count | C: the form's |
| 10.3 | "No more guessing." Measure first | Sections 2A, 2B, 2C each open with what was measured |
| 10.4 | "Nothing bolted on" | Section 3 names what is |
| 10.5 | Tests before code | Section 4 |
| 10.7 | "You cannot incrementally build this confidently without taking into consideration the whole" | This page is the whole. **But it is three steps, not one.** I think that is right here, because each is held against the book as it was before the next begins. Say if you would have it otherwise |
| 11.3 | "APIs fit for something like a visual editor" | B: a record an editor can read |
| contracts B1, B3 | A frame; inside does not depend on it | C |

---

## 8. How it went

### A: done, 25 November. Committed.

Craig, of the plan: "Yes, start with A".

- **The command.** From `packages/particle-engine`: `npm run checks`.
  It serves the pages on a port of its own, opens each of the six in
  the browser already on the machine, with no window, reads what each
  says of itself, and ends badly if any did not say yes. 36 seconds.
  Nothing was downloaded.
- **The list of checks and the rule for judging one are said once**
  (`playground/demos/transition-room/checks.mjs`), for the page that runs
  them all and for the command.
- **The test, written first:** the rule. A check has said yes only if
  every line did and it looked at something.

**Proved to bite, two ways.**

- Made-up pages: one that says "9 of 10 yes", one still working, and
  one that is not there, are each a NO. One that says "all 3 yes" is a
  yes.
- One of the card's sums broken on purpose by one part in a thousand
  (where a place is, across): four of the six checks said NO. The 223
  unit tests cannot run that sum at all. Then it was put back, and the
  command says "all 6 yes" again.

**Not proved, said plainly.** That the command ends with a bad number
when a check says no: I read that in its last lines and did not run
it to see. Its good end, I ran: 0.

**Its limits.**

- This machine's graphics card only.
- It needs a browser on the machine. Told none is there, it says so
  and where to say one is.
- It is its own command, not part of `npm test`: it takes half a
  minute and a browser, and the tests take neither.

### B: done, 25 November. Committed.

Craig: "go".

- **The tests, written first.** No holding of the book has anything
  in it that must be run. And a holding copied by the machine's own
  way of copying data, which refuses a function, gives every point of
  the page where it was. Both failed before, and pass.
- **What a record is now.** Numbers and names. A shape's record holds
  its painting's own rows by reference (where each dot is, which way
  the brush went, which colour) and a few numbers. What a dot comes to
  is a formula over those, written once (`shape-at.js`), and used by
  the processor and by the card's copying alike. A holding's record
  holds its shape's record, its places, its colours, and every line
  measured when the scene is made.
- **Not what the plan said.** The plan said "each function becomes a
  row". That would have copied numbers the painting already holds.
  This keeps the painting's rows and adds none. No extra memory; the
  same arithmetic to the last digit.
- **The sums are a named list** a record points into. The book uses
  three. Another may be added under its own name. The top layer's own
  tests make shapes by hand, as functions; they are data now, each
  worked out by a sum of its own.
- **Held.** 225 tests. The book as it was, dot for dot. The card's
  checks: all 6 yes.

**The new command earned its keep at once.** Part-way through, every
unit test passed and four of the card's six checks did not finish: the
card asked for the length of lines no place runs. The tests could not
see it. `npm run checks` did.

**What B does not deliver, said plainly.**

- "The card's own copying code goes": no. The card still builds its
  own rows of seven-digit numbers, one a place. It now builds them
  from the same formulas as the processor; it does not read the same
  rows.
- A picture's record still holds its top layer and two functions; a
  change's ease may be a function. Neither is data yet.
- A record copies as data. It cannot be written out as text: it holds
  rows of numbers and a map.

---

## 9. The cold reader on structure (25 November)

A reader who had not seen this work judged the structure, with the
plan in hand. It read every file. **Its judgment: the spine holds; the
diagnosis is right that B and C are real, incomplete, and wrong about
what stands in C's way.** I checked its two sharpest claims by
running them. Both are so.

### Where the plan was wrong

**C's two obstacles are not the real ones.** I named the tilt and
paint running slower with depth. Both fit in a frame. The real ones:

| | What is so |
|---|---|
| Most entities have no measure of their own | 30 of the book's 32 say no size of their own. Every length inside them (a nudge, a stroke's slide, a swing's lag) is then in the page's measure. Shown at a second size, their insides change |
| Lines are measured after placing | How long a line is depends on where and which way its entity stands. So a form's lengths are not the form's |
| A slide is built inside | A thing sliding whole is a frame moving. It is built as each dot moving, with a wrap as wide as the scene |
| Facing left goes through the tilt | Turned half way round and seen from the page's middle. As a mirror in a frame it would differ by about a thousandth of the page |
| The floor cannot say it | An entity stands once in a scene. Five leaves and three hills are separate entities, each with a copy of a form |

**The book cannot hold C.** Of 64 holdings on more than one page, 59
are already the same inside to nine digits. The book has no tilted
thing at two places, no thing without its own size at two sizes. So
"held against the book as it was" would pass a C that is wrong for
exactly the cases C is for.

### What the plan missed, and I have checked

| | What is so |
|---|---|
| **A tap after stepping back sets out from the wrong thing** | Run: taps at ticks 100, 150, 200; step back to 120, where a change is showing; tap. The new turn sets out from page 1 at rest, not from that change. **A bug today** |
| **Every change in a run of quick taps is kept** | Run: after 8 quick taps, 8 changes still held, with 2 turns kept. What was tapped has three owners: the show, each change, the card |
| **A row's place in the list is three things at once** | Which dot it is, when it is painted, and which chance it takes. So a travelling dot is painted at its old rank all the way and jumps to its new one after; and a turn's chance depends on how many dots the screen has |
| **On the card, a scene is made in the middle of a change** | "Every scene made before the first is shown" warms the processor only. The card, which is the default, makes a scene at the first tap to its page |
| **The card has limits the processor has not** | Four swings, 65,535 dots to take a chance among, 32 places. A book the processor accepts stops on the card when a page is first shown |
| **Depth is structure, and is C's question** | Three partial cameras and no whole one: upright things are not projected, tilted things are projected inside the form, the painter shrinks by the same number |

### Two of my "features" are structure

Painting order, and the two lifetimes of a change. Filed wrongly.

### What changes in the plan

1. **Before C, a test and no code:** for each entity and form on two
   pages, where a spot is inside, in its own measure, is the same.
   Then four made-up books for the cases the book does not have. C
   becomes a list of named, failing cases before any code moves.
2. **Before either, two small things:** the tap after stepping back,
   with one rule for how far back a show may be stepped; and warming
   the card as well as the processor.
3. **C needs your word on more than I said.** What an entity's own
   size is when it says none. Whether there is a camera, and who owns
   it. Whether a form may be shared between entities.
4. **The order A, B, C stands.**

### The two small mends: done, 25 November. Committed.

Craig: "Yes, commit, mend it". B is committed (3fb97e0).

**The tap after stepping back.**

- The test, written first: tapped at 100, 150 and 200; stepped back
  to 120, where a change is showing; tapped. The new turn must set out
  from that change, and say the page that was shown. It failed, and
  passes.
- The cause: a tap let go of the later turns first, and then asked
  what was showing. What was showing before the turns kept is known
  only through the earliest of them. So it is asked first.
- **Not changed:** how far back a show may be stepped, and that every
  change in a run of quick taps is kept. That rule is yours.

**The card, warmed before the first page.**

- Whoever else works a picture's dots out is handed each picture as
  it is made. The book's page hands them to the card.
- The test, written first: each picture is handed on, after it is
  made.
- **Not measured.** I could not time a first tap fairly in a hidden
  tab. By reading: the card makes a scene once, and keeps it.

**Held.** 226 tests. The card's checks: all 6 yes. The book's page
comes up.

### C's cases, written as tests: done, 25 November. Committed.

Craig: "Yes, commit, go on". The two mends are committed (4e1389d).

**No engine code was changed.** `test/form.test.mjs` says what C must
come to: one form of one entity, in two scenes, is the same inside;
only its frame differs. Nine tests. Each that does not hold today is
marked "todo": it is run, what it finds is said, and it does not stop
the others. When C is built the marks come off.

| The case | Today | How far off, in shares of its size |
|---|---|---|
| An upright entity, moved and set farther back | holds | |
| An entity with a size of its own, at two sizes | holds | |
| An entity that says no size of its own, at two sizes | does not | 0.47 |
| A tilted entity, at two places | does not | 0.11 |
| An entity that lies back, at two slopes | does not | 1.0 |
| An entity that slides, at two sizes | does not | 0.022 |
| An entity facing left is its own mirror | does not | 0.030 |
| Paint on a line runs as far, in shares of its entity, at any size | does not | its speed is 0.5 at one size and 0.2 at another |
| In the book, a form on two pages | does not | one case only: the gull, pages 4 and 7, by which way she faces |

**What this shows.** The book is all but there: one form in it
differs, and that by facing. The made-up cases are where C is. Five
of them fail, each by a measured amount, each for a reason in section
9.

**Held.** 235 tests: 228 pass, none fail, 7 are marked todo. The
card's checks were not run: nothing of the engine changed.

### C, the first step: an entity's own size. Done, 25 November. Committed.

Craig, of the three things that stood before C: "Yes, both" (ledger
10.27). C's tests are committed (5c9b843).

- **The rule.** An entity that says no size of its own is itself at
  the size its book first shows it at. Every length inside it is
  written for there. (`said.js` settles it as the scenes are read;
  `painted.js` goes by it.)
- **The tests, changed first.** Each case's two scenes are in one
  book, since the rule is a book's. Two cases had their mark taken
  off, and failed; they pass now.
- **One test of mine was too weak, and is mended.** The slide's case
  passed once this was built, though sliding is not yet a frame
  moving. It looked only at where a spot is, and not a little along
  its slide. It looks there now, and fails by 0.47, as it should.

| The case | Now |
|---|---|
| An upright entity, moved and set farther back | holds |
| An entity with a size of its own, at two sizes | holds |
| An entity that says no size of its own, at two sizes | **holds** |
| Paint on a line runs as far at any size | **holds** |
| A tilted entity, at two places | marked: 0.11 |
| An entity that lies back, at two slopes | marked: 1.0 |
| An entity that slides, at two sizes | marked: 0.47 |
| An entity facing left is its own mirror | marked: 0.030 |
| In the book, a form on two pages | marked: the gull, by facing |

**Held.** 235 tests: 230 pass, none fail, 5 marked. The book as it
was, dot for dot: no entity of the book is shown at a second size
without a size of its own. The card's checks: all 6 yes.

**What of C is left, in the order I would take it.**

1. **Which way it faces, as a mirror in its frame.** Small. It moves
   the gull by about three hundredths of her size on the pages she
   faces left.
2. **No camera: a tilted entity turned in its frame and drawn flat.**
   It changes how the galaxy looks. You have not seen it.
3. **Lying back, as its frame's.**
4. **Sliding, as its frame moving.**
5. **A form made once for the book, and shared.** This is the one
   that changes the book's file and where the engine keeps things.
   The four above are what make it possible.

Each changes what a point comes to, so each is held against the book
as it was, and where the book moves I will say by how much.

### C, the second step: which way it faces is its frame's. Done, 25 November. Committed.

Craig: "Yes, commit, go on". The first step is committed (eb9aa04).

- **What was so.** An entity facing left was turned half way round
  about its own upright, through the same sum that tilts a thing and
  sees it from the page's middle. So its inside depended on where it
  stood, a little.
- **Now.** Facing left, an entity is the same inside, to the last
  digit. Its frame says it is set down as its own mirror: across is
  the other way round, about where it stands. On the processor and on
  the card.
- **The tests, changed first.** The case is unmarked, and says more
  than it did: the same inside exactly, and each point held is the
  other's across the entity's own place.

**This step meant to move dots, and did. How far:**

| | The most a dot of the gull moved on the page | In depth |
|---|---|---|
| Page 3 (she climbs, facing left) | 1.3 thousandths of the page | 0.013 |
| Page 4 (she skims, facing left) | 1.2 thousandths | 0.015 |
| Page 7 (facing right) | nothing | nothing |

On a screen 1,400 dots wide that is under one dot. Nothing else in
the book moved: I listed every entity on every page whose dots
changed, and it is the gull on pages 3 and 4 and no other.

**The record of the book as it was is taken afresh**, as it must be
at a step that means to move a dot. It now holds every entity on
every page exactly (123), where it had held 92 and let 11 be dealt
afresh.

**Held.** 235 tests: 231 pass, none fail, 4 marked. The card's
checks: all 6 yes.

**I cannot judge the look.** By the numbers it is under a dot.

### C, the third step: no camera. Built, 25 November. Committed with the step after it, which answers the two things that say no.

Craig: "Yes, commit, build it". The second step is committed (46a7d0c).

- **What was so.** A tilted entity was turned inside its own record,
  and then drawn in or out as a camera 4.2 away would see it from the
  page's middle. So its inside depended on where it stood.
- **Now.** Inside, an entity is as it was painted, flat, with its
  bulge as its thickness. Its frame says which way it is turned, and
  turns it. Nothing is drawn in or out by how far off it is. On the
  processor and on the card. The sum with the camera in it is gone
  from both.
- **The tests, changed first.** The tilted case is unmarked and holds.
  The old test that a tilted dot is "drawn in by 1 in 1 + 1/4.2" now
  says the opposite: it is across exactly where its entity stands.

**What moved, measured.** Page 11 only: the galaxy and its far part.

| | The most a dot moved | On the average |
|---|---|---|
| The galaxy (1,003 dots looked at) | 0.43 of the page | 0.052 |
| Its far part (66 dots) | 0.071 | 0.021 |

The large ones are paint on its lines: a line is measured in the
disc's own plane now, where it was measured as the camera saw it, so
paint is elsewhere along it at a given moment.

**Two stills** of page 11, before and after, are in the scratchpad
for Craig. I cannot judge them.

**Two things say no, and neither is loosened.**

1. **The book as it was.** As it should: this step meant to move the
   galaxy. The record is not taken afresh until Craig has seen it.
2. **The card's check of a scene, at an hour in.** At every other
   tick the card is the processor's to 7 millionths of the page. At
   an hour, how much of a dot is here is off by 1.1 thousandths,
   against a bar of 1. It was 0.9 before. That is the known drift of
   running paint over hours (section 9), which this step did not
   cause and did push over the bar. **The drift must now be mended at
   its root**; I will not widen the bar.

**Left as it was, and it is the camera too.** Paint runs slower the
farther back its layer, by the same 4.2. Taking that out would change
how fast paint runs on every page. Not done; it is yours to say.

### The galaxy kept; and the drift of running paint, mended at its root. 25 November. Committed.

Craig, of the galaxy with no camera, and after asking whether it and
blur were the same thing (they are not): "let's move on". Taken as:
keep it. And, of the drift: "whatever is the clean fix that integrates
well with the engine. No patching or papering over."

**The record of the book is taken afresh**, the galaxy having moved as
meant.

**The drift.**

- **What was so.** The card was told how far paint had run along a
  line as one number, counted from the first moment. It counts to
  seven digits. So the fine part was lost as hours went by.
- **Measured before, by a check made to look further:** a day in, 12
  of the check's 13 lines said no. Paint was up to three whole pages
  from where the processor has it, and rows held the wrong dot.
- **The mend.** The processor already knows which round each running
  place is in and how far into it, at any moment, to sixteen digits.
  That is now one sum, said once (`held-at.js`, "standsOf"). What is
  held at a moment goes by it. And every 64 seconds it tells the card
  where each running place stands; the card carries on from there.
- **Why this and not another.** It adds no second way of working the
  same thing out: the card is handed the processor's own answer. It
  depends on the moment and on nothing else, so the same moment is
  the same picture in whatever order moments are asked. And the
  processor's own answers did not change by a digit: its tests and
  the record of the book hold.
- **Measured after.** A day in, on every page: the most a place is
  off is 1.2 millionths of the page; no name wrong.

**Held.** 235 tests: 232 pass, none fail, 3 marked for the rest of
C. The card's checks: all 6 yes, and the scene check now looks ten
hours and a day in.

**So the two things that said no are answered:** the record, by
Craig's word on the galaxy; the card at an hour in, at its root.


### C, the fourth step: lying back is its frame's. Done, 25 November. Committed.

**What was so.** An entity that lies back (ground, a river, a meadow)
had its slope worked into every place inside it. So the same form was
a different thing inside in each scene that laid it differently, and
"placing" carried the scene's depth.

**What is so now.**

- Inside, it is flat, as it was painted (`shape-at.js`, "placedBy").
  "placing" no longer says depth or lying: size, wide, tall, own,
  swell, bulge.
- Its frame says whether it lies back: how far its top is, its
  bottom, and how tall it is (`scene.js`). What is held at a moment
  lays it back, then turns it, then sets it down (`held-at.js`,
  "stood"). The card says the same in its "written".
- The slope itself is one sum, `backAt`, asked by the scene (for what
  stands on it) and by the frame.

**One thing decided before touching it.** A line drawn on a thing
that lies back is measured as it lies: through the frame's "stood"
(`held.js`, "arcsOf"). Measured flat, the river's line would be about
a third as long, and its paint would run about three times faster
than Craig judged. A test holds it: laid back more steeply, the same
paint takes longer to run its line.

**Tests first.** The lying case was marked for C and said no (off by
1.0); now it says yes, unmarked. The test of what a frame says, and
the list of what the top layer hands on, gained "lies".

**Measured against the last commit**, every row of every entity on
every page, at three ticks: 660 of 735 the same to the bit. The other
75 are the things that lie back: nothing across or down moved; depth
moved by at most 2.4 parts in ten million of the page (rounding: the
slope is now added after the place is divided by its size). The
record of the book was taken afresh for that.

**Held.** 236 tests: 234 pass, none fail, 2 marked for the rest of
C. The card's checks: all 6 yes.

**Left of C:** sliding as its frame moving; a form made once for the
book and shared; then the rule for what is drawn out.

### C, the fifth step: sliding is its frame's. Done, 25 November. Committed.

**What was so.** A sliding entity (the clouds) slid inside itself:
each dot was put on a line as long as the stretch and run along it
like paint. The stretch is the scene's, so the same form was a
different thing inside at each size and in each scene.

**What is so now.**

- Inside, it is still. The sum for what stays no longer knows of
  sliding, here or on the card.
- Its frame says the slide: how fast, and over what stretch
  (`scene.js`). What is held at a moment carries each place sideways
  by it, last of all: after laying back, turning and setting down
  (`held-at.js`, "carried").
- The stretch goes round. A place that has gone round holds another
  dot (its round is one more), which comes in at one side and leaves
  at the other. This is as it was: names, and how much of a dot is
  here, are the same to the bit.

**One rule decided before building.** A place goes round by its
home: where it stood at the first moment. Not by where it is now. A
dot that sways with the brush or a swing would otherwise cross the
join to and fro, a new dot each time.

**On the card.** Each row is told its home. The frame's carrying is
counted on the processor, where a long time loses nothing, and told
as the part of a stretch and the whole ones. So it needs no telling
again as hours go by. A sliding entity no longer goes through the
running-paint sum at all.

**Two things differ where the book has no case.** A sliding entity
that faces left now slides the way it is told (before, mirroring
turned its slide round too). Paint on a drawn line of a sliding
entity is now carried with it (before, only what no arrow reached
slid, and the stream stayed behind).

**Still carried over:** a far thing is carried slower by its
distance, as its paint runs slower (`painted.js`, "slowedAt"). The
last trace of the camera. Whether to keep it is Craig's.

**Tests first.** The sliding case marked for C said no; now yes,
unmarked. The old test of sliding inside is replaced by one of what
is held: where it begins, carried a while, round the join as another
dot, once round.

**Measured against the last commit**, every row, every page, three
ticks: 729 of 735 the same to the bit. The other 6 are the clouds on
pages 9 and 10: at most 2.4 parts in ten million of the page
(rounding). The record of the book was taken afresh for that.

**Held.** 236 tests: 235 pass, none fail, 1 marked for the rest of
C. The card's checks: all 6 yes; the scene check looks a day in.

**Left of C:** a form made once for the book and shared; then the
rule for what is drawn out.

### C, the sixth step: a form made once for the book. Done, 25 November. Committed.

**Measured before building.** For every shape of a form on more than
one page (172 pairs), which words of its record differ between pages.
After the five steps before, only these: its size, width, height and
share of its own size, the places its swings turn about, and how much
room its paint takes. All of them in five forms: the gull's and the
boat's, which are shown at more than one size. The numbers differed;
the inside they came to did not. And one thing more leaned on the
scene without showing in the book: paint runs slower by its entity's
depth.

**What is so now.**

- **A form is written once**, at the size its entity is itself at
  (`painted.js`). It reads nothing of where the entity stands, how
  big it is shown, how deep, or which way.
- **The book keeps them** (`scene.js`, "formsOf"; `book.js` makes one
  for the book). A scene asks for an entity's form and gives it a
  frame. On two pages a form's shapes are made of the very same
  record: not one like it.
- **The frame says two things more.** How much room the form's paint
  takes at the size shown here (worked into the shape's "space" for
  the scene). And "slowed": how much slower what runs in it runs, for
  how far back it is. A holding's paint runs as fast as its form
  says, and slower by its frame (`held.js`).
- **"own" is gone.** Every sum carried "what share of its own size it
  is shown at" and multiplied lengths by it. A form is always at its
  own size, so the word is gone from the processor's sums, the card's
  sums, and the record.

**The test.** The last case marked for C asked that a form on two
pages be the same inside. It had come to pass already, by the steps
before. It now asks for more, and said no until this was built: the
very same record on both pages.

**Measured against the last commit:** 735 of 735 rows the same to the
bit, at three ticks on every page. The record of the book was not
taken afresh.

**What I said and was wrong about.** That this step changes the
book's file. It does not. The file already says an entity's forms
once and how each scene places it.

**What is still made for each scene.** Which places a holding takes
(its spots, by its own chance), their colours, and how long each line
is as it lies. And on the card, a holding's rows. Those are the
holding's, not the form's.

**Held.** 236 tests, all pass, none marked. The card's checks: all 6
yes.

**C is done:** own size; facing as a mirror; no camera; lying back;
sliding; a form made once. **Left:** the rule for what is drawn out
(ledger 4.9, 4.24), which the frame now makes possible. And Craig's
to say: whether far paint still runs slower.

### The places that did not quite fit, mended. 25 November. Not committed.

Asked whether everything fits, I named two places that did not, and
some combinations no test held. Craig: "let's go with fixes that are
clean".

**1. The camera's last trace.** The older engine drew far things in
and ran their paint slower by depth. The camera went at the third
step of C; the slowing was carried on, last in the frame as "slowed".

- **Measured first:** for every form that runs or slides, how far
  back it stands on each page. Each stands at one depth through the
  whole book. So the pace seen can be said once, in the book.
- **The mend.** `playground/demos/book/from-the-older-book.mjs` writes each
  pace as it was seen: the older book's, divided by how far back its
  layer stood, to four figures. (Paint that goes to and fro was never
  slowed, and is left.) The engine no longer slows anything: "slowed"
  and "slowedAt" are gone, and nothing but the painter's shading
  reads how far the eye is.
- **Written again from the older book, the file was the same file
  before this**, so nothing written by hand was lost.
- **Moved, by the four figures:** at tick 1000 (sixteen seconds), the
  most a dot is from where it was is 2.6 ten-thousandths of the page;
  how much of a dot is here, at most a hundredth. 525 of 735 rows are
  the same to the bit. No name changed. The record of the book was
  taken afresh.

**2. The paint's room.** A form says how much room its paint takes at
its own size. Shown bigger it takes more. That was worked into a copy
of each shape for each scene. Now the frame says it ("room"), the top
layer counts points by it (`held.js`), and a scene is given the
form's very shapes. A test holds both: the very same shape at two
sizes, and four times the points at twice the size.

**3. What the book never says together.** A small made-up book in
the card's scene check, made of the book's own entities: sliding with
paint that runs on a line, and in rounds; facing left while sliding;
lying back while turned; each again at another size. Both workers-out
agree on it at every tick the check looks at, a day in. To know the
check can say no, the card's count of rounds was broken on purpose:
it said no on four lines, and was put back. And a test on the
processor: facing left, a sliding thing is still carried the way it
is told.

**4. The record.** Step headings that still said "Not committed" say
"Committed". The reviewer's brief is brought up to date.

**Left as it is.** A form is measured in scene widths, so it is kept
by width too. Every scene of the book is one width. To change it
would be to say the width once for the book, which is a word of the
floor and Craig's.

**Held.** 237 tests, all pass, none marked. The card's checks: all 6
yes; the scene check is 15 lines.

### What the reviewer found, and the mends. 25 November. Not committed.

Another AI ("Astra") read commit `7d07a59` cold, from
`docs/particle-review-brief.md`, and found five faults, each with a
case that could be run. Each was run here first, on the tree as it
then was. All five were real. The "different depth" half of the first
had gone already with the camera's last trace; its "different slope"
half had not.

**1. One name, two dots (the worst).**

- **What was so.** A page turn pairs "the same dot" by a holding's
  name and a place (`change.js`, "theSame"). Which dot a place holds
  is its round. But a line is as long as it lies, so lying more
  steeply a round takes longer: at one moment the same place holds
  one round in one scene and another in the next. The pair was shown
  as one dot, and when the scene left wrapped it jumped 1.79 of the
  page at a quarter seen.
- **The same fault in my own step of that day.** A thing carried
  sideways goes round its stretch by its size and its home. At two
  sizes: a jump of 1.90. The reviewer did not list it; the test
  written for the first found it.
- **The mend.** A holding's name says its LIFE: what of its frame
  decides when its dots come and go (`held.js`, "lifeOf"). For paint
  on a line, how steeply it lies. For a thing carried sideways, how
  fast, over what stretch, and what sets its homes. Two holdings with
  other lives have other names, so they are not "the same dot"; they
  fall to the pairing the engine already had for an entity in another
  form, which only joins dots that last the whole turn.
- **Why there.** "A name lasts exactly as long as it is the same
  point" was already the promise. The name was not saying everything
  that makes a dot the same.
- **Measured on the book:** every page turn pairs its dots exactly as
  before (the counts of each kind, turn by turn, are the same).

**2. A round before the first was "no dot".** A row's number was its
round, and -1 means no dot; a moment before the first has rounds
below 0. Now the number is made from the round so that none is below
0 and each round has its own (`picture.js`, "namedBy"; the card says
the same in "written").

**3. Sliding switched off short runs.** `!entity.slide && entity.runs`
was left from when sliding was inside the entity. Gone: the frame
carries, whatever moves inside.

**4. The card near a wrap, a day in.**

- **Reproduced on the tree as it is now:** of 40 moments within six
  hundred-millionths of the end of a round, the card named a dot by
  the next round at 16.
- **It cannot be made exact.** The round is decided by a count the
  processor keeps to sixteen digits and the card to seven.
- **What is true, and now held:** such a dot is not here (at most 7
  millionths), so the two never differ on a dot that is seen. The
  check counts a wrong name only where a dot is here, says how many
  hairs it met, and looks at five such moments on purpose.
- **One real fault inside it:** the card could say a dot was a hair
  less than not here at all. It is held at none.
- **My claim was too wide.** "A day in, no name wrong" is now "no
  name wrong on any dot that is seen".

**5. Names that could be taken for one another.** A holding's name
was its parts joined by "|". Entity `a`, form `a|a|one` and entity
`a|a`, form `one` made one name, and one holding. Names, and the keys
a picture numbers them by, are now written so that none can be
mistaken.

**The reviewer's other points.**

- The copy of each shape for its scene: gone the commit before
  (`898659b`), before the review came back.
- Chance numbers written twice: said once (`chance.js`, "MIXED"), and
  the card's sum is built from them. The sum itself is still said
  twice, as every sum on the card is; the scene check holds it.
- Two tests that only look for a word are named as guards on words,
  not proofs.
- Comments that spoke of form work as unbuilt, and of lines measured
  when first asked, are brought up to date.

**Moved:** no dot. Only the number each dot carries (twice its
round). The record of the book was taken afresh for that.

**Held.** 243 tests, all pass; six of them new, from the reviewer's
cases. The card's checks: all 6 yes.

**What this leaves open, and is Craig's.** A line is measured as its
entity lies. It is the one place where what happens inside a form
still leans on its frame, and it is why lying more steeply makes
other dots. Measured flat, a form's paint would live one life in
every scene and "lifeOf" would not need to speak of lines. But the
river's paint would then run evenly down the page instead of slower
where the ground lies steepest: a change he would have to see.

### The brush: who was told to move. Built, 25 November. Not committed.

The first piece of `particle-blocks.md`, built from
`particle-blocks-api.md`, section 16.

**What is so now.**

- **A book may say a brush,** in seconds: on itself, a scene, an
  entity, a form, one arrow (`said.js`).
- **A shape says whose its motion is** (`painted.js`): its dots'
  own, if they run a line, a short arrow, or slide along the brush;
  or not, and then they are carried.
- **A holding has a brush** (`held.js`, "brushOf"): the nearest
  said, for dots told to move; its own form's or none, for what is
  carried.
- **A dot says its brush,** in ticks, as the tenth of what it has
  (`dots.js`, `picture.js`). On the card it is the third number of a
  dot's sight.
- **In a page turn** a travelling dot's brush goes toward its target
  by a tick a tick (`change-at.js`, "brushOf"; `card-change.js`).
- **The strokes** draw each dot from its own brush ago, and no
  farther (`strokes.js`, "fromItsOwnPast"; `card-strokes.js`). It is
  one working-out with the rule that was there for a dot that has
  only just begun.
- **A show** keeps as far back as travelling paint reaches or the
  book's longest brush, whichever is more (`show.js`, `book.js`).

**Nothing added beside what was there.** A dot already said how much
of it is here, and the drawing multiplied. This is the third thing of
that shape. And "from where it began" already drew a young dot from
its own past only; a short brush is the same sum with another
beginning.

**Measured, and held:** `particle-blocks-api.md`, section 16.10.
