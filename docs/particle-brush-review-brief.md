# The brush, as built: a brief for a reviewer who did not build it

**Status: history.** A brief for a cold reader. What is true of the
engine now: `particle-blueprint.md`.

Written 25 November 2026, for another AI to read cold.

You are asked to find what is wrong. Not to confirm it. The builder
was wrong many times the day this was written, and each time a
measure or a reader found it, not the builder.

## 1. What to review

**Code, this time.** Two commits on `main`:

| Commit | What it is |
|---|---|
| `3624d5f` | The brush: what is carried is drawn as a dot |
| `2392206` | The falling leaves fall whole |

`git show 3624d5f --stat` lists the files. Most of it is in
`packages/particle-engine/src/`: `said.js`, `painted.js`, `scene.js`,
`held.js`, `held-at.js`, `picture.js`, `dots.js`, `change.js`,
`change-at.js`, `strokes.js`, `show.js`, `book.js`, `turn.js`, and on
the graphics card `card-scene.js`, `card-change.js`,
`card-strokes.js`, `sheets.js`.

The second commit is in `playground/demos/book/from-the-older-book.mjs`
and the book's file, `playground/demos/book/the-gull.json`.

Only this brief is not committed. Everything else is on `main`.

## 2. The rule it is meant to build

The owner's, agreed (ledger 4.39), in plain words:

**When something moves, ask who was told to move.**

- **The dots were told** ("flow along this line": a river's water).
  Each dot's motion is its own, and it leaves a streak as long as its
  brush.
- **The thing was told** ("rock back and forth": the boat). Its dots
  ride along, and are drawn as dots however fast it goes.

And how to choose between ways of building it (ledger 4.45): "choose
the options that actually fit with the algorithm that we pick. That
isn't bolted on."

The design is one plain page: `docs/particle-blocks.md`. The brief it
was built from is `docs/particle-blocks-api.md`, section 16. What the
builder decided while building is its section 16.10.

## 3. How to run it

From `packages/particle-engine/`:

```bash
node --test test/*.test.mjs
```

```bash
npm run checks
```

The second holds the graphics card against the processor in a
headless Chrome, and takes about a minute. The builder's last run:
260 tests pass; checks all 6 yes. Check that yourself.

The brush's own tests are `test/brush.test.mjs`.

## 4. What the builder claims

Each is to be tested, not trusted.

1. **Who says a brush.** A book may say one, in seconds, on itself,
   a scene, an entity, a form, or one arrow. For dots told to move,
   the nearest said holds, a tenth of a second if none. For a thing
   that is carried, only its own form's, and none if that says none.
   (`held.js`, "brushOf".)
2. **Which shapes are whose.** A shape's dots are "told" if they run a
   line, a short arrow of their own, or slide along the way the brush
   went. Otherwise the thing is told. (`painted.js`.)
3. **A dot says its brush,** in ticks, as the tenth of what it has.
   A row with no dot says none.
4. **In a page turn,** a dot that is the same dot, or its thing's next
   picture, has the brush of its two ends. A dot that travels from one
   thing to another has a brush that moves toward its target by a
   tick a tick: toward the turn's own while on its way, toward its new
   place's once landed. (`change-at.js`, "travellingBrush".)
5. **The strokes** draw each dot from its own brush ago, and no
   farther. It is one working-out with the rule for a dot that has
   only just begun. (`strokes.js`, "fromItsOwnPast".)
6. **A show** keeps as far back as travelling paint reaches, or the
   book's longest brush, whichever is more. (`show.js`.)
7. **The card says the same,** to within what the checks allow.
8. **No dot moved.** Against the commit before, every row of every
   other number of a dot is the same to the bit.
9. **Only what is carried changed.** The strokes of 209 of 245 shapes
   are the same to the bit; the other 36 are the gull, the trees, the
   boat and the clouds, now dots.
10. **The leaves:** each leaf's line now begins before all of its
    paint, so no dot of it stays behind. Only the five leaves moved.

## 5. Where to look hardest

The builder's own doubts, and places a fault could hide.

1. **The travelling rule after the window.** A dot that lands last
   goes on letting its stroke go after every dot has arrived. The
   scene it left may have been let go by then. Is the answer the same
   whenever it is asked, and on the card?
2. **A tap during a turn.** A turn may set out from another turn. Is
   a dot's brush right when its "scene left" is itself a turn?
3. **A dot made by hand** (not by a picture) has a brush of 65,536
   ticks, meaning "all of it". Find where that number could leak into
   something that is seen, or be mixed with a real brush.
4. **Seconds and ticks.** A book and a thing say seconds; a dot and a
   turn say ticks. Find a place where one is used as the other.
5. **A brush longer than a tenth of a second.** The book says none
   today, so the long path is held only by tests. Is a river with a
   brush of a second and a half right: its stroke, how far back the
   show keeps, when a turn is let go, how much is remembered?
6. **Two tests of the show were changed** (`test/show.test.mjs`) to a
   new rule for how far back is kept. Were they changed to fit a
   fault?
7. **The card's stroke pass** now reads each dot's brush from its
   sight. Is there any path where the processor and the card take a
   different brush for the same dot at the same tick?
8. **What is carried but should have a streak.** By the rule, the
   gull's wings are carried, and lost a streak of about a hundredth of
   the page. Is anything else in the book now a dot that the rule
   should have left drawn out, or the other way?
9. **The leaves' fix** is in the script that writes the book. Does it
   catch every thing that is strung out along a line, or only the
   ones it happens to? Would it move a line that should not move?
10. **Names.** The builder cleaned them once. Is "brush" still two
    things anywhere? Are there comments that say what the code used
    to do?

## 6. Already known

Do not report these as new. Say so if one is worse than stated.

- Flowing paint on a thing that is itself moved still has the
  thing's motion in its stroke. Taking it out is set aside.
- The gull's wings and the maple still use pieces of a thing, which
  the owner has since taken out of what a thing is (ledger 3.12).
  Not changed yet.
- A leaf is three dots on a screen and does not look like a leaf.
- Within a hair of the end of a round the card may name a dot that is
  not here by the next round. Stated in `card-scene.js`.
- The rest of `docs/particle-blocks-api.md` is a proposal that was
  read cold twice and found unfinished. Only its section 16 was
  built.
- How anything looks. The owner looked at the sail and said it looks
  good. He has not yet looked at the leaves.

## 7. What is wanted back

- Findings, the worst first. For each: the file and line, what is
  wrong, and a concrete case that shows it (what goes in, what comes
  out, what should).
- Which you ran and saw, and which you only read.
- Say plainly if a claim in section 4 is false.
- Separately: anything bolted on, said twice, or held by a test that
  would pass without it.
- Do not fix anything. Do not commit, stash, reset or switch
  branches.
