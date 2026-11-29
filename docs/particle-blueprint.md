# The particle engine: its blueprint

**Status: current.** The engine as it is built, held to the code by a
test.

**What this page is.** The engine as it is built, said once, in the
present. No history and no plans. The code is held to this page by a
test (`packages/particle-engine/test/blueprint.test.mjs`): a file with
no place here, a layer that takes from one it may not, a record or a
frame that says a word not written here, each fails it.

**The rule.** Change the bones, and this page changes in the same
commit. If the two differ, one of them is wrong.

**How the engine is judged,** in this order: the formula
(`particle-blocks.md`, section 0); then the shape of the code, which
is this page; then performance, which should fall out of a good
shape. Never by how a thing looks. It is said in full in the engine's
own `README.md`.

History is in `particle-architecture.md`. Decisions, in Craig's words,
are in `particle-ledger.md`. What is planned is in
`particle-platform.md`.

## 1. What it is

Pictures made of dots, for a story told page by page. A scene holds
dots. A page turn carries each dot from one scene to the next. The
strokes draw the way each dot came. A painter draws the strokes.

## 2. The layers

Each layer takes only from the layers named beside it, and none
reaches back. Files are in `packages/particle-engine/src/`.

<!-- layers -->
| Layer | What it is | Files | Takes from |
|---|---|---|---|
| small things | Sums and lists with nothing of the engine in them | `chance.js` `told.js` `names.js` `page.js` `clock.js` `ease.js` `nearest.js` `made.js` `canvas.js` `river-kinds.js` `standing.js` | nothing |
| the story | A book as plain data: every word it may say, and a book read | `said.js` | small things |
| a source of dots | What a scene holds: forms, frames, and every point at a moment | `palette.js` `drawn-line.js` `shape-at.js` `painted.js` `scene.js` `held-at.js` `held.js` | small things |
| the middle | What a dot is; a picture: one thing's dots at a tick, each with a name; a thing made of things | `dots.js` `picture.js` `things.js` | small things |
| a change | Which dot goes to which between two things that hold dots, and by what way | `line.js` `rivers.js` `change-at.js` `change.js` | small things; the middle |
| the strokes | For each dot, the way it came | `strokes.js` | small things |
| the graphics card | Each layer's sums said again for the card | `sheets.js` `card-scene.js` `card-things.js` `card-change.js` `card-strokes.js` `card.js` | small things; a source of dots; a change; the strokes |
| a painter | Draws the strokes it is given | `painter.js` `ways.js` | small things; the graphics card |
| what is shown | Puts the layers together: a book's pictures, a page turn, a show | `book.js` `turn.js` `show.js` | small things; the story; a source of dots; the middle; a change; the strokes |
| the front door | Hands on what the files give, and makes nothing | `index.js` | small things; the story; a source of dots; the middle; a change; the strokes; the graphics card; a painter; what is shown |
<!-- /layers -->

File by file, which may take from which is in
`test/wiring.test.mjs`. This table is the same thing at the height of
a layer.

**What follows from the table.**

- A source of dots knows nothing of a change, the strokes or a
  painter.
- A change knows dots and nothing of how they were made.
- The strokes know only what holds dots, and ask it two things: its
  dots at a tick, and where they were. They keep nothing.
- A painter knows strokes, and the graphics card they may be on.
- Only "what is shown" puts layers together.
- The graphics card is not a layer among the others: it cuts across
  three of them.

## 3. What is handed from layer to layer

**Dots.** Every thing that holds dots says how many rows it has and,
asked about a tick, its dots then (`dots.js`, "WHAT CAN BE ASKED").
A dot has these, each a number:

<!-- props -->
`x` `y` `z` `r` `g` `b` `size` `seen` `here` `brush`
<!-- /props -->

and beside them, never mixed with those: which dot it is (`id`; -1
for a row with no dot), how many ticks it has left, and how many it
has been.

**Anything that holds dots is asked two questions,** and no others
(`dots.js`): its dots at a tick; and where its dots were, so long
before a tick, each dot's own motion as it was then and all that
carries it held as at the tick. A stroke is drawn through the second:
so it is the dot's own way (the formula, line 3).

`brush` is how far back in time a dot's stroke reaches, in ticks.
Every dot has the brush nearest said. A dot that is only carried came
no way of its own: so its stroke is no length whatever its brush, and
it is drawn as a dot however fast it is carried (`particle-blocks.md`,
section 3). No shape says which it is.

**Records.** What is worked out once comes to a record: numbers and
names, with nothing to be run. What is worked out at every tick reads
that record and nothing else, on the processor and on the card. These
are the records and every name each has (`made.js`):

