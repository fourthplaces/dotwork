# Transition Lab

Particle transitions done the way particle engines do them, to compare with our engine's own (the
wind and its rivers). Not our engine: it borrows only the shapes from `packages/particle-shapes`
(`described.js`) and does the rest as a particle engine does. See the note at the top of
`index.html`.

Eleven ways across.

The first three are SIMULATED, as a particle engine's are (Craig, 29 November: "is this what particle engines
use?? ... transitions look very jagged ... No cutting corners please"): wind, swirl and flow. Every particle
has a place and a speed, kept on the card (transform feedback), and each step is pushed by the air and by a
pull to its new place. The air is a field of curl noise, made once and kept as a block of numbers (a 3D
texture), as an engine's vector field is; over it a wind in gusts, or a whirl. What the wind carries off goes
out and is born again upwind. Each particle is drawn out along the way it goes. These three cannot be asked
for a moment out of order: they must be run.

The other eight are formulas of time, or (spring) a simulation on the processor: morph, noise, wipe, explode,
vortex, spring, dissolve, fall.

If the pictures of a change come too slowly, the next change shows a quarter fewer particles ("?all" stops
that). "?pairs=neighbours" pairs particles by where they are; as it is, they are paired by chance, as a
particle engine pairs them.
Partners are matched by position (neighbours stay neighbours) or by chance.

Run: `python3 playground/demos/serve.py`, then `/transition-lab/`. `?n=` sets how many particles.
`node bundle.mjs <folder>` packs it to stand alone.

HOW IT IS DRAWN (29 November, after looking at a change picture by picture: "?clock" makes no picture but when
`lab.tick(ms)` asks for one). Each particle is a soft round of light with no edge, never smaller than three
dots of the canvas. The light is added up on a sheet with no top to how bright a dot may be (RGBA16F), a glow
is laid over it (the picture made smaller and spread, twice), and it is then brought under what a screen can
show by how bright it is and not colour by colour, so a crowd keeps its colour. Before this the particles were
hard-edged dots and dashes that went white where they crowded, and at rest one picture differed from the next
six times as much as now.

single.mjs writes the page as one file, with the shapes inside it, to hand to someone.
