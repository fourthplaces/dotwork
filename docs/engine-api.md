# The engine in code: a first sketch

> **Superseded.** This describes the engine as it was designed before the evening of 20 November 2026. What was built is different: see [engine.md](engine.md), the rules of the game. Kept for the record.

*20 November 2026. A proposal to iron out, not a decision. Nothing here is
built. It follows the rules in [engine.md](engine.md) and replaces the
notation in [engine-format.md](engine-format.md), which is out of date.*

## The choice of form

A book is **one plain document** (JSON). It is not a new language with its
own syntax. Reasons:

- The studio stores it and the AI writes it. Both are easier and safer with
  plain data that can be checked against a schema.
- There is no clock and no sequence in the engine, so there is nothing for a
  language to express that data cannot: a scene is a state.
- TypeScript types describe the document, so mistakes are caught before
  anything runs.

The document has three parts: **molecules**, **entities**, **scenes**.

This document is the **output** of the studio, not what the author edits.
The studio keeps the doodle and the AI's reading of it, and works this
document out from them (see "Three layers" in
[particle-studio.md](particle-studio.md)). The engine sees only this.

```ts
type Book = {
  molecules: Record<string, Molecule>
  entities:  Record<string, Entity>
  scenes:    Record<string, Scene>
}
```

## Molecules

A molecule has a colour, or things going into it, and nothing else.

```ts
type Molecule = {
  color?: string                 // used only while nothing goes into it
  of?: Record<string, number>    // what goes into it, and how many of each
}
```

```json
{
  "molecules": {
    "water":  { "color": "#6FB7FF" },
    "green":  { "color": "#7FD68A" },
    "ember":  { "color": "#FF8A4C" },
    "earth":  { "color": "#C9A36B" },

    "leaf":   { "of": { "green": 2, "water": 1 } },
    "wood":   { "of": { "earth": 2, "ember": 1 } },
    "branch": { "of": { "leaf": 3, "wood": 1 } },

    "zipper": { "color": "#B89CFF" }
  }
}
```

- The names are labels. The engine knows none of them.
- `of` wins over `color`. A molecule may keep both; the colour comes back
  if `of` is emptied.
- A molecule with no `of` is one particle of its own kind.
- `of` may not loop. Loading a book whose molecules loop is an error.

## Entities

An entity is a thing with a permanent identity: its key. It says what it
is made of, what shape it keeps, and how it behaves.

```ts
type Entity = {
  like?: string                  // start from another entity's definition
  from?: string | string[]       // what it came from, for continuity
  of: string                     // the molecule it is made of, unless a stroke says otherwise
  weight?: number                // more or fewer particles than its size alone gives (default 1)
  shape: Shape
  show?: 'bound' | 'split' | 'sorted'   // default 'bound'
  behaviour?: Behaviour
}

// A shape is the doodle: the lines and curves the author drew.
type Shape = {
  strokes: Stroke[]
  skin?: string                  // points from a picture the AI made, fitted to the strokes
}
type Stroke = {
  points: Point[]                // a line, or a Bezier curve through these points
  closed?: boolean               // a closed stroke encloses an area (mist, a sea, a crown)
  width?: number                 // how far from the stroke its particles may sit
  of?: string                    // painted in a different molecule from the rest
}

type Behaviour = {
  hold?: number          // 0 loose .. 1 fixed to its place
  runs?: number          // 0 still .. 1 fast along its strokes
  heaviness?: number     // -1 rises .. 0 hangs .. 1 falls
  catch?: number         // 0 ignores wind .. 1 swept along
  restlessness?: number  // 0 steady .. 1 jittery
  heat?: number          // 0 cold .. 1 burning          (proposed)
  move?: { sway?: number; flap?: number; drift?: number; swell?: number }
  rides?: string         // another entity it is carried by
  blocks?: boolean       // flow goes round it
}
```

