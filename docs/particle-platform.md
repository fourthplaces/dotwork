# The layers, made to be swapped: a plan

**Status: history.** A plan that was not built and is not in the work
now planned. What is true of the engine now: `particle-blueprint.md`.

Written 25 November 2026. Nothing here is built. The engine as it is
built is in `particle-blueprint.md`; when a step here is built, that
page changes with it.

## 1. What Craig asked

Ledger 11.7, his words:

- "the painting layer may be decoupled for, for example, maybe a
  completely different painting layer."
- "The entities layer may tell a completely different story."
- "a storytelling platform. Not limited to the painting that we
  currently have ... different ways of sharing ideas. With sort of
  like a same or similar sort of like foundation, these layers kind of
  working with one another."

And two older ones this plan must not break:

- 1.9: "I just don't want the engine to get in the way."
- 1.10: a simpler engine is worth losing some function for.

## 2. Where the layers stand today

Measured from what each file may take from which
(`packages/particle-engine/test/wiring.test.mjs`).

| Layer | Files | What it knows of the others |
|---|---|---|
| The story | `said.js`, the book's file | Nothing of dots |
| A source of dots | `painted.js`, `scene.js`, `held.js`, `held-at.js`, `shape-at.js` | Nothing of changes or strokes |
| The middle | `dots.js`, `picture.js`, `names.js` | Nothing of how dots are made |
| A change | `change.js`, `line.js`, `rivers.js` | Only dots |
| The strokes | `strokes.js` | Only dots at a tick |
| A painter | `painter.js` | Only strokes |
| What puts them together | `book.js`, `show.js` | All of them, and only these two do |

So the middle is already neutral. What is missing is not walls. It is
that two of the joins have no name, and two things sit in the wrong
place.

## 3. What does not fit yet

1. The gull's list of painting files is inside the engine
   (`book-files.js`).
2. "A source of dots" is half named. What anything that holds dots
   may be asked is written and held (`dots.js`, `test/asked.test.mjs`).
   What a picture asks of a scene's holder (its points at a moment,
   who each is, its colours) is written nowhere.
3. "A painter of strokes" is half named. A show can be told who works
   its strokes out; what a painter is given is said only in a comment.
4. The graphics card cuts across the layers. A new source must be
   written twice, or it is not clear that it may run on the processor
   alone.
5. The engine's words are a picture book's: book, page, painting.
6. Everything is dots.

## 4. The plan, in the order I would take it

Each step is small, changes no dot, and ends with a test that would
fail if the join were broken.

### Step 1. The book's files leave the engine

- **What:** `book-files.js` moves beside the book
  (`playground/demos/book/`). The engine keeps only "a book is data, and a
  way to find a painting by its name", which it already takes.
- **Held by:** the wiring test: nothing in `src/` names a painting
  group.
- **Size:** small. **You would see:** nothing.

### Step 2. Name the first socket: a source of dots

- **What:** write down, in one place, what a picture asks of whatever
  holds a scene: its points at a moment, who each point is, and its
  colours. Today that is whatever `held.js` happens to give.
- **Proved by a second source.** A very small one, made for the
  tests: dots said outright (a few rows of them, moving in a known
  way), with no entity, form or painting in it. It must go through a
  picture, a change and the strokes with nothing else touched.
- **Why a second one:** a socket with one plug is a guess. Astra's
  review showed how far my reading of my own joins can be off.
- **Size:** small to middling. **You would see:** nothing, unless you
  want the test source on a page.

### Step 3. Name the second socket: a painter of strokes

- **What:** write down what a painter is given: each dot as it is,
  the way it came, and how long that way is.
- **Proved by a second painter.** A plain one that draws the
  processor's strokes on an ordinary canvas, with no graphics card.
  (`ways.js` already draws ways that way, for looking; this would
  make it a painter by the same contract.)
- **Size:** small. **You would see:** a page drawn by the plain
  painter, to hold beside the real one.

### Step 4. Say what the card is to a layer

- **What:** today the card says each layer's sums again. For a
  platform, a source should be able to say "I have a pass for the
  card" or not, and one without runs on the processor and is still
  shown.
- **First, measure:** how much of that is already so. The scene check
  already counts rows "worked out on the card" and "not yet", so part
  of it may exist.
- **Size:** unknown until measured. This is the one step that is a
  design and not a tidy. I would bring you the measure before a plan.

### Not now

- **Step 5, the words.** Book, page and painting could become plainer
  words. Renaming on a guess at the platform is how names go wrong. I
  would wait for a second kind of story.
- **Step 6, things that are not dots.** What could be shared is the
  story's shape: entities, forms, frames, scenes, turns. Not the
  dots. How far "not limited to painting" goes is yours to say, and
  nothing should be built for it until it is said.

## 5. Where I would stop

After step 3. Two named sockets, each with a second plug that proves
it, and the book outside the engine. Then stop until a second real
source or painter is wanted. Building further before that is building
for a platform that is not yet described.

## 6. What comes before this

Three things already open, which I would not put behind this:

- A second cold read of today's mends, and of the join between a
  scene and a change.
- Whether a line is measured flat (it changes how the river runs;
  yours to see).
- The blur rule, on hold until the review is back.

Steps 1 to 3 touch none of those files' sums, so they could go
alongside. The order between them is yours.

## 7. What you would have at the end

- A different story: write another book. (Already so.)
- A different kind of source: write one thing that gives points at a
  moment with names, by a written contract, with an example to copy.
- A different painter: write one thing that is given strokes, by a
  written contract, with an example to copy.
- The engine knowing no particular book.
