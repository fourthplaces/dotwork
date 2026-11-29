# @dotwork/particle-game

Pictures made of particles. A scene is written as painted layers, played by
a few rules, and changed into the next scene by a wind.

**This is the OLD engine, set aside on 24 November 2026.** The storybook is now
shown by the new engine, `packages/particle-engine`. This one is kept, and still
plays the older pages, but it is not being worked on.

It is one package with one way in. What it does and how it looks were settled on the winds playground
(`playground/demos/winds`) on 21 November.

## What it is, in one paragraph

A picture is about 48,000 particles. Each is a colour. A scene says where
its things are and what they are like; the particles go there. Nobody says
how many particles a thing has or where each one goes: that comes out of
the rules. To change the picture you show another scene, and the particles
travel to it, each along a route the wind gives it. What stays under the
same id keeps its particles; everything else lets go and is reused.

## Using it

```js
import { createStage, WINDS } from '@dotwork/particle-game';

const stage = createStage(canvas, [valley, sea, stars]);   // every scene that will be shown
stage.show(valley);            // the first picture
stage.run();                   // keep it playing
stage.show(sea, 'swirl');       // later: the next picture, and the wind it comes by
```

In a page without a bundler, load `dist/particle-game.global.js` with a
script tag; everything is on one name, `particleGame`.

A page says **what** is shown and **by which wind**. It says nothing about
how.

## The parts

| Part | What it is | Where it is written |
|---|---|---|
| The rules | Particles, shapes, attraction, death, the ether, arrows, density, swing; and a journey between scenes | `playground/demos/particle-game/game.js`, described in `docs/engine.md` |
| A scene | Painted layers standing in depth: each a painting made into dots, with what it does (runs along a line, sways, lies back like ground, makes way for another) | `layers.js` |
| A wind | A change of scene: the lines the particles travel by, and the order they set out in | `winds.js` |
| The drawing | Every particle a dab of paint, painted by the graphics card (WebGL 2), every dab at once | `draw-card.js` |
| The same drawing, by the browser | The same picture, line by line and about four times slower. Used where the card cannot draw | `draw.js` |

The package is built from those files. They stay where the demo pages
and the engine's check use them; `node build.mjs` joins them and adds the
stage. `node build.mjs --check` says whether the built files are up to date.

The journey between scenes is a pure function, `journey`, at the top of
`game.js`. It is tested alone:
`node --test packages/particle-game/test/journey.test.mjs`.

Everything the engine remembers is one object (`game.state`), which
`game.save()` copies and `game.load(saved)` puts back. That nothing is
kept anywhere else is tested:
`node --test packages/particle-game/test/state.test.mjs`.

## The stage

`createStage(canvas, scenes, wants?)` gives:

| | |
|---|---|
| `show(scene, by?)` | Shows a scene. `by` is a wind's id, or a wind; left out, the settled wind. |
| `run(each?)` | Keeps it playing. `each(seconds)` is called once before every picture, with the seconds that go by in it (the rules may take them in up to three steps), for a page that moves things itself. |
| `scene(scene, some?)` | A scene, or some of its layers, as the game wants it: its entities (every layer is one) and their shapes. |
| `showScene(made, by?)` | Shows what `scene` made, with anything a page has put with it. What is in the next scene too is taken there by the game, with its paint. |
| `shapes(scene)`, `showShapes(shapes, by?)` | A scene's shapes on the page, with no frames said, and showing such shapes. For a page that only wants to look. |
| `fit()` | Fits the scene to its canvas again. |
| `set(name, value)` | Turns one settled value while it plays. One marked *made* below cannot be turned: it says so. |
| `took` | How long a step of the rules and a picture have been taking, in thousandths of a second. |
| `settled`, `game`, `view` | What is settled here; and the engine and the drawing themselves, for looking. |

## What is settled

Each value was settled by eye on the playground. A page gets all of them
without asking. (`wants` may override any, by the same names; a playground
does, a book should not.)

All but seven may also be turned while it plays, with `set`. Those seven
decide what the stage is made of, and are marked *made*.

`settledFrom(location.search)` reads any settled number from a page's
address, by its name (`?flow=0.3&journey=3`), to give to `createStage`:
for trying things by eye, the same way on every page.

