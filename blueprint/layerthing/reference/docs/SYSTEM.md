# The whole system

How LayerThing, the pantry and roots-art fit together, and what each is for. The
table in each repo's README is the short version; this is the long one.

LayerThing and roots-art are published repos. The pantry is a local repo for now
and is not published; this page describes it.

## What we are making

Pictures for stories, at volume, that look made by hand and not generated.
Doing that well takes two different kinds of work:

- **Finding a look.** Slow, by hand, one picture at a time, a designer and
  Claude turning dials until it is right.
- **Using a look many times.** Fast, in bulk, across hundreds of stories, with
  a way to score what comes out.

One tool can't be good at both, so there are two, with a shelf between them.

In the designer's words: "LayerThing is unbounded exploration → Roots Art is mass
market paperback printing of the look, where it can be retitled, colored, modified
within known sweet spots of params."

Our reading of that, which sets the contract between the two:

- **In LayerThing anything can change.** Code, dials, ranges, the idea itself.
- **In roots-art the look is fixed.** The press may do three things to it:
  give it new words (text slots), give it new colours (ink slots), and move its
  dials inside their sweet spots. Nothing else.
- **So a sweet spot is a promise.** It is the range the look's author has checked
  and stands behind. A value outside it is exploration and belongs upstream.

roots-art is the printing press. In letterpress days the press did not care which
typeface was locked into it, because every piece of type was cast to the same
height. roots-art is like that: it holds no look work and has no opinion about a
look. It runs any look that meets its standard, and the standard is written down
in roots-art's `docs/CONTRACT.md`.

What roots-art does: a story arrives with a headline and source images. roots-art
finds the design recipes whose slots fit that copy, fills them, and prints through
the one chosen.

| | LayerThing | pantry | roots-art |
|---|---|---|---|
| In short | The bench where a look is made | The shelf of approved looks | The press that prints any approved look in bulk |
| Job | Develop a look and approve it | Hold approved looks, each with a release number | Run any look that meets its standard across many stories, and score the results |
| Runs as | A Mac app, with a socket and MCP for Claude | Files | A render queue and a review studio |
| Works on | One look, a few fixed inputs | | Many stories, many looks |

## The five places

| Place | Holds | Never holds |
|---|---|---|
| **layerthing** | The app, the engine, the web bridge, the CLI and MCP, and the spice drawer of basic primitives | Looks, ingredients, model weights |
| **pantry** (local for now, not published) | Approved ingredients, one folder each, with a release number | Raw material, unlicensed code, model weights |
| **roots-art** | The press: it runs approved ingredients across many stories, and knows nothing about any one look. Pins a pantry commit | Look work, ingredient source, photos, renders |
| Look development (local, never pushed) | Looks in progress, raw material, study of other people's work | |
| Model weights (local, never pushed) | One folder per model | Code |

Look development and model weights stay off every remote for plain reasons: they
hold licensed fonts and photos, reference material, and gigabytes of renders.
None of it is needed to run or review the published repos.

## How work moves

```
look development  →  LayerThing's board  →  pantry release  →  roots-art in bulk
   (local)              (approve)            (versioned)         (many stories)
                                                                      │
                             scores: which ingredients hold up  ◄─────┘
```

1. **A look starts in look development.** It is a folder: `look.json` and the
   code that draws it. It pulls spices from LayerThing by name.
2. **It is refined on LayerThing's board.** The designer and Claude change
   dials, states and code until it meets the bar on a few fixed inputs.
3. **It is approved.** Today that is the designer's decision, made outside the
   app. An approve step in the app is not built.
4. **It is released into pantry.** `layerthing export` writes a copy that runs
   with no app and no spice drawer. That copy goes in `releases/<n>/`.
5. **roots-art uses the release.** It pins a pantry commit and loads the
   release. It never needs LayerThing's source.
6. **Scores come back.** roots-art records which ingredients hold up across
   many stories. Reading those scores in LayerThing is intended and not built.

## What the pantry will hold

Nothing has been released yet. These are the kinds of ingredient in development,
described by what they do.

| Kind | What it is | Examples in development |
|---|---|---|
| Print processes | A finishing pass that takes a picture and prints it the way a real process would | Risograph with two to four drums, offset, screen print, letterpress, relief and woodblock, cheap inkjet, thermal receipt, worn sticker |
| Surfaces and materials | A field a look can sample for height, direction or tone | Paper fibre and tooth, woodgrain, gouge marks, folds and creases, wear, glass |
| Fields and patterns | A picture made from rules, with no photo | Flow lines around an obstacle, stripes along a winding path, halftone fields |
| Lettering | Systems that draw type as shapes, each with named families and dials | Display lettering generators |
| The eye | Checks that score a picture before a person looks | Craft checks (legibility, collisions, contrast, margins), a taste model trained on the designer's own yes and no, a ranker that sorts candidates before they are drawn |

What the print processes share, and why they are worth a common contract:

- **Physical units.** The sheet is measured in millimetres, so grain and dots stay
  the same real size at any canvas size.
- **Screens that degrade gracefully.** A screen finer than a pixel draws as its
  mean tone, so there is no moiré.
- **Inks as films.** Each ink is a translucent film over paper, with a real
  separation step that decides which ink carries what.
- **Each plate moves on its own.** Shift and twist per plate give misregistration.
- **Dot gain.** Both the optical kind and the kind that happens on press.

## Who writes where

| | layerthing | pantry | roots-art |
|---|---|---|---|
| The LayerThing side | writes | writes | reads scores |
| The roots-art side | reads nothing at run time | reads | writes |

The direction is one way. LayerThing is upstream; roots-art depends on pantry
and never on the app.

## Words

[NOUNS.md](NOUNS.md) is the draft that turns these words into contracts: what each
refers to, what exists today on each side, and what is open.

| Word | Means |
|---|---|
| Look | One idea: its dials, states, inputs and the code that draws it |
| Spice | A small shared file of functions (noise, hashes, halftone) that a look pastes in by name. Ships with LayerThing |
| Ingredient | A whole look that has been approved and released into the pantry |
| Release | One numbered, standalone export of an ingredient. Never edited |
| Design recipe | A composed picture with slots for a story's headline and images. Designed upstream, as look work. roots-art matches stories to recipes by their slots and prints through the one chosen. Whether a recipe ships inside an ingredient or beside it is open |
| Slot | A place in a design recipe for something a story brings: a headline, an image, a credit |
| The standard | What a look must provide to run on the press: roots-art's `docs/CONTRACT.md` |

## What "approved" means

An ingredient enters pantry when:

1. The designer approved it on LayerThing's board.
2. Every line is ours, or is used under a licence that allows it, with the
   licence and credit kept in `PROVENANCE.md`.
3. It passes `layerthing check`.

## What is not settled

- **One look using another as a part.** Today an ingredient is a whole look.
  A finishing pass applied on top of another look needs a design.
- **What roots-art renders with.** Chrome (WebGL2) or Metal. An ingredient
  lists the outputs it has, so either answer works with this layout.
- **Image inputs.** A Metal canvas in LayerThing cannot take a photo yet, so
  photo finishes are developed as web looks for now.
- **The release step.** By hand today; a command is not built.
- **Where recipes finally live.** Every recipe is still mid-development, so today
  they all sit in look development. A finished recipe is look work, so it does
  not belong in roots-art. Whether it ships inside an ingredient or beside it
  here is open.