```json
{
  "entities": {
    "river": {
      "of": "water",
      "shape": { "strokes": [ { "points": [[0.0, 0.6], [0.4, 0.55], [1.0, 0.7]], "width": 0.08 } ] },
      "behaviour": { "hold": 0.2, "runs": 0.5, "catch": 0.3 }
    },

    "boat": {
      "of": "wood",
      "shape": { "strokes": [ { "points": [[0, 0], [0.03, -0.01], [0.06, 0]] } ], "skin": "boat" },
      "behaviour": { "hold": 0.9, "rides": "river", "blocks": true }
    },

    "tree": {
      "of": "leaf",
      "shape": { "strokes": [
        { "points": [[0, 0], [0, 0.3]], "of": "wood" },
        { "points": [[-0.1, 0.3], [0, 0.5], [0.1, 0.3]], "closed": true }
      ] },
      "behaviour": { "hold": 0.8, "move": { "sway": 0.2 } }
    },
    "tree-2": { "like": "tree" },
    "tree-3": { "like": "tree" },

    "person": {
      "of": "earth",
      "weight": 2,
      "shape": {
        "strokes": [
          { "points": [[0, 0.1], [0, 0.3]] },
          { "points": [[-0.05, 0.25], [0.05, 0.25]] },
          { "points": [[0, 0.1], [-0.04, 0]] },
          { "points": [[0, 0.1], [0.04, 0]] },
          { "points": [[0, 0.33], [0.02, 0.35], [0, 0.37], [-0.02, 0.35]], "closed": true }
        ],
        "skin": "person"
      },
      "behaviour": { "hold": 0.85 }
    },

    "bird": {
      "from": "boat",
      "of": "wood",
      "shape": { "strokes": [ { "points": [[-0.04, 0], [0, 0.02], [0.04, 0]] } ], "skin": "bird" },
      "behaviour": { "hold": 0.85, "move": { "flap": 0.6, "drift": 0.3 } }
    }
  }
}
```

- **One kind of shape: strokes.** (Craig, 20 November.) The bones are the
  lines and curves the author doodled. A river is one stroke its
  particles run along. A stick person is five strokes its particles hold
  to. A closed stroke encloses an area. What makes one a flow and another
  an object is behaviour (`runs`, `hold`), not a different kind of shape.
  The simple forms (point, line, ring, grid) are strokes too.
  *(Later the same day Craig decided that for a generated object the AI
  fits the bones and the doodle is only a reference. See "The doodle is
  a reference, not a template" in
  [particle-studio.md](particle-studio.md). This point is not yet
  rewritten.)*
- **A skin dresses the strokes.** Asked to make the stick person look like
  a person, the AI makes a picture, turns it into points and fits them to
  the strokes. The strokes still carry it: move a stroke and the skin
  goes with it. Without a skin, particles gather along the bare strokes.
- **No particle counts.** The engine works out how many particles each
  entity gets: in proportion to the size of its shape (the length of its
  strokes and the area they enclose), times its `weight`, within what the
  device can carry. `weight` is the author's only say: this thing matters
  more, or less.
- **The knobs are the behaviour numbers.** The engine has no knobs special
  to a person or a tree. The AI may choose which few to put in front of
  the author for a given entity.
- **Behaviour is only here.** Two entities made of the same molecule may
  behave quite differently.
- `like` copies a definition. Each entity still has its own identity, so
  five trees are five entities.
- `from` is what the engine uses, when the old entity is gone and the new
  one appears, to turn one into the other.
- Positions are in the scene's own units, 0 to 1 across the view.
- Every number is 0 to 1 (heaviness -1 to 1). What each number means in
  practice cannot be known until things move.

## Scenes

A scene says which entities are there, where, and anything about them
that differs here. It also says the fields and how bright the ether is.

```ts
type Scene = {
  ether?: number                          // 0 black .. 1 bright
  arrive?: number                         // seconds to get here
  tempo?: number                          // 0 slow .. 1 quick
  fields?: Field[]
  entities: Record<string, Placement>     // keyed by entity
}

type Placement = {
  at?: Point; scale?: number; turn?: number; depth?: number
  shape?: Shape                           // redrawn for this scene only
  show?: 'bound' | 'split' | 'sorted'
  behaviour?: Partial<Behaviour>          // differs in this scene only
  without?: string[]                      // parts left out in this scene
}

type Field =
  | { wind: { toward: Point; strength: number; gusts?: number } }
  | { gravity: number }
  | { swirl: { at: Point; strength: number } }
  | { pull: { at: Point; strength: number } }
  | { plane: { y: number; strength: number } }
```

```json
{
  "scenes": {
    "valley": {
      "ether": 0.15,
      "fields": [ { "wind": { "toward": [1, 0], "strength": 0.2, "gusts": 0.4 } } ],
      "entities": {
        "river":  {},
        "boat":   { "at": [0.3, 0.58] },
        "tree":   { "at": [0.2, 0.3] },
        "tree-2": { "at": [0.7, 0.25], "scale": 0.8 },
        "tree-3": { "at": [0.85, 0.3], "depth": 0.6 }
      }
    },

    "only-the-river": {
      "ether": 0.05,
      "entities": {
        "river": { "shape": { "strokes": [ { "points": [[0.1, 0.9], [0.5, 0.5], [0.9, 0.2]], "width": 0.12 } ] } }
      }
    },

    "over-the-mountains": {
      "arrive": 4,
      "entities": {
        "bird": { "at": [0.5, 0.2] }
      }
    }
  }
}
```

