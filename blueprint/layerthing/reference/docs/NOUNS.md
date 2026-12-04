# The nouns

**Draft for review.** Nothing here is built as written. It says which words
LayerThing and roots-art must agree on, what each one refers to, how each maps to
what exists today, and what is still open.

The goal: both sides work from a small set of nouns and the contracts between
them, so new kinds of work are new data and not a rewrite of the core.

## The eight shared nouns

| Noun | What it is | Refers to |
|---|---|---|
| **Look** | The thing that draws: its dials, states, inputs and outputs | Spices, by name |
| **Dial** | A named value with a type, a range, a default and a sweet spot. The sweet spot is the part of the range the press may use | |
| **Spice** | A small file of shared functions a look pastes in by name | Other spices |
| **Ingredient** | A look that has been approved, with a release record | One look |
| **Release** | One numbered, standalone copy of an ingredient. Never edited | One ingredient |
| **Design recipe** | A composed picture with slots for a story's copy | One or more ingredients; its slots |
| **Slot** | A place in a design recipe for something a story brings: a headline, an image, a credit | An input of an ingredient's look |
| **Story** | What fills the slots: a headline and source images | |

```
Spice ◄── Look ◄── Ingredient ◄── Release
                       ▲
                       │ uses one or more
                 Design recipe ──► Slot ◄── filled by ── Story
```

How a look draws (a web page, Metal, WebGL2) is a field on the look, its
`outputs`, and not a noun. A new way to draw is a new output kind.

Nouns that belong to one side only stay in that side's contract. A render, a
session and a score are roots-art's. A board, a canvas and a page are LayerThing's.

A seed is a dial on both sides: a string, and the only source of randomness.
roots-art keys each use as the seed plus a purpose, and records what the dice
picked for every render, so a score points at the values that made the picture.

## What exists today

| Noun | In LayerThing | In roots-art |
|---|---|---|
| Look | `look.json` (`layerthing.look`, version 1), fully specified in [CONTRACT.md](CONTRACT.md) | Not used by name |
| Dial | Part of `look.json`: number, bool, color, choice, seed | A recipe has its own dials in `recipe.json`: base values, plus named variants laid over the base. A variant can be marked as calibration, meaning it copies one reference and never goes on stories |
| Spice | `Spices/`, in Metal, GLSL, WGSL and JS | None. Recipes share look-side helper code (a shader runner, canvas helpers, photo placement) that is spice-like and separate from LayerThing's spices |
| Ingredient | A folder layout in the pantry, provisional. None released | Docs only |
| Release | `layerthing export` writes the standalone copy. No release command | A lock file is planned |
| Design recipe | Nothing | A design recipe and its drawing code in one folder, with no separate ingredient: a JS module (`STAGES`, `accepts`, `prepare`, `render`) and a `recipe.json`. Recipes are look work and live in look development, not in roots-art |
| Slot | `inputs` of kind `image` on a look, parsed and not run. No text input | Not declared. Each recipe's `accepts` hard-codes what it takes, from a story's photo kinds (person, people, animal, object, scene), cutout quality and whether a face was found. A headline is not used for matching yet |
| Story | Nothing | A folder of photos plus a small file: the headline, and for each photo its kind, cutout quality and face. Model steps add a cutout and face landmarks |

So the words agree in prose and not yet in code. Three gaps matter most:

1. **Nothing says a design recipe is made of ingredients.** Today a recipe and its
   drawing code are one thing. Splitting them is what would make a look reusable
   across recipes.
2. **Slots have no data shape.** A look's `image` input is the nearest thing.
3. **An ingredient is only a folder convention.**

## Rules that keep the core stable

These already hold in LayerThing and are proposed for every shared noun.

- **Every file says what it is.** A `format` and a `version` at the top.
- **Unknown keys survive.** A reader keeps keys it doesn't know and writes them
  back, so a newer file passes through an older build unharmed. This is the
  extension point; no noun needs a separate bag for extras.
- **New keys are optional. Renamed keys keep the old name as an alias on read.**
- **References are by name and release number,** never by path on someone's disk.
- **A noun owns only its identity and what it refers to.** How a thing is drawn or
  run sits behind a `kind` field, so a new kind is data.

## What the press may change

A released look is fixed. roots-art may retitle it, recolour it, and move its dials
inside their sweet spots. That makes three things part of every ingredient's
contract:

| The press may | Needs from the look | Today |
|---|---|---|
| Retitle | Text slots, with the lengths they handle | No text dial or input |
| Recolour | Colour dials marked as inks | Colour dials exist; none is marked |
| Vary within sweet spots | A sweet spot on every dial the press may move, checked by the look's author | Sweet spots are optional and nothing checks them |

A dial with no sweet spot is one the press must leave at its default.

## Open questions

Read these with "What a redesign must keep" in [ARCHITECTURE.md](ARCHITECTURE.md): the
app stays native, native canvases and on-device models stay first class, and an
abstraction has to earn its place.

1. **Composition.** When a design recipe uses two ingredients, how do they
   combine: one draws over the other's output, one feeds the other an image, or
   layers with blends? Nothing on either side does this. It is the main question,
   and it decides what an ingredient's inputs and outputs must be.
2. **Where a design recipe lives.** It is look work, so not in roots-art. Inside
   an ingredient, beside ingredients in the pantry, or its own kind of release?
3. **Slots and inputs.** Is a slot just a look input with more detail (count,
   kinds of subject, needs a cutout, text length), or its own thing that maps onto
   inputs?
4. **One dial vocabulary.** Recipes carry their own dials and named variants.
   Do they become look dials and sweet spots, or stay a second layer on top?
   Named variants and the calibration mark have no equivalent in `look.json`.
5. **Shared helper code.** Recipes share look-side helpers that overlap with
   spices. One drawer, or two?
6. **Where the shared definitions are kept.** Proposed: this repo, since
   LayerThing is upstream, with roots-art pinning a copy. Whether they are written
   as JSON Schema, and whether both sides validate against them, is undecided.
7. **What roots-art needs from an ingredient.** Fourteen asks, listed in
   [../ROADMAP.md](../ROADMAP.md). Several are really questions about this page.
