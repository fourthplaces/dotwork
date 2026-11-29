# The little language and its API: a brief for a reviewer who did not write them

**Status: history.** A brief for a cold reader. What is true of the
engine now: `particle-blueprint.md`.

Written 25 November 2026, for another AI to read cold.

You are asked to find where this is wrong. Not to confirm it. The
writer was wrong several times the day it was written, and each time
a measure or a reader found it, not the writer.

## 1. What to review

**`docs/particle-blocks-api.md`.** One page, five parts, on paper
only:

1. A small data language for how things move in a picture book
   ("moves").
2. A JavaScript API: how a developer feeds data in and shows it.
3. What a painter is handed (a "frame"), and a watercolour painter
   sketched on top.
4. A claim that it translates to Rust, with types sketched.
5. The first piece to build ("brush"), said for two builders working
   apart.

**These files are not committed.** Read them in the working folder,
not from `main`.

Nothing in it is built. Do not review code quality.

## 2. What the owner asked for

His words (ledger 4.41, 4.42, 11.6, 2.2):

- "the most ergonomic API you can think of."
- "the JavaScript API ... how a developer actually feeds data into
  this."
- "Let's write this little language down, and then I would like to
  pressure test it."
- "I'd also like to see what it looks like if we were to have a
  watercolor painting engine on top."
- "I also want to make sure that this also translates to Rust, if we
  could build it in Rust if we wanted to."
- "everything is as a developer would design for ergonomics."
- "pretty much functional ... no hidden state within functions ...
  Pure with memoization."
- "The limitation of this system is okay ... It should be limited."

## 3. What to test it against

Trust these over the page.

| Source | What it is |
|---|---|
| `playground/demos/book/the-gull.json` | The storybook as data today: 32 entities, 53 forms, 12 scenes |
| `packages/particle-engine/src/` | The engine as built. `index.js` is its front door |
| `playground/demos/transition-room/book.html` | How a real page uses the engine today |
| `docs/particle-blocks.md` | The design the API is meant to say, with what two earlier reads found |
| `docs/particle-blueprint.md` | The engine's layers, held to the code by a test |
| `docs/particle-ledger.md` | What the owner has asked, in his words |

Useful engine files: `said.js` (every word a book may say today, and
what holds when one is not said), `book.js`, `book-files.js` (how
paintings are given today), `show.js`, `turn.js`, `change.js`,
`strokes.js` (what a painter is handed today), `painter.js`,
`dots.js`, `ease.js`, `painted.js`, `shape-at.js`.

## 4. What to hunt for

1. **The language cannot say something.** Write real forms from the
   storybook in the new words: a sky with a swirl and a reach, the
   galaxy, a hill with three lines that go to and fro, a leaf, the
   twinkle, the fireflies, the gull's two wings, the boat, the maple,
   the clouds. Report every number or meaning that has no place.
2. **The language says something two ways, or nonsense.** Which word
   is present says which choice was made. Find data the tables allow
   that means nothing or contradicts itself. If an author forgets
   `"dots"`, what does a river become?
3. **The JavaScript calls leave something out.** Hold `read`, `make`,
   `frame`, `show` and the painter against what the engine really
   needs to run a page.
4. **Whether it is functional.** `frame(made, taps, tick)` is written
   as one plain sum. Which dot becomes which at a page turn is worked
   out once at a tap and kept. Is the page honest about that? Is
   there hidden state?
5. **The frame, and watercolour.** Are the frame's fields what the
   strokes really hand on? Can the three watercolour passes be done
   from a frame alone, with nothing kept between frames? What does it
   cost for some 34,000 dots? What else would a watercolour painter
   need?
6. **Rust.** What in the language or the calls would be awkward,
   impossible, or quietly different in Rust? What does the engine do
   today that is not data, which the page does not list?
7. **The first piece.** Could two builders, working apart, make
   different things that both pass its seven lines? Is each line
   testable as written?
8. **Ergonomics.** As a developer who has never seen it, what is the
   first mistake you would make? What is over-built? What would you
   reach for in the first hour and not find?

## 5. Where the writer is least sure

Doubts, not conclusions.

- `frame(made, taps, tick)` as one sum: item 4 above.
- `tempo` multiplies where `brush` replaces: two rules for two words
  that sit side by side.
- `moves` as a list lets someone write two that fight.
- `"along": "level"` is a special word for the clouds alone.
- `uneven` and `drift` split today's one word, `vary`, into two.
- Watercolour with no memory may not be watercolour.
- The Rust types were not compiled.
- The numbers in the examples for how far the hills and the ground
  sway were put in by hand.

## 6. Already known

Do not report these as new. Say so if one is worse than stated.

- Nothing here is built.
- The design it says was read cold twice. What was found, and what
  changed, is in `docs/particle-blocks.md`, sections 9 to 11. In
  short: the blocks say how things move inside one scene, and do not
  say a page turn.
- One rule is agreed by the owner (ledger 4.39): what a move is
  applied to decides whether it is drawn out.
- The rules for two moves on one thing are a proposal, not agreed.
- Another reader is reading this page at the same time. You have not
  seen its results, and it has not seen yours. That is on purpose.

## 7. What is wanted back

- Findings, the worst first. For each: what is wrong, the evidence (a
  file and line, an entity in the book, or a ledger number), and how
  sure you are.
- Which you checked by reading or running, and which you only
  reasoned about.
- A short list of what you tested and found to hold.
- Your own view, in a few lines: is this an API you would want to
  build to, and to use?
- Do not redesign it. Do not edit, commit, stash, reset or switch
  branches.
