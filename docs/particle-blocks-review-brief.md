# The blocks: a brief for a reviewer who did not write them

**Status: history.** A brief for a cold reader. What is true of the
engine now: `particle-blueprint.md`.

Written 25 November 2026, for another AI to read cold.

You are asked to find where this design is wrong. Not to confirm it.
The writer (an AI working with the owner) was wrong several times
the day it was written, twice inside this design, and said
"everything fits" hours before a reviewer showed five faults in the
code beside it.

## 1. What to review

- **The design:** `docs/particle-blocks.md`. One page. It proposes a
  small set of "Lego blocks" that say how dots, parts and entities
  move in a picture-book animation, and how that motion is painted.
- **How it was arrived at:** `docs/particle-behaviour.md`. Long, in
  the order it happened: thirteen exercises, the rules as they
  changed, a check against the storybook.
- **It is a design on paper.** Nothing in it is built. Do not review
  code quality here.
- **These files are not committed.** Read them in the working folder,
  not from `main`.

## 2. What the owner wants

His words (ledger 4.25 to 4.35):

- "What we're trying to do is compose a set of Lego blocks that we
  can put together to come up with these visual effects."
- "I do, however, want to make sure that everything that we're
  talking about actually does fit together, and anything that doesn't
  fit, we kind of put off the table."
- "the limitation of this system is okay, we don't have to have it do
  everything that we want ... It should be limited. That's what makes
  it fun."
- "in the UI we will draw lines + arrows to indicate where we want
  stuff to flow"; "we may want a boat for example flowing on a line".
- "If it can be made functional, even better."
- "The painting layer is sort of like a projection of ... the logic
  that is above."

So the standard is: a small set that fits together, that an author
could drive by drawing, and that says what the storybook already
does. Not a set that does everything.

## 3. What to test it against

Trust these over the design.

| Source | What it is |
|---|---|
| `playground/demos/book/the-gull.json` | The storybook, as data: 32 entities, 53 forms, 12 scenes |
| `docs/particle-ledger.md` | Every ask the owner has made, in his words, numbered. Sections 2 to 8 and 11 |
| `packages/particle-engine/src/` | The engine as built |
| `docs/particle-blueprint.md` | The engine's layers, on one page, held to the code by a test |

Useful files in the engine: `said.js` (every word a book may say),
`painted.js` and `shape-at.js` (how a form's dots move), `scene.js`,
`held.js`, `held-at.js` (frames, and what is held at a moment),
`change.js`, `change-at.js` (a page turn), `strokes.js` (the way each
dot came), `turn.js`, `ease.js`.

## 4. What to hunt for

1. **What the set cannot say.** An effect the storybook has, or an
   ask in the ledger, that the blocks and rules cannot express. Name
   the entity or the ledger number, and the block that is missing or
   unclear.
2. **Rules that disagree.** With each other, or with something the
   owner said. Quote both.
3. **False claims about the engine.** The pages say what the engine
   has and lacks, and that some things "already fall out". Check each
   against the code.
4. **Where a drawing is not enough.** An author draws a line with an
   arrow. Find a drawing the rules read two ways.
5. **Hidden size.** Anything called small that is large, or said to
   come for free that needs new machinery.
6. **Too much, or too little.** Blocks nothing in the book or the
   ledger needs. Things set aside that the book in fact leans on.
7. **Whether it is a set at all.** Do the blocks really compose, or
   is this a list of the engine's features given tidier names?

## 5. Where the writer is least sure

Look hardest here. These are doubts, not conclusions.

- **What the set leaves out.** It now claims only how things move
  inside one scene, and sets the page turn aside. Is that an honest
  boundary, or is the set too small to be the system he wants?
- **The first step** (a brush for each arrow) and its real cost
  (`particle-blocks.md`, section 7).
- **"The end"** as a block, now only for what goes onward.
- **Timing** as one block. It may be several things in one drawer.
- **A value handed down.** Kept narrow (pace and brush), but it is
  the vaguest block.
- **A line measured in the painting, flat.** Still open, and it
  changes how the river runs.
- **Whether what was taken out should have stayed.** A thing
  travelling along a drawn line is the owner's own example, and it is
  now set aside as large.

## 6. Already known

Do not report these as new. Say so if one is worse than stated.

- A first cold read has been done. Its eleven findings, and what was
  changed for each, are section 9 of `particle-blocks.md`. The page
  you are given is the second draft. Check that the findings were
  truly met and not only reworded; and look past them.
- `particle-behaviour.md` is left as first written. Its last section
  lists what in it is now known to be wrong.
- Nothing here is built, and about half of it the engine does not
  have (`particle-behaviour.md`, section 16).
- The writer first proposed removing the frame's motion from each
  stroke, measured it, and withdrew it.
- The writer claimed a page turn staggers the boat's dots, measured
  it, and it was false. The pages say so.
- How anything looks was not checked. The owner judges that by eye.

## 7. What is wanted back

- Findings, the worst first. For each: what is wrong, the evidence (a
  file and line, a ledger number, or an entity in the book), and how
  sure you are.
- Which you checked by reading code or data, and which you only
  reasoned about.
- A short list of what you tested and found to hold.
- Your own view, in a few lines: is this a set that fits together, or
  not yet?
- Do not redesign it. Do not edit, commit, stash, reset or switch
  branches.
