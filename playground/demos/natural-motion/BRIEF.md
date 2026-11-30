# The boat and the gull: transitions that still look wrong

This folder is a complete, standalone copy of a working preview. Nothing is fetched from outside it.
The ask is to make the scene-to-scene transitions look right. Everything else on the page is liked as it is.

## Run it

ES modules do not load from `file://`, so serve the folder:

```
cd boat-and-gull
python3 -m http.server 8000
# open http://localhost:8000/index.html
```

Top row of buttons: the six scenes. Tap one to change scene. Bottom row: switches (forces, bones, brush, even
dots), a **change** picker with fourteen kinds of transition, and **knobs** (sliders).

Useful address words: `?scene=boat, near` (opening scene), `?way=winding` (transition kind), any knob by its id
(`?onward=0`, `?longest=0`, `?seen=1`, `?trail=0.1`), `?processor` (work on the CPU instead of the graphics card),
`?clock` (time stands still; step it yourself with `window.page.step(ticks)`, 60 ticks a second with `?rate=60`).
`?clock` plus screenshots is how to look at a transition frame by frame.

## What it is

A picture made only of dots (dabs of paint), in the style of Van Gogh's Starry Night: a night sky, three waves, a
boat and a gull. `shapes/` is the engine (plain ES modules, no build step, no dependencies). `data.js` is the book
(scenes, entities, transitions) and the paintings as dots: it is 2 MB of numbers, do not read it whole.
`index.html` is the page: it lays forces and knobs over the book and runs the show.

What is liked and should stay:
- The painted look: flat opaque brush strokes, dabs (dots that are not round), every dot one size however near a
  thing is, far things faded by colour and not by transparency. No blur anywhere. No translucent paint.
- The sea at rest: real swell, each dot circling as wave trains pass, paint running along each wave.
- The boat riding that same water, and the gull's wings with bones.
- Motion that feels natural (what a body does under a force) and not like a tween.

## The problem, in the owner's words

- "Can we look at transitions? They need a bit of love."
- "Still looks off. Looking at the waves they should be moving in the direction they're heading. Is there a
  force that detects this?"
- "the waves all just lift away"
- After two attempts at it: "oof, still very bad. Still lifting. Are we trying to force this work? What's going
  on?"

To see it: open `?scene=boat, near`, pick a change (try `winding`, which is a fixed kind; `wind` picks a kind at
random each time), tap `gull, lifting`. The sea's paint rises off the water and flies up into the gull.

## Why it happens

The transition rule is: paint that is free in the scene being left is reused to build the scene being come to.
In `shapes/change.js`, pairing goes in four steps (`paired`):

1. `theSame`: a dot that is the same place of the same thing in both scenes is not touched (the sky, here).
2. `hersInAnotherForm`: a thing shown in another form of itself keeps its dots (gull lifting to gull gliding).
3. `grownOfItself`: a thing with more dots in one scene than the other grows them out of itself.
4. `theRestByRiver`: **everything else that is free is paired by chance with a free place in the other scene and
   flies there** along a "river" (a curved path, `rivers.js`). What cannot be paired fades out where it is, or
   drifts a little (`whatIsLeftOver`, kinds `goes` and `comes`).

Step 4 is the cause. Going from the boat to the gull, the waves and the boat are free and the gull needs dots, so
sea paint is given places in the gull. The gull is in the sky, so the sea lifts. This is by design: an early
direction for the engine was "the particles turn into wind" and get reused. It no longer matches what is wanted.

## What was tried today, and why it did not fix it

All of these are still in the code, each on a knob, and all can be turned off:

- **longest stroke** (`shapes/painter.js`, style word `longest`): a stroke is painted no longer than so many of
  its own widths. Before this, paint in flight was drawn as long thin hairs. This helped the look of paint in
  flight but does not change where it goes.
- **seen in flight** / **flight stroke**: how visible, and how long a trail, travelling paint has.
- **onward** (`shapes/change.js`, word `onward`, see `HEADING`, `headedAt`, and its use in `waysAndTimes`): at
  the tap each dot's own heading is read, and its path is bent to set out along that heading before curving to
  its target. Paint that only leaves drifts off along its heading. The owner's verdict: "still very bad. Still
  lifting." It bends the start of the same trip; the destination is still the gull.

An earlier attempt at "melting" dabs into each other with a screen-space pass was removed as blurry. Do not bring
back anything blurred.

## Where I think the answer is (not built, not confirmed by the owner)

Stop reusing one thing's paint for another thing. Let each thing leave and arrive as itself:

- The sea leaves as a sea: its paint keeps running the way it is heading and runs out (or the waves roll off or
  sink), and it arrives the same way.
- The boat and the gull leave and arrive whole, moved as bodies (sail off, fly in), not dissolved into specks
  and not built out of the sea.
- Only a thing that is in both scenes changes in place, as it does now.

In code that means changing or replacing step 4 above, and giving `goes`/`comes` dots of one thing a shared
motion. But this is one reading. You are free to disagree and to solve it another way entirely, including
replacing how a transition works. The owner has said the engine is "just a starting point" and that he wants the
real technique, not an imitation of its look ("No cutting corners").

## How a transition is put together (reading order)

- `shapes/turn.js`: `pageTurn` turns a manner (duration, river kind, knobs) into one `change`.
- `shapes/change.js`: made once, at the tap. `atTheTap` (both scenes as they stand), `paired` (which dot goes to
  which), `waysAndTimes` (each dot's path, start time and duration). The result is a record, `made`.
- `shapes/change-at.js`: where every dot is at a tick, from that record alone (CPU).
- `shapes/card-change.js`: the same thing on the graphics card (GLSL). **Everything is written twice and must
  agree.** A change that only alters what the record holds (as `onward` does) needs no shader work.
- `shapes/line.js`: how a dot gets from its A end to its B end; a path is a Bezier through "asides".
- `shapes/rivers.js`, `river-kinds.js`: the kinds of path.
- `shapes/strokes.js`, `card-strokes.js`: a dot is drawn as the trail of its own recent motion.
- `shapes/painter.js`, `styles.js`: how a stroke is painted (WebGL2). The look lives here only.
- `shapes/scene.js`, `flows.js`, `standing.js`: a scene at rest (swell, swings, bones).
- `shapes/said.js`: everything a book may say, with every word documented in its opening comment.

One rule runs through the engine: any moment can be worked out from the tick alone. Nothing is stepped or
remembered between frames, so any tick can be jumped to. Keeping that is preferred. Breaking it is allowed if it
is what makes transitions right, as long as you say so plainly.

In the page, `told()` in `index.html` is where the picked change and its knobs are handed to the show, and
`natural()` is where forces are laid over the book.

## Honest limits of this preview

- It has only ever been checked in headless Chromium with software rendering, never on a real phone or GPU.
- The boat's fit to the water and the gull's wing joints were measured by hand for these scenes.
- In the full repository five engine tests fail from before this work (line lengths, one described shape, one
  rule about asking the machine the time). They are not part of this problem.

## The full repository

This folder was packed from branch `claude/project-thread-yd9vpx`: the page is `playground/demos/natural-motion`
(`node bundle.mjs <folder>` packs it), the engine is `packages/particle-shapes` (`npm test` there). In the
repository the page is served with `python3 playground/demos/serve.py 8650` at `/natural-motion/index.html`.