<!-- records -->
| Record | What it is | Names |
|---|---|---|
| things | A thing made of things: its children, rows end to end | `things` `firstRow` |
| picture | One thing's dots, to be asked at a tick | `top` `firstRow` `rate` `comes` `motion` `by` |
| holding | One shape of an entity, as a scene holds it | `id` `frame` `shapeId` `made` `arrow` `moves` `spots` `colour` `colourNumbers` `seed` `strong` `brush` `arcs` |
| placing | Where a place on an entity's painting is inside it, by what its body is: flat, a hill, a disc, or wrapped round a ball | `size` `wide` `tall` `body` |
| stays | A shape no arrow reaches | `sum` `placing` `painted` `colours` `dots` `runs` `slides` `swings` `carries` |
| runs | A shape whose paint runs along a line | `sum` `placing` `painted` `colours` `stream` `vary` `long` `members` |
| to and fro | A shape whose paint goes to and fro on a line | `sum` `placing` `painted` `colours` `stream` `vary` `long` `yoyo` `reach` |
| stream | A drawn line and the paint that runs along it | `line` `widths` `dots` `along` `across` |
| line | A drawn line, as its short pieces | `length` `xs` `ys` `sideX` `sideY` `far` |
| between | A line: its two ends as one thing, when it set out, the places it is drawn toward | `ends` `began` `asides` |
| change | Which dot goes to which, and when | `tap` `lasts` `kinds` `fromRow` `toRow` `kind` `idA` `idB` `leftB` `wait` `takes` `rests` `asides` `drift` `shows` `ease` `brush` `brushAtTap` |
<!-- /records -->

## 4. A form and a frame

**A form** is one way an entity looks: its shapes, written at the
size the entity is itself at. It is made once for a book. Nothing in
it knows a scene.

**A frame** is how a scene places a form. These are all its words:

<!-- frame -->
`at` `size` `scale` `set` `deep` `nearer` `sways` `motions` `heldBy` `room` `brushSaid`
<!-- /frame -->

A frame is the thing's **one standing** in its scene (`standing.js`): where
it is, how big, and which way it is turned; with what goes on of itself
laid on top.

| Word | What it says |
|---|---|
| `at` | Where its middle is: across, down, deep |
| `size` | How big it is here |
| `scale` | What share of its own size its paint is shown at |
| `set` | How it is set, as one table: its stretch along its own three ways, its turns (each about any line through its middle), and whether it is its own mirror |
| `deep` | How far apart in depth the scene's things stand: the whole scene so many times deeper |
| `nearer` | A child only: how much nearer us it is than its parent's standing sets it down |
| `sways` | What carries it to and fro, across, down and deep: each motion, its own and those of all that hold it |
| `motions` | What goes on of itself and turns it whole: each swing of the whole of it, about a line through the place it says; and its spin, round a line through its middle |
| `heldBy` | What holds it and hands it its standing, the nearest first: each one's middle, size, sways, set and motions. Nothing, mostly |
| `room` | How many times the room its form says its paint takes here |
| `brushSaid` | What brush is said for it here: by the form it is shown as, and above that |

**The order a standing is laid on in:** what goes on of itself (its
swings, then its spin), its stretch, its turns (the first said first),
its mirror, how big it is and where (as far as its sways have carried it
by now); then each thing that holds it, the nearest first, about that
one's middle; and last, the whole scene so many times deeper. It comes
to one table and one place (`standsAt`), and the processor
(`held-at.js`) and the card (`card-scene.js`) are told that and nothing
else.

**There is no camera.** Nothing is drawn in or out by how far back it
is, and nothing runs slower for it. Depth is for what is painted over
what, and for how a painter shades.

## 5. What is always true

| Rule | Held by |
|---|---|
| A book is plain data: words and numbers, and paintings by name | `test/said.test.mjs` |
| A record is numbers and names, with nothing to be run | `test/made.test.mjs` |
| Made once, then asked: any moment, in any order, the same answer | `test/made.test.mjs`, `test/show.test.mjs` |
| A name lasts exactly as long as it is the same dot | `test/names.test.mjs` |
| The same form, placed so its dots live the same lives, is the same dots on every page | `test/said.test.mjs`, `test/form.test.mjs` |
| The engine has no clock and no chance of its own | `test/wiring.test.mjs` |
| The processor is the one that is right; the card is held against it | `npm run checks` |
| A stroke is the dot's own way: what carries a dot is not in it | `test/own-way.test.mjs`, `test/strokes.test.mjs` |
| The strokes keep nothing: the same tick, the same strokes, however it was come to | `test/strokes.test.mjs` |
| The book is the book as it was, dot for dot | `test/said.test.mjs` |

## 6. Two workers-out

Every sum that says where a dot is at a tick is written twice: once
for the processor, once for the graphics card. Both read the same
records. The processor's answer is the right one.

**What the card cannot do.** It counts to seven digits. So within a
hair of the end of a round it may name a dot by the next round. Such
a dot is not here, so the two never differ on a dot that is seen.
Its other limits are listed once (`checks/list.mjs`, `REFUSED`): how
many swings, members and river places it has room for, how big a grid
its device holds, and what it has no sum for. Each is refused in plain
words, leaves nothing of the thing on the card, and is provoked by a
page. `test/refused.test.mjs` holds that it refuses nothing else.

## 7. Where the code does not yet match the bones

Kept here so that they are not forgotten, and taken off as each is
mended.

- **A line is measured as its entity is laid.** Everything else inside a
  form ignores its frame; this does not.
- **What a picture asks of a source of dots is not written down as a
  contract.** What anything that holds dots may be asked is
  (`dots.js`); what a scene's holder must give a picture is not.
- **A picture's record and a change's ease are not plain data.**
- **Five words of the book are accepted and do nothing yet**
  (`said.js`, "WAITING").
