# The particle engine: a brief for a reviewer who did not build it

**Status: history.** A brief for a cold reader. What is true of the
engine now: `particle-blueprint.md`.

Written 25 November 2026, for another AI to review the code cold.

You are asked to find what is wrong. Not to confirm what is written
here. Everything under "What the builder claims" is a claim to test,
and the builder (an AI working with the owner) has been wrong before:
three earlier cold reads each found real faults.

## 1. What to review

- **The code:** `packages/particle-engine/` and nothing else. About
  6,900 lines in `src/`, 20 test files in `test/`.
- **The state:** `main`, as committed. `git log` shows the steps, the
  newest first.
- **Not yours to review:** the older engine elsewhere in the repo, the
  book's words, and every untracked file outside the engine.
  `pnpm-lock.yaml` is changed by something else; ignore it.

## 2. What the owner asked for

His words, which are the standard to hold the code to:

- "I want to make sure that the architecture holds, that everything
  is nice and clean and sharp ... that nothing is bolted on. I think
  it's papered over."
- "whatever is the clean fix that integrates well with the engine. No
  patching or papering over."
- "No more guessing": measure first.

So the question is not only "is there a bug". It is: is any part
bolted on, patched, said twice, or held up by a test that would pass
without it?

## 3. What the engine is

Pictures made of dots, for a picture book. A page turn carries each
dot from one scene to the next, and strokes draw the way each came.

Four owners, in order:

1. **What is held** (a scene): `said.js` reads the book (plain data,
   `playground/demos/book/the-gull.json`); `scene.js` and `painted.js` make
   what a scene holds; `held.js` and `held-at.js` say every point at
   a moment; `shape-at.js` has the sums for where a place is.
2. **A change** between two scenes: `change.js`, `change-at.js`,
   `rivers.js`, `line.js`, `nearest.js`.
3. **The strokes:** `strokes.js`.
4. **What is shown:** `picture.js`, `show.js`, `book.js`,
   `painter.js`.

Two workers-out of one description. The processor is "the one that is
right". The graphics card repeats each sum in GLSL: `card.js`,
`card-scene.js`, `card-change.js`, `card-strokes.js`, `sheets.js`.
`made.js` lists the names of every record both read.

## 4. How to run it

From `packages/particle-engine/`:

```bash
node --test test/*.test.mjs
```

```bash
npm run checks
```

The second holds the card against the processor in a headless Chrome
that must already be installed. It takes about a minute. Builder's
last run: 243 tests pass, none fail, none marked; checks all 6 yes.
Check that yourself.

## 5. Where the history is

- `docs/particle-blueprint.md`: the engine as it is built, on one
  page, which a test holds the code to. Start here; then doubt it.

Read these only as far as you need; do not take their word.

- `docs/particle-architecture.md`: the plan (A, B, C) and, from
  section 8 on, what was done at each step and what was measured.
- `docs/particle-contracts.md`: the owner's contracts (B1, B3 and the
  rest) the code is meant to keep.
- `docs/particle-ledger.md`: every decision, in the owner's words.
- `docs/particle-on-the-card.md`, `docs/particle-clean.md`: the
  earlier cold reads and what they found.

## 6. What the builder claims

Each is to be tested, not trusted.

**A form and a frame.**

- A form (an entity in one form of itself) is written once for a
  book, at the entity's own size, knowing nothing of any scene
  (`painted.js`; `scene.js`, "formsOf").
- A scene gives it a frame: where, how big, how deep, mirrored,
  turned, lying back, carried sideways, and how much room its paint
  takes there (`scene.js`; applied in `held-at.js`, "stood" and
  "carried", in `card-scene.js`, "written", and in `held.js` where
  points are counted).
- Inside an entity, nothing depends on where it stands or how big it
  is shown.

**Lines on what lies back.** A drawn line is measured as its entity
lies (`held.js`, "arcsOf"), so paint on a river runs at the pace the
owner judged.

