# @findinglight/particle-engine

Pictures made of dots. A scene holds points; a change of page takes each dot
from one scene to the next by a river; the strokes draw the way each dot came.

This is the engine that shows the storybook
(`docs/demos/transition-room/book.html`). The older engine,
`packages/particle-game`, is set aside.

## How the work is judged

**How the work is judged, in this order.** (Craig, 25 and 26 Nov 2026;
ledger 11.37, 11.43.)

1. **The formula.** Seven lines, agreed: `docs/particle-blocks.md`,
   section 0. A change says which line it serves.
2. **The shape of the code.** The architecture: each rule said once,
   in one place; no seam where one does not exist; nothing bolted on
   and nothing patched over.
3. **Performance.** It should fall out of a good shape. It is measured,
   and it comes third.

Never by how a thing looks. "I don't want to chase visuals." "The most
important part is how well the code is shaped. What falls out of that
is performance; it's architecture th[e]n performance. Those are the
most important order of operations."

## How it is put together

**The blueprint is `docs/particle-blueprint.md`:** the layers and what
each may take from, the records handed between them, a form and a
frame, and what is always true. The code is held to that page by
`test/blueprint.test.mjs`, so it is not said again here.

In one line: a source of dots holds a scene; a change carries each dot
from one scene to the next; the strokes say the way each came; a
painter draws them; and only `book.js`, `turn.js` and `show.js` put
those together. `test/wiring.test.mjs` holds which file may take from
which.

`src/index.js` is the front door: a page, a test and a measuring script all
take the engine from there.

## Using it

```js
import { bookOf, dotsAt, createShow, strokePainter } from '/engine/index.js';
import { readInPage } from '/book/read.js'; // the book's own reader, beside it

const book = bookOf(await readInPage('../'), { rate: 120, budget: dotsAt(wide, high) }),
  show = createShow(book),
  painter = strokePainter(canvas);

painter.paint(show.at(tick)); // what is shown at a tick
show.tap(page, tick);         // a page turn, as it was judged
```

The engine has no clock. Whoever shows it says which tick it is; `src/clock.js`
has the sums for a screen's rate and for the ticks due.

## Commands

Run these in `packages/particle-engine`.

```bash
npm test
```

```bash
npm run checks
```

```bash
npm run measure
```

`npm test` takes under a minute. `npm run checks` holds the graphics card's
working-out to the processor's, in a browser with no window
(`checks/run.mjs`). `npm run measure` prints the numbers the design pages
quote, so that anyone can run them again.

From the top of the repo, `npm run test:engine` runs the same tests.

## Its pages

They live in `docs/demos/transition-room`, and reach the engine at `/engine/`,
an address the demos' server lends it. The card's checks live with the engine,
in `checks/` (`checks/list.mjs` names them and says how near is the same), and
the server lends them `/checks/`; `/checks/index.html` runs them all:

```bash
python3 docs/demos/serve.py 8650
```

## What it stands on

The book as written (its scenes, cast and paintings) is not part of the
engine, and nor is reading it. The book lists its own painting files, and
`docs/demos/book/read.js` reads them, in a page or in node, and hands the
engine the book and its paintings by name. The engine reads no file.

What makes a written scene into what the engine holds is the engine's own:
`src/said.js` (every word a book may say), `src/palette.js` (the book's
colours), `src/painted.js` (an entity's shapes, from its painting),
`src/drawn-line.js` (an arrow drawn on a painting) and `src/scene.js` (a scene
as its things stand; and what a shape is, written down). The engine reads no
file of the older engine, and a test holds that.

## The record

Every page of the record says near its top whether it is current or history
(`test/record.test.mjs` holds that, and this list). These are current:

- `docs/particle-blocks.md`: the design in plain words. Section 0 is the
  formula.
- `docs/particle-blueprint.md`: the engine as it is built.
- `docs/particle-shape.md`: where each rule lives: the processor's copy is the
  specification, the card's the implementation.
- `docs/particle-consistency.md`: everything that does not yet fit, and the
  plan now being built.
- `docs/particle-design-2.md`: the whole design on one page.
- `docs/particle-names.md`: a plan for the engine's names, not yet approved.
- `docs/particle-ledger.md`: Craig's decisions, in his words.
- `docs/particle-studio.md`: the running record of what was built.
- `docs/particle-3d-paths-and-surfaces.md`: 3D surfaces, mounted 2D objects, directed paths, and camera design.
- `docs/particle-creative-edges-and-rules.md`: living catalog of entity types, traits/decorators, pairwise snapping, and game-engine rules.

Every other `docs/particle-*.md` page is history: how something was reached,
or a design that was built. The blueprint says what is true now.
