# The particle game

*20 and 21 November 2026.* The clean version. Open `index.html`.

## This is the playground

Craig asked for "a space to edit this engine if we ever want to, like a
little bit of a playground ... so that we can continue to keep this
decoupled from any work that we do from here on out." This folder is it.

- **The engine is `game.js` and nothing else.** It needs no other file
  here: give it a universe and a scene and call `step`. It draws
  nothing, and knows no particular shape.
- **The page is where it is played with.** Sliders for the settings that
  are worth turning by hand, a scene for each thing the rules can do,
  and a panel showing what the universe holds and how each shape's count
  was worked out.
- **To try a change to the rules,** edit `game.js` and reload. To add a
  scene, write it in a file of its own and add one line to
  `all-scenes.js`. To change how it looks, edit `draw.js`. They do not
  reach into each other. Then run `node tools/check.js`.
- **Anything built from here on should use `game.js`, not copy it or
  change it for its own ends.** A studio, a scene file, a storybook: each
  hands the engine a universe and a scene. If one of them needs the
  engine to behave differently, that is a change to the rules, to be
  tried here first and written into [engine.md](../../engine.md).

Everything in `../particles-3d/` was exploration: one page that grew by
dozens of patches in a night while the rules were being worked out. This
folder is the same thing written again from the rules alone, as a check
that the rules are enough, and as something tidy to build on.

It is in a few files, so that what is a rule and what is not can be told
apart at a glance.

**The engine**

| File | What it holds |
|---|---|
| `game.js` | **The rules, and only the rules.** The eight parts of "The rules of the game" in [engine.md](../../engine.md), each marked where it is carried out. It draws nothing and knows no particular shape. Every number the rules leave open is in one list at the top, `NUMBERS`, with what it does. |
| `draw.js` | **How it is shown.** Round dots and distance. A different way of drawing would leave every particle where it is. |
| `camera.js` | **Where it is watched from.** It eases between views and stops. It moves no particle. |
| `scene-file.js` | **Reads a scene written as plain data.** A shape is written in one of three ways: as dots, as a simple form, or as a stream along a forking arrow. This is the join between whatever makes scenes and the engine. |

**The scenes**

| File | What it holds |
|---|---|
| `scenes.js` | The universe (which colours there are) and the first scenes, written as code. |
| `scene-files.js`, `picture-scene*.js`, `doodle-scene.js` and the other `*-scene.js` files, `experiments.js` | Scenes written as plain data, by hand or by an AI. |
| `doodle-models.js` | Dots from 3D models of four people. |
| `all-scenes.js` | **The one place every scene is joined up**, into `ALL` (the universe) and `SCENES` (the list). |

**The page and the check**

| File | What it holds |
|---|---|
| `index.html` | The page: the list of scenes with its filter, the sliders, and the loop. Nothing in it decides how anything behaves. |
| `tools/check.js` | Plays every scene with no screen and fails if anything throws or breaks a rule that can be counted. Run `node tools/check.js`; it takes a few minutes. It cannot say whether a scene looks right. |

A shape says only what it is for, how dense it is, how to choose one of
its points, and where that point is; and, if things run along it, an
arrow with a speed. It never says how many points it has. The game works
that out from its density and the space it takes up.

## A scene as a file

A scene can now be plain data instead of code. This is the join between
whatever makes scenes (an author, an AI, the picture pipeline) and the
engine. `scene-file.js` reads one; the form is set out at the top of
that file. In short:

```json
{ "particles": {
    "water": { "label": "water", "color": "#6FB7FF" },
    "fur":   { "label": "fur", "of": { "snow": 2, "earth": 1, "water": 1 }, "color": "#C09B7E" } },
  "scenes": {
    "riverbank": { "label": "By the river", "shapes": [
      { "id": "river", "label": "the river", "density": 0.6,
        "particles": ["water"],
        "dots": [[-1.1, 0.5, 0.02, 0]],
        "arrow": { "path": [[-1.15, 0.5, 0], [1.15, 0.55, -0.1]], "speed": 0.25 } } ] } } }
```

- **A shape is dots, plus a line if it runs.** The dots say where it
  is, each tagged with which particle it is for. They do not say how
  many particles it has; the game still works that out. An arrow is a
  drawn line and a speed, and each dot is carried along the line keeping
  its place beside it, in a frame that turns with the line.