| | Value | |
|---|---|---|
| `budget` | 48000 | *made.* the most particles a scene may have |
| `amount` | 2.5 | how many particles for the paint there is |
| `closeness` | 0.2 | how far from their places particles settle |
| `wandering` | 0.3 | how much a settled particle roams |
| `flow` | 1 | how fast paint runs along its lines: 1 as each line says, 0.5 half as fast |
| `sway` | 1 | how fast things swing: wings, a boat's rocking, strokes that slide |
| `apart` | 1.6 | *made.* how far apart in depth a scene's layers stand |
| `colours` | 64 | *made.* one palette for every scene of a book |
| `journey` | 2 | seconds a journey between scenes takes, and so how quick a change is: a wind's waits are shares of it |
| `fade` | 1 | how much of a particle is lost to sight on its way: all of it. It fades out as it leaves and comes up again where its place is |
| `leaves` | 0.3 | seconds paint takes to go out of sight when it leaves the place it was, whether it is to be used again or not |
| `comes` | 0.33 | seconds paint takes to come up once it is in its place, after a journey or new |
| `away` | `fade` | how paint goes that nobody has a place for, when a wind does not say: `fade` (it goes out where it is), `dust` (each its own way, slowly), `rise`, `fall`, `scatter` |
| `wind` | `ribbons` | the wind a change comes by, if it names none |
| `dab` | 0.7 | a particle is a dab of paint |
| `size` | 0.6 | how large |
| `sizeAt` | 495 | the size of picture `size` was settled at (pixels to one unit of the scene). On a smaller picture, as on a phone, a dab is smaller by the same share |
| `fewer` | 1 | *made.* how much a smaller picture has fewer particles: 1, by the share its size is of `sizeAt`; 0, not at all |
| `fewest` | 0.3 | *made.* the least share of its particles a small picture is left with |
| `deep` | 1 | how much a dab's size follows how far off it is: full perspective. (0: hardly at all) |
| `turned` | 0 | how far round the view is turned, in turns of a circle. Straight on, as a book is read |
| `tilted` | 0 | how far the view is tipped up or down, the same way. Level |
| `longest` | 6 | the longest a moving dab is drawn, in its own widths |
| `drawing` | `card` | who paints: `card` (the graphics card) or `canvas` (the browser). Either paints the very same dabs. Where the card cannot, the browser does |
| `bright`, `strong` | 2, 1.65 | *made.* every colour brighter and stronger |
| `dark` | 1 | how much darker things are further back (not in a scene that shows depth by haze) |
| `fill` | 0.96 | how much of its canvas a scene fills |
| `nearby` | 0.08 | how close to its place a new particle is put |
| `sight` | 0 | how near its place a travelling particle must be to be seen (0: seen all the way; a journey has its own fade) |
| `pickAtOnce` | 5000 | how many particles pick their new place in one step of a change |

## What you give is not changed after

A painting, a layer's lines, a palette: once given to a scene they are
taken as they are, for good. What is made from them is kept, and is
true only while they are as they were.

- **Lines** (`arrows`) are fixed when first given, all the way down:
  moving a line or adding one afterwards is refused at once. Say a new
  array of lines for a new shape.
- **Paintings and palettes** are known by which they are, not by what
  is in them. Do not write into one after giving it: nothing can tell.
- What is made is kept with the palette it was made for
  (`layersFile.share`), and let go with it.

## Which settings take effect when

- **When the stage is made** (*made* in the table): they decide how
  many particles there are and what colours. `set` refuses them.
- **At once**: everything about the drawing, and `flow`, `sway`,
  `closeness`, `wandering`, `dark`, `fill`; and `sight`, `nearby`,
  `pickAtOnce`, which the game goes by from its next step.
- **At the next change of scene**: `wind`, and `amount` (a scene
  already shown keeps the particles it has). `journey` and `fade` are
  for journeys that begin after.

## What this does not do yet

Said plainly, so that nothing is taken for more than it is.

- **A thing that the next scene says is denser or fainter becomes so
  at the tap**, not over a time.
- **A layer that makes way for another** (`under`) does so for where
  the other WILL stand, worked out when the scene is shown. It is
  right for one that stays where it is; for one that moves, it is the
  place it is going to.
- **A stroke is a particle's last 20 steps**: half as long on a screen
  that draws twice as often.
- **Paint is laid in forty slices of depth, far to near.** Within a
  slice the order is by colour and strength, not by depth.
- **Haze is density**: a far layer in a hazy scene has fewer
  particles, more loosely held, not only fainter ones.
