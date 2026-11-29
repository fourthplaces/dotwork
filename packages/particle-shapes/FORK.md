# particle-shapes: a fork of particle-engine

An experiment (29 November 2026). A copy of `packages/particle-engine`, with three things added.
The engine itself is not touched by any of this.

1. **A painting said in words** (`src/described.js`). A form may say its painting where it would
   name one: `{ "shape": "torus knot", "winds": 2, "loops": 3 }`. The shape is made by formula into
   the same rows of numbers a painted one has, so the rest of the engine holds it, turns it, strokes
   it and carries it on the wind as it does any painting. Shapes: ball, ring, torus, torus knot,
   double helix, galaxy, whirlwind, atom, flock, shell.
2. **Flows** (`src/flows.js`). A form's `flows` are each dot's own motion in space, after it is
   placed: orbit, torus, wander, wave, twist, pulse. One sum, written side by side for the processor
   (`flown`) and for the card (`FLOWN`). Up to three on a form.
3. **A shape by its sums** (`src/formula.js`). The shapes `curve` (sums of `t`) and `surface` (sums
   of `u` and `v`) take their places as sums in words: `"across": "cos(3 * tau * t)"`. A sum is read
   sign by sign and never run as code.

4. **Glow** (`src/painter.js`). The painter may be told `glow` (how strong, 0 is none) and
   `glowWide` (how many times wider than the dot), and they turn while it plays:
   `painter.set('glow', 0.8)`. Every ribbon is painted a second time as its light, added so that a
   crowd of dots keeps its colours.

5. **Styles** (`src/styles.js`). The painter wears a style, by name or as its words:
   `painter.wear('ink')`. A style is the painter's alone (the mark a dot is painted as, how it lies
   on what is there, the ground, colour, glow, trails): painted, glow, luminous, neon, long
   exposure, stardust, bokeh, bubbles, pointillist, ink, watercolour, chalk, blueprint, ember,
   moonlight, phosphor, mosaic, prism, deep.
6. **More shapes**: `earth` (its land from `src/land.js`, Natural Earth's public-domain outlines as
   a small grid), a `galaxy` as one is seen, a designed `maple` (tiers of leaf pads, every leaf
   five points), an `atom` with three equal crossing rings.
7. **Solid** (a form's `solid: true`): the half of a thing turned away is not seen, so the far side
   of the earth does not show through. On the card only.

8. **Other ways across a change** (`src/river-kinds.js`, `src/turn.js`). A change's `river` may
   be `straight` (no river: every dot straight to its place, a morph) or `burst` (thrown out into
   a cloud, then gathered). The demo book names four manners: wind, morph, burst, swirl.
9. **Finer dots, and more of them.** The demo page asks for three times a page's dots (`?more=`),
   and a dot may be as small as a third of a screen-dot across.

Seen working: `playground/demos/described-shapes` (run `python3 playground/demos/serve.py`, open
`/described-shapes/`). Its tests: `test/described.test.mjs`.

Not done: the card-against-processor check pages have not been run for flows, and it has only been
looked at in a headless browser.