**Sliding.** A place goes round its stretch by where it stood at the
first moment, not by where it is now.

**Long times.** The card counts to seven digits. Running paint is
re-told from the processor every 64 seconds (`card-scene.js`,
"runningFrom"), and a frame's carrying is counted on the processor.
Claimed: a day in, the card is within about a millionth of a page,
and no dot that is seen has a wrong name. (Within a hair of a wrap
the card may name an unseen dot by the next round: `card-scene.js`.)

**Records are data.** Every record is numbers and names, with nothing
to be run (`test/made.test.mjs`).

**Any moment, any order.** Asked about any moment, in any order, the
same answer.

**The book did not move.** `test/the-book-as-it-was.json` holds every
entity on every page, dot for dot. It was retaken at steps that moved
a dot; `docs/particle-architecture.md` says by how much each time.

## 7. Where to look hardest

The builder's own doubts, and places a patch could hide:

1. **`formsOf` keys a form by entity name, form name and scene
   width.** Is there any word of an entity as it stands in a scene
   that changes what it paints and is not in that key? If so, two
   scenes would share a form they should not.
2. **A scene is given a form's very shapes**, and the frame says how
   much room the paint takes there ("room"). Is anything of a shape
   still changed for one scene, so that another scene sees it?
3. **Far paint no longer runs slower.** The older engine slowed it by
   depth; that is gone from the engine, and the book's file now says
   each pace as it was seen (`playground/demos/book/from-the-older-book.mjs`).
   Is any trace of the old slowing left, or any pace that was missed?
4. **The order of a frame's steps:** lay back, turn, mirror, set
   down, carry sideways. Is that order the same on the processor and
   the card, and right when two are said together? The book has no
   entity that says two together; a small made-up book in
   `playground/demos/transition-room/card-scene-test.html` does. Is it
   enough?
5. **Rounds as names.** A dot's name is who holds it, which place,
   and which round. A sliding frame adds its own rounds to a running
   dot's. Can two different dots ever have one name, or one dot two?
6. **`home` for a running dot on a sliding entity.** It is where the
   place stood at the first moment. Is that sound when the dot has
   since run far along its line?
7. **Tests that would pass without the code.** One was found earlier.
   Look for assertions too loose to fail, and for anything tested
   only through the builder's own helper.
8. **The card's sums against the processor's.** Each is written
   twice by hand. Is there any case the checks page does not reach?
9. **Comments and names.** The owner wants one name for one thing.
   Look for a comment that describes what the code used to do.
10. **Anything said twice.** A sum, a constant or a rule that lives
    in two places and could drift.

## 8. Already known: do not report as new

- A first review (of `7d07a59`) found five faults; each is mended,
  with what was measured, in `docs/particle-architecture.md`, "What
  the reviewer found". Check the mends; do not take them on trust.
- A line is measured as its entity lies, so paint on a line lives
  another life where its entity lies more steeply. Named, and the
  owner's to decide.

- Every change in a run of quick taps is kept; how far back a show
  may be stepped is the owner's to decide.
- Six words of the book are accepted and do nothing yet (`said.js`,
  "WAITING").
- A picture's record and a change's ease are not yet plain data.
- The card's limits: 4 swings, 65,535 members, 32 places on a river.
- Which dots are drawn out (blur) is not built: a thing carried whole
  should not blur, paint running inside it should.
- A holding's places, colours, line lengths and card rows are still
  made for each scene. That is meant.

If you think one of these is worse than stated, say so.

## 9. What is wanted back

- Findings, the worst first. For each: the file and line, what is
  wrong, and a concrete case that shows it (inputs, and what comes
  out against what should).
- Say which you ran and saw, and which you only read.
- Say plainly if a claim in section 6 is false.
- Separately: anything bolted on, papered over or said twice, even
  where nothing breaks.
- Do not fix anything. Do not commit, stash, reset or switch
  branches.
- What you cannot judge: how a page looks. The owner judges that by
  eye.
