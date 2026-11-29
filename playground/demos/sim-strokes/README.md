# Simulated strokes

A transition made as a particle engine makes one (a simulation with a few knobs: duration, stagger, turbulence,
and a kind of air: flow, wind or swirl), with every particle drawn as a stroke along the way it has come.

Where it came from: the page is the transition lab as another model rewrote it for Craig on 29 November 2026
(his copy: prototypes/transition-lab/transition-lab.html), with a fixed step of 120 a second, exact curl noise,
coherent pairing and release, and light added up and shown as a film camera would. Craig, of that way of making
a transition: "no tweening ... more like how a particle engine might do it"; and of the fork's page whose dots
are strokes: "this is honestly the best one".

What is added here: the simulation never stops (at rest it only says where each particle stands); every third
step where every particle is is kept, nine of them; and a particle is a ribbon through those, widest and
brightest at its head. "Draw" in the panel sets strokes against points. "Streak" is how far back a stroke reaches.

It is one file and takes from nothing. "?clock" makes no picture but when `lab.tick(ms)` asks for one.

Not done: the engine itself (packages/particle-shapes) keeps nothing from one picture to the next, so a
simulation cannot yet feed its painter. That is the real work if this is the way.
