# The floor: what the book says to the engine

**Status: history.** A design that was built: `said.js`. What is true
of the engine now: `particle-blueprint.md`.

25 November. By Claude, for Craig. It is the fourth part of
`particle-foundation.md`. Shown the draft, Craig: "Yes, this shape".
**Built: see section 9.** Sections 1 to 8 are the draft as he read it,
with two corrections marked.

Written from the ledger, read whole (all 1,148 lines), the plan's
small language, the contracts, and what I measured today. Section 7
checks it against the ledger line by line.

---

## 1. What the floor is

The engine is given a book and makes pictures. The floor is the
meeting place: **what a book may say, and what the engine promises to
do with each word.**

Today there is no such place of its own. The engine reads the book as
it was written for the old engine, and does what it can with it.

---

## 2. What is there today (measured)

**How the book is written.** Three layers of files:

| File | What it holds | Is it plain data? |
|---|---|---|
| `spread/book.js`, "BOOK_SAID" | Twelve beats: the line, the place, the wind, where the cast is | Yes |
| `spread/cast.js` | The gull and the boat, each with its pictures | No: code |
| `layers/*-scene.js` | The four painted places | No: code |
| `spread/book.js`, "bookFrom" | Turns the three above into scenes of layers | Code |

The engine is handed what "bookFrom" makes: scenes of painted layers.

**What a layer may say.** 29 words (`layer.js`, "SAYS"). The engine
does nothing with six of them:

| Word | What it was for | Said in the book |
|---|---|---|
| `under` | Hills part for the river | 4 times, in the valley |
| `arc` | The gull goes on a low arc between beats | Once |
| `through` | The views the boat comes round through | Page 6 |
| `takes` | How long a move takes | Page 6 |
| `loose` | Paint held loosely (mist, fireflies) | Twice |
| `label` | A name for people | Everywhere |

Four of those six are promises in the record that the new engine does
not keep.

**Who a thing is.** A layer says two names. `entity` is who it is.
`id` is whose paint it takes. In the valley the mountain is
`entity: 'mountain', id: 'maple_top'`. So "id" does not mean who.

**Which dot is the same dot.** The engine decides it. Two dots are the
same when they have the same entity, the same `id`, the same picture,
the same place, and the same name made by writing out everything the
layer says (21 words of it) and comparing. The book does not say it.

**Depth.** Every dot has one. Across the book it runs from 2.56 nearer
to 3.53 farther. Nothing that draws reads it.

