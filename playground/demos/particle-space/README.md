# Particle Space (an experiment, 29 Nov 2026)

Craig: "I want to see how YOU would do this from scratch ... different particle engine, free rein ... all the ways
particles can be expressed in a 3D space ... different movements, different motions."

A different engine, in one file (`index.html`, WebGL 2), with one idea: **a particle is a seed and a formula.** Each
particle carries four random numbers (and, for the maple, its place on a tree grown in code: limbs, then dots on them,
each leaf a dozen dots that fall together). Its place, colour, size and strength are worked out on the graphics card
from those and the time, by the formula of the form it is showing. Nothing is remembered between frames, so any moment
is shown directly (the bar scrubs), and 46,000 to 80,000 particles cost little. A change of form is the same particle
worked out both ways and mixed, each setting off at its own moment, so any form follows any other.

Thirty-five forms, by kind of motion: maple (wind, falling leaves, from a seed, embers, seasons), flock, orbit (galaxy,
atom, ringed planet, dark star), spiral (whirlwind, double helix), gravity (fountain, rain and rings), wave (sea,
shell, pond, flag), drift (smoke, snow globe), path (attractor, knot, harmonograph, one-sided ribbon), burst
(fireworks, a breath), travel (hills, stars), field (magnet), pulse (heartbeat), growth (flower), light (northern
lights, fireflies), creature (jellyfish), lattice (crystal).

A new form is one `else if` in the vertex shader's `form()` and one line in `FORMS`.

## Second batch

Seventy-three motions now. Added: three pieces of overlapping circles, six more for the maple, and water, fire, weather, creatures, orbits, shapes, words and places. Also: Trails (the page dims instead of clearing, so paths stay), tap to send a ripple through the particles, pinch or wheel to come closer, and Shuffle.