- **Two painters, one picture.** What is painted is decided once
  (`dabs.js`); the graphics card and the browser each paint the same
  dabs. They soften a dab's edge each in their own way, so they are
  not the same to the last pixel.

## The engine itself

`stage.game` is the engine, for a page that wants more than the stage
gives. Only `show` and `step` change what it remembers.

| | |
|---|---|
| `show(scene, wind?)`, `step(seconds)` | Shows a scene; moves everything on by so long. |
| `fits(scenes)` | Says every scene that will be shown, before the first. How much paint each thing has is then settled once for them all, so a thing has as many particles in every scene it is in. The stage does this. |
| `save()`, `load(saved)` | A moment, whole: put back into a game showing the same scene, it goes on exactly the same. |
| `tally()` | How things stand: places, how many are full, particles, and at the last change how many stayed (`kept`) and how many places stood untouched (`stood`). |
| `stroke(p, most)`, `strokeAt` | Where a moving particle has just been, for a drawing to lay its dab along: how long, and the places half way back and at its end. |
| `tune({ ... })` | Changes any of the engine's numbers, by name (`NUMBERS` in game.js lists them, each with what it does). A name there is no number of is refused; so are `budget` and `spare`, which are settled when the game is made. |
| `pace`, `swinging`, `amount`, `closeness`, `wandering`, `strength`, `growth`, `thickness` | Dials: each multiplies something over the whole scene. Set by assigning. |
| `showing` | When the engine shows a following scene by itself, it does so through this: the stage gives it the clock, so that the work takes no time in the picture. |

## What a shape may say

A scene is entities and shapes. A layer makes both for you. A shape made
by hand says `id`, `of` (its colour), `spot` and `at` (its points), and
may say:

| | |
|---|---|
| `entity`, `form` | What it is part of, and which picture of that it is. Paint stays with its entity; another `form` is another picture of the same thing, and its paint shifts to spots near it. |
| `inside` | A name for what it is inside. Said the same in the next scene, with as many points, it is left exactly as it stands: only its entity is given somewhere to go. Left out, it is made again. Layers say it for you. |
| `density`, `space`, `whole` | How present it is; the space it takes up; and that it is not thinned when the budget is short. |
| `arrow`, `swing` | That its points run along a line, or swing about one. |

## The rules of a change of scene

These hold under every wind. A wind only chooses the route and the order.

1. **Who goes where** is the engine's: a free particle takes the nearest
   free place of its colour, or of any colour, turning to it.
2. **A stroke keeps its heading.** One that is moving prefers a place ahead
   of it, and its route does not double back when its place is ahead of
   it. (One whose place is behind it must turn.)
3. **A particle on a journey is on its curve.** It sets out at the speed it
   has and arrives at the speed its place has.
4. **A stroke is the path its particle has just travelled**: laid back
   along the places it really was. It bends exactly as its path bent, and
   cannot leap.
5. **Only what is on a path is drawn out.** What is carried by its shape, or
   is at rest, is a dot.
6. **It turns colour as it travels**, not where it stood.
7. **It fades on the way and comes back.** Faded means nearer the ground's
   colour. Nothing is see-through.
8. **Paint is laid from the back of the scene to the front.**

## The winds

Five, by id: `ribbons`, `rising`, `swirl`, `two_eddies`, `one_stroke`.
Each is plain data. To make another, copy
one in `winds.js`, give it a new id, change its numbers, and build.

## What it is not

- **Not finished.** The journey between scenes is still marked a trial in
  the engine (`path`), with open faults written in `docs/particle-studio.md`.
- **Not the older packages.** `@dotwork/particles` and
  `@dotwork/stage` are earlier work with another engine. This does not
  use them or replace them.
- **Not the oil paint.** That look, and the earlier drawing made for it
  (`paint.js`), are not in this package.
- **No words.** It makes pictures. The book's words are the author's.

## Known limits

- **Speed.** On a desktop the drawing takes 2 ms a picture at rest and 6 ms
  through a change; the rules take 9 to 18 ms and are now the larger part.
- **Phones.** Made to run on them (it falls back where there is no WebGL 2,
  and comes back if the phone takes the graphics card away), but not yet
  tried on one. How many particles a phone should be given is open.
- **Scenes come with their paintings.** A scene needs its dots, made from an
  illustration by `playground/demos/layers/tools/paintings-to-dots.py`.