Nothing in a scene says how to get there. Going from `valley` to
`only-the-river`, the trees and boat are simply not listed, so the engine
lets their particles go. Going on to `over-the-mountains`, the bird came
from the boat; the boat is long gone, so the bird draws wood from wherever
wood now is.

## The engine

```ts
const engine = createEngine(canvas)

engine.load(book)                 // checks the book; throws on a bad one
engine.show('valley')             // go to a scene; particles travel there
engine.show('only-the-river')     // may be called at any moment, mid-travel
engine.still('valley')            // be there at once, with no travel
engine.report()                   // counts, frame time, colour of everything
engine.dispose()
```

That is the whole surface. A host (the mini studio, a storybook) decides
*when* to call `show`: for instance, when the telling reaches a marked
word.

## The first build, as a book

The smallest thing worth watching. It has no behaviour and no fields, so
it tests only molecules, binding and splitting, and travel.

```json
{
  "molecules": {
    "water": { "color": "#6FB7FF" },
    "green": { "color": "#7FD68A" },
    "ember": { "color": "#FF8A4C" },
    "everything": { "of": { "water": 1, "green": 1, "ember": 1 } }
  },
  "entities": {
    "dots": { "of": "everything", "shape": { "strokes": [ { "points": [[0.5, 0.5]] } ] } }
  },
  "scenes": {
    "ether":  { "ether": 0.6, "entities": {} },
    "point":  { "entities": { "dots": { "show": "bound" } } },
    "lines":  { "entities": { "dots": { "show": "sorted", "shape": { "strokes": [
                 { "points": [[0.3, 0.2], [0.3, 0.8]] },
                 { "points": [[0.5, 0.2], [0.5, 0.8]] },
                 { "points": [[0.7, 0.2], [0.7, 0.8]] } ] } } } },
    "ring":   { "entities": { "dots": { "show": "split", "shape": { "strokes": [
                 { "points": [[0.5, 0.2], [0.8, 0.5], [0.5, 0.8], [0.2, 0.5]], "closed": true, "width": 0 } ] } } } }
  }
}
```

The same entity is redrawn in each scene, so the same particles go from
the point to the lines to the ring.

## Open

1. **A closed stroke: outline or filled?** A ring is a closed stroke with
   particles on the line; a crown of leaves is a closed stroke with
   particles inside it. Above, `width: 0` stands for "on the line". It
   wants a clearer word.
2. **How the engine shares particles out.** Size times weight is the
   idea. The actual sum, and what happens when a scene wants more of a
   molecule than the book has, is not written.
3. **Parts.** A stroke may be painted in its own molecule (the tree's
   trunk). The studio also has entities inside entities (a river with a
   boat). `rides` covers the boat. Whether nesting is needed in the
   document as well is not clear.
4. **`from` across a gap.** The bird came from a boat that left two scenes
   ago. Whether that should still mean anything.
5. **Skins.** `"skin": "boat"` points at points made from a picture. Where
   those live in the document, and how they are fitted to strokes, is not
   decided.
6. **Units.** Everything is 0 to 1 until something moves.

## What this sketch does not yet cover

Checked against everything asked for in the design conversations.

**Missing from the document:**

- **The view.** Nothing says where the reader is looking from: following
  a journey, zooming into a tree, turning a shape round. A scene has no
  camera.
- **Three dimensions.** Points are flat pairs. A ball, a cube, or a flat
  sheet that folds into one cannot be written.
- **Entities inside entities.** A tree with a river in it with a boat on
  it. Only `rides` exists.
- **Words as a shape.** Dropped when shapes became strokes. Letters would
  have to be turned into strokes.

**Present but thin:**

- **Heat.** One number. Fire, smoke and steam depend on a hot particle
  cooling and being let go, which is proposed and unreviewed.
- **Sudden things.** An explosion or a crashing wave is a moment, and a
  scene is a state. The nearest is a scene whose state is "scattered".
- **Hopping, walking.** `move` has sway, flap, drift and swell. A rabbit
  hopping then falling is two scenes with two shapes.

**Deliberately left out (see engine.md):** particles following each
other, piling up or sticking; stopping at a surface (rain landing, water
over a ledge); streaks.