**How many dots.** One share for the whole book, of 48,000. Measured:
every thing has the same number of dots on every page it is on (the
gull 950, the boat 13,905). The one that differs is "sky", which is
one painting, painted three ways. *(Corrected: I first wrote "three
different paintings".)* A thing cannot say a count of its own.

**What a place has switched on.** Said three ways: the valley by a
list (`lit`), the tree by which leaves are left out (`leaves`), the
sea by `without`.

---

## 3. What is wrong with it, and what is only missing

My honest sorting. These are different kinds of thing.

**Wrong in the design (the floor itself):**

1. A word the engine does nothing with is accepted and passed over.
   The list of words says so in a comment; the book's writer is not
   told.
2. Who a thing is, and whose paint it takes, are said by two names
   where one of them is called "id". The contract (A4) already says:
   "said outright".
3. Sameness is worked out by comparing everything a layer says. Change
   any small word of a layer and its dots are no longer the same dots.
   That is not a rule anyone chose.
4. A place and a cast member cannot be written as data. The book's own
   file lists this as "NOT DATA 1, 2, 3".
5. What a place has switched on is said three ways.

**Not wrong, only not made yet:**

6. Depth is not seen (darker farther back; strokes sized by it).
7. Hills do not part for the river.
8. Nothing moves within a page (the arc, the views on the way, how
   long a move takes).

**Already holds, though nobody designed it so:**

9. Each thing has its own steady number of dots.

---

## 4. The proposal (Claude's)

One page of the book's own language. The words below are mine, as
stand-ins. The words are yours.

**Four kinds of thing, each said once.**

| Kind | What it says | Where it is today |
|---|---|---|
| A painting | Its points and colours. Never changed once given | The same |
| An entity | Who it is. Its pictures, each with its painting and how it moves (lines, swings, brush). What makes it look like itself: how thickly painted, and, if it wants, its own dot count | The cast says this. A hill or a river does not: it is a layer of a place |
| A scene | Which entities are in it, and for each: which picture, where, how big, how deep, which way it faces. And the three ties below. And the page's feel: its pace | Made by "bookFrom", in code |
| The book | Its scenes in order, each with its line and the wind it comes by | "BOOK_SAID" |

So a hill, a river and the sky become entities like the gull and the
boat. Today they are entities only by accident of having a layer.

**The three ties, each its own word** (ledger 2.6: three relationships
that are not one tree):

| Tie | Today | Proposed |
|---|---|---|
| Whose paint it takes at a change | Its `id` is set to the other's name | A word of its own. `id` goes; a thing has one name |
| What it stands on | `on` | The same |
| What it makes way for | `under`, ignored | The same word, and kept: see 7 below |

**Which dot is the same dot: said by the book, not worked out.** A dot
is: which entity, which picture of it, which place in that picture.
Three names the book already has. The engine stops comparing what a
layer says. Then a small change to a layer does not unmake its dots,
and two entities from one drawing (ledger 3.11) are two because they
have two names.

**Every word is kept or refused.** A word the engine does nothing with
is refused, with the line it is on. `label` stays, as a name for
people.

**All of it plain data.** Words and numbers, and paintings by name.
Nothing that could not be typed into a form (ledger 11.3: "APIs fit
for something like a visual editor").

**A small piece of it, to show the shape** (not to be read as final):

```
entities:
  river:    pictures: { running: { painting: land.river,
                                   lines: [ { path: ..., speed: 0.05 } ] } }
  hill_far: pictures: { resting: { painting: hill, stroke: 0.4 } }
  her:      dots: 950
            pictures: { gliding: {...}, skimming: {...} }

scenes:
  - line:  "(a line of the test story)"
    wind:  ribbons
    holds:
      river:    { as: running, at: [0, 0.3], size: 1.2, lies: [2.0, -1.0] }
      hill_far: { as: resting, at: [...], makes way for: river }
      boat:     { as: v068, at: [0.1, 0.3], size: 0.12, stands on: river }
      her:      { as: gliding, at: [0, 0.14], size: 0.06, depth: 0.4 }
```

---

## 5. What I would not do

- **Not a new book.** The twelve pages are rewritten into the new
  words by a script, and every dot is held against today's. The
  pictures do not change by this.
- **Not the three missing things in the same step.** Depth, hills
  parting, and moving within a page each change what you see. Each is
  yours to judge by eye. The floor only makes sure each has a word
  that is kept.
- **Not the engine's four owners.** Nothing above the floor changes
  shape. The scene files (`scene.js`, `layer.js`) read new words and
  hand on the same shapes.

---

## 6. Yours to decide

Each with what I would take, and why.

1. **Is this the floor: entities said once, scenes that place them,
   three ties, sameness said by the book, every word kept or
   refused?** I would. It is your own words of 22 and 23 November put
   in one place.
2. **The words.** "Entity" is yours (ledger 3.1). "Picture" for one
   way an entity looks, "scene", "holds", "makes way for", "stands
   on" are mine. Change any.
3. **Depth.** The record says it is real (4.2). Today it is carried
   and not seen. Seen in the engine, or left out of the floor until it
   is? I would keep the word and build the look after, as its own
   piece for your eye.
4. **Hills part for the river.** The same question. I would keep the
   word and refuse nothing; build it after.
5. **A thing's own dot count.** It already holds by the one share. Do
   you also want a thing to be able to say a number? I would add the
   word and leave the share as what happens when it is not said.
6. **Three more things carried over from the old scene file**
   (`particle-clean.md`, section 9; the fourth there is the hills):
   paint runs slower the farther
   back its layer; a tilted layer is seen from the old camera; a
   stream of few dots closes onto its line. Kept as they are, unless
   you say. I cannot judge them.

---

## 7. Checked against the ledger

Every line of the ledger that the floor touches, and where it is here.

| Ledger | What it says | Here |
|---|---|---|
| 2.3 | Scenes and entities are the same abstraction: frames | A scene places each entity by a frame. Kept |
| 2.4 | "Almost like a little domain-specific language" | Section 4 is it |
| 2.5 | Values are inherited; what makes a thing itself is said on the thing, a page's feel on the scene | The entity says its brush and density; the scene says pace. **Open:** inheritance from book to scene to entity is not written out here yet |
| 2.6 | Three relationships, not one tree | The three ties |
| 2.7 | The book's format is kept | **Goes against, in part.** The beats stay as they are. What is under them is said again. Section 5 says how no picture changes |
| 3.1 | "Entity" | Used |
| 3.2 | An entity keeps its paint | Sameness by entity, picture and place |
| 3.3, 3.4 | Pictures of itself, each with its own motion | An entity's pictures |
| 3.5, 3.6 | Faces either way; seen from many sides | A scene says which picture and which way |
| 3.7 | Moves smoothly from place to place | **Not here.** Moving within a page is not made (section 3, 8) |
| 3.8 | The same paint from every side | An entity's own count |
| 3.10 | Standing on, making way: "must be words from the start" | Two of the three ties |
| 3.11 | Two entities from one drawing at once | Two names |
| 4.1, 4.2 | Layers in depth; depth is real | The word is kept. The look is yours to say (decision 3) |
| 4.3 to 4.6 | Paint runs along lines, varies, to and fro, let go and given again | A picture's lines. As today |
| 4.13, 4.14 | Pace; brush per line | Pace on the scene; brush on the entity or its line. **Open:** brush per line is in the record and not in today's engine |
| 4.15 | "Same hill. Same dot." | Sameness said by the book |
| 6.10 | Paint handed on is explicit | The first tie |
| 7.1 to 7.8 | Winds; a look is a transition's | The scene names its wind. As today |
| 8.1 | Each thing its own dot count | Decision 5 |
| 8.2 | A clear limit of what a device can draw | As today: the budget |
| 9.4 | "Entity", not "thing" | Used |
| 10.9 | The book's words are his | The lines stay stand-ins; nothing here writes one |
| 11.1 to 11.4 | Doodle, illustration, particles, kept apart; plain data for an editor | A painting is named, never changed; all of it is data |

**Three places this draft is thin, said plainly:**

- Inheritance (2.5) is named and not designed.
- Brush per line (4.14) is in the record and I have not said where it
  goes.
- Moving within a page (3.7) has its words kept and nothing more.

---

## 8. If you say yes

Built the way the three fixes were: a test first (the book in the new
words gives every dot where today's book does), then the code, then
every check, then the record. One step, not sliced.

---

## 9. What was built (25 November). Not committed.

**The book is one file of plain data:** `playground/demos/book/the-gull.json`.
32 entities, 53 pictures, 12 scenes, 59 thousand characters. Paintings
are named ("land.river"). It was written by a script from the older
book, `playground/demos/book/from-the-older-book.mjs`. *(25 November, later:
the script is retired. The book's file is the one source now, and is
edited by hand. What the script decided of its numbers is written
beside the book, in `playground/demos/book/README.md`; the script itself is
in the history, last at commit `98d9741`.)*

**The floor is one file of the engine:** `src/said.js`. Every word a
book may say is listed there once, with what it is when it is not
said, and a book is read there.

**Each word is in one of three states.**

| State | What happens |
|---|---|
| Kept | The engine does what it says |
| Refused | A word in no list stops the book, with where it was said |
| Waiting | A promise in the record that is not yet made. It may be said; nothing is done; and the book, read, lists every place it was said (`book.waiting`: 67 places in this book) |

**The words that wait, and what each waits on:**

| Word | Ledger |
|---|---|
| `paintFrom` (whose paint it takes) | 6.10: paint handed on is said outright |
| `through` | 3.6: coming round through the views between |
| `arc`, `takes` | 3.7: an entity moves from place to place smoothly |
| `loose` | 2.5: what makes a thing look like itself |
| `wind` | 7.1: a wind is said for each change |

**Something I found while building, that the draft got wrong.** I
wrote that whose paint a thing takes was said by its `id` and should
have a word of its own. Measured: the new engine never did anything
with it. The mountain did not take the maple's paint; its dots went by
the river like any others. So it is a seventh word that waits, not a
tie that is kept. The old name only chose how a thing's dots were
dealt.

**Which dot is the same dot is said by the book:** its entity, the
picture of it, its place. The engine no longer compares what a layer
says.

**What I did not build, and why.** A thing's own dot count (decision
5), depth seen (3), hills parting (4): you answered the shape, not
those. They are open.

### What changed in the pictures

- **Every entity that kept its name has exactly the dots it had**, on
  every page. A test holds it against a record taken before the floor
  (92 of 92).
- **Eleven things have their own name now**, where they were written
  under another's: the mountain, the meadow, two trees, the three
  waves, the clouds, the stars and the two parts of the galaxy. Each
  has the same number of dots from the same painting, **dealt
  afresh**: other dots of that painting. Pages 4 to 11. I cannot judge
  whether that reads differently. It should not, and you would know.
- **Proof that nothing else changed.** With those eleven dealt by
  their old names, for one run only: every dot of every page, and of
  four page turns (1.27 million), is where it was.
- **The new rule of sameness moved no dot.** It gives the gull, the
  boat and three hills another kind in five page turns (they are "the
  same" where they were "turned"). In the turns measured, every dot is
  where it was.

### Held

- Tests written first (`test/said.test.mjs`): the book as it was; plain
  data; a wrong word, a wrong picture, a wrong painting, a thing that
  stands on nothing, each refused with where; the waiting words
  listed; sameness.
- 216 tests pass.
- `checks.html`: all six yes.

### One thing the floor exposed, mended at its root

A check of the card said no: an ease with a knee in it was off by 1.4
ten-thousandths of the page, over the bar of 1. The card is given an
ease as numbers along its curve. Its steps were too coarse for a dot
that goes a long way through a knee. It had passed only because no
such dot was looked at. The steps are eight times finer now, which is
within the bar for a dot crossing the whole page.

### Seen, and renamed through (25 November)

Craig, of pages 4 to 11 with the eleven things dealt afresh: "looks
great." Asked how the code looked, I said the floor's own file was
good and the old name was still on what it had changed: an entity as
it stands in a scene was still called a layer. "Okay, let's continue
renaming."

- `layer.js` is `painted.js`: what an entity paints, as it stands in a
  scene. Its test is `painted.test.mjs`.
- The word, through `painted.js`, `scene.js`, `shape-at.js`, the card's
  comments and the tests: an entity, by its name. A read scene says
  what it "holds".
- Two things nothing took are gone: the book's `line(n)`, and the list
  of words at the front door.
- The question the engine stopped asking at Fix 1 ("where was this
  dot earlier") is out of the engine. Two tests ask it; it lives with
  them.
- Nothing the engine does is changed. 216 tests, the book as it was,
  and all six card checks hold.

### The words, after the third cleaning (25 November)

One way an entity looks is a **form** now, where this page says
"picture": "picture" already meant a page's dots. It is the plan's own
word. The book's file says `forms`.

### Not clean, said plainly

- The tests of what one word does (`painted.test.mjs`) say an entity
  in one breath. A helper sorts each word by the floor's own lists and
  reads it through the floor, so there is no second list.
- A word that waits is a word that does nothing. It is listed and
  reported, not passed over; it is still not kept.
- The folder the paintings are in is still called `layers/`. It is the
  book's, not the engine's; I left it.

---

## 10. After "go ahead" (25 November). Not committed.

Craig, of what was still open: "go ahead". I took that as: do what I
can without your eye, and bring the rest as designs.

### Which entity is painted over which: built

**Measured first.** What is painted later covers what was painted
before. Entities were painted the farthest first, each by where its
middle is, and nothing else decided it.

- **Hills already parted for the river, by accident.** On every valley
  page the meadow and the three hills came before the river in that
  order. The word `under` did nothing.
- **The boat was painted under the river on page 5.** It stands `on`
  the river, far up it, so by depth alone it came first. That is your
  words of 22 November ("The river is hiding the boat completely") and
  contract B5.

**The mend.** The two words decide it, whatever the depths are: an
entity that makes way for another is painted before it; one that
stands on another, after it. `under` is kept now, and no longer waits.
Six words wait, where seven did.

**What changed in the pictures.** One page. On page 5 the boat is
painted after the river, where it was before it. Every entity still
has exactly the dots it had. I cannot judge how it reads: the boat is
small there (a tenth of the page).

### A thing's own dot count: built

`dots`, said by an entity: how many dots it has on a full page, in
every picture of it, and it is never thinned. They are shared among
its shapes to the dot.

**One thing I decided, and you may not want.** A smaller screen holds
the same share of them as of everything else (a quarter page: a
quarter of them). That is how every count already behaves: measured,
the gull is 950 dots on a full page and 237 on a quarter page. The
other reading of "we give it 10k dots" is 10k on every screen; a phone
could not hold that.

No entity of the book says `dots`, so no picture changes.

### Depth seen: the design (built after it: see the end of this section)

**Today (measured).** Every dot has a depth. The painter does not read
it. Depth shows only as the order of painting.

**What the old engine did, in your judged numbers** (ledger 4.2: "It
should get darker as I go further back", "Depth is better", "Keep
it"):

| | Rule |
|---|---|
| Darker farther back | Full strength at the nearest; sinking into the page's dark with distance |
| Smaller farther back | A dot's size between 0.8 and 1 of its own, by distance |
| The view | Seen from a camera 4.2 away, which could be tilted |

**What I would build.** Two numbers the painter is told, each 0 until
you turn it: how much darker with depth, and how much smaller. On the
book's page as sliders, as the stroke's length is. At 0 nothing
changes. The painter already has each dot's depth on the card, so it
is a small, clean addition, on the processor's painter and the card's
alike.

**What I would not build yet.** The tilted view. Nothing in the new
engine is seen from anywhere, and a camera is a larger thing than two
numbers.

**Yours to say:** build the two sliders, or leave depth as the order
of painting.

### Depth seen: built (25 November). Not committed.

Craig, of the two sliders: "Yes, build them".

- The painter may be told two numbers, each 0 until it is turned:
  `darker` and `smaller`. On the book's page they are two sliders.
- At 1, the farthest dot sinks wholly into the page, and is four
  fifths as big. Where "far" begins and ends, and the sizes, are the
  older engine's numbers as you judged them there.
- At 0 nothing changes: the picture is what it was.
- It is the painter's alone. No layer above it changed. The card's
  painter reads each dot's depth from the sheet it already had.

**Held.** Seven new checks on the painter's page (19 of 19 yes): told
nothing a far dot is as a near one; darker at 1 and at a half; smaller
at 1; a wrong word refused; turned back, as it was. And the check that
holds the card's picture against the processor's now plays the galaxy
with depth seen: 1 dot of the screen in 201,205 differs.

**Said plainly.** I wrote these checks and the code in one step, so I
did not see the checks fail first. They do look at what is painted.

**I cannot judge the look.** The numbers are carried over from the old
engine, where the picture was seen from a camera; here it is flat. So
they may want turning.