- **Ids and labels** (Craig: "key IDs that we define that we pass
  around, like variable names", with "the label something that you can
  easily edit"). Every particle, scene and shape has an id, chosen once
  and never changed, and every reference is by id. A label is what a
  person reads and can be edited at any time; nothing refers to it.
  `sceneFile.check` reports any id that is referred to and not there.

**Is it expressive enough?** Tested by writing four of the hand-coded
scenes out as a file (`tools/export-scenes.js` makes `scene-files.js`)
and playing each both ways:

| Scene | In code | From the file |
|---|---|---|
| Rabbit by a river | 2,397 points, 95% full at 10 s | 2,374 points, 95% |
| Clouds drifting | 3,334 points, 83% | 3,150 points, 82% |
| Wind over grass | 5,953 points, 79% | 6,486 points, 78% |
| Rainbow spirals | 4,435 points, 86%, speed 0.457 | 5,167 points, 85%, speed 0.457 |

They fill the same and run at the same speed, including round the
spirals, which was the doubtful case. The counts differ a little where
one coded shape became several in the file (eight wind lines, six spiral
arms): each is now measured for space by itself. The file scenes are in
the playground beside the coded ones, marked "from a file". The file is
563 KB for four scenes; nearly all of it is dots.

What a file cannot say, because the rules do not have it either: a
shape that moves itself, anything about timing between scenes, and
depth for dots that came from a flat picture.

## A scene written by an AI from a picture

Craig wondered "if, given a picture, an AI can come up with a 3D scene
with the particle world we just created". Tried once.

An AI cannot write thousands of dots, so the scene file gained **forms**:
in place of dots a shape may say `"form": "blob"` (or `mound`, `ground`,
`blades`, `column`, `band`) with where and how big, and the dots are
made from that. They are described at the top of `scene-file.js`.

A fresh AI, which had seen nothing of this project, was given one
picture (a generated meadow: a hare on bare earth, a small fire, grass,
a sliver of water, pale sky), the list of particles, the six forms, and
how the space is laid out. It wrote `picture-scene.js`, which is in the
playground exactly as it came back: fourteen shapes.

- **The layout is right.** Hare upright in the middle on a patch of
  earth, fire to its right and slightly nearer, grass in three patches,
  water in the near left corner, a cloud above and a low rise far off.
  It gave near and far their own depths without being told what was
  where.
- **It chose sensible densities** (hare and sticks 1, grass 0.8 to 0.9,
  water 0.6, cloud 0.4, the far rise 0.35) **and gave arrows to the two
  things that move**, the flame rising and the stream.
- **The things themselves are crude.** The hare is a column of tan dots
  with a suggestion of a head and ears; nobody would call it a hare
  without being told. The fire has about 80 particles and hardly shows.
  Six forms are enough to say where things are and not what they look
  like.
- It said what it could not express: the hare's pale belly and dark
  eye, and the blur of the near grass. It was unsure whether the water
  moves.

So: an AI can lay out a scene in this world from a picture, with depth,
density and arrows, and cannot give things their look from forms alone.
That fits the two kinds of thing already found: a thing with a look
should get its dots from the picture; the AI's part is where it goes,
what it is made of, how dense it is, and what runs.

**Tried next: the AI's layout, with the hare from a 3D model.**
`picture-scene-with-hare.js` is the same scene with one change. The
AI's four shapes for the hare are replaced by dots from a 3D model made
from the same picture, scaled to the height the AI gave its hare and
put where the AI put it. It plays as "AI layout, hare from a 3D model".

- It runs: 11,983 of 12,139 points filled after 15 seconds, no errors.
- The hare has depth. Turned to either side it is still an upright
  animal, not a flat cut-out.
- It is thin: about 1,200 particles, because count is density times
  space and the hare is small in this scene. The ears do not stand out
  from the head.
- Its feet are lost in the grass and the bare earth around them.
- The placing was done by hand, from the AI's own numbers. The AI was
  not asked where the hare is in the picture, which is what cropping it
  for a model would need.

Whether it reads as a hare is for Craig to say by eye.

## What the rewrite showed

It ran the first time it was tried, and every scene of the old page that
was carried over fills as it did there. So the parts (seven, then) are enough to
build from. Writing it also showed where the old page had gone beyond
them:

- **Two rules did nothing and are gone.** *Prefer* (a particle on its
  way turning to a nearer well) and the tie-break in *Full* (two
  particles reaching one well). Since each particle picks a well nobody
  else has picked, neither could happen. Nothing changed when they were
  left out.
- **The special cases are gone.** The ether now puts every particle
  close to the well that asked for it, so points on an arrow and points
  far away are no longer treated differently.
- **No count is chosen or capped by hand.** A shape can supply as many
  points as it is asked for. Only the budget thins a scene.
- **Looseness is gone.** How far a particle settles from its well comes
  from the shape's density and nothing else.
- **One clause had to be added to a rule.** Drag is measured against
  the well's own motion. Without it, a particle carried by an arrow
  trails too far behind ever to arrive. It is now part of *Attract*.

What is still not the rules, and is listed plainly in `NUMBERS`: how
fast attraction grows, how quickly an unwanted particle comes apart, how
far a well reaches, how density turns into spread, pull and faintness,
and how many particles go to a unit of space. These are settings. The
rules say that such things happen, not how much.

Two shortcuts remain in `game.js` for speed, and are marked there: the
"nearest" well is looked for close by first and then among a handful
from anywhere, and the books are done every third step.

## Tried and taken out: stiffness

For a few hours this had an eighth part, in which wind pushed the
particles of grass, trees and clouds, each giving way by its stiffness.
It worked, and Craig took it out once wandering was in: every particle
already moves, and that is simpler. Its record is in
[engine.md](../../engine.md), and its code in the commit "Stiffness: the
eighth part of the rules".

## Added since: wandering

A settled particle is never inert: it roams a little around the spot
where it settled, each point's in its own way, and farther for a less
dense shape. It is part of *Attract* in `game.js`. A **Wander** control
on the page scales it.

## Against the old page

| | Old (`particles-3d/flow.html`) | Here |
|---|---|---|
| Landscape, points | about 32,000 (mountains and land capped by hand) | 30,000 (the budget; nothing capped) |
| Landscape, one frame | about 17 ms | about 11 ms |
| Cloud from nothing, full | about 26 s at its density | 4 s |
| Rabbit, then cloud | fills, exact count | fills, exact count |

The old page is kept as it was, and tagged in git as
`exploration-flow-page`.
