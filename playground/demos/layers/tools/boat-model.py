#!/usr/bin/env python3
"""THE SAILING BOAT AS ONE MODEL, built from its one painting, so that it can be looked at from every side.

    python tools/boat-model.py out-boat/boat-points.npz        (run from demos/layers)
    python tools/model-to-views.py --points out-boat/boat-points.npz paintings-boat-views.js --const BOAT_VIEWS --views 16

Craig, 22 November: "I want you to render different views. Do the sailboat in isolation ... Like you're taking a
picture from all different angles."

Two ways were tried first. Painting each side from its own doodle gave a different boat each time (other sails,
another mast). A model made from the painting by a service came back as the painting on a thin card: right from the
painted side, blank from the other, a sliver from the end. A flat painting gives a flat model.

So the boat is built here, by hand, as a shape: a hull that comes to a point at the bow and ends square at the stern, a
deck, a mast, and its two sails set a little off the boat's middle line as sails are. EVERY POINT OF IT TAKES ITS
COLOUR FROM THE PAINTING (out-starry/boat.png), from the place on the painting that it is seen at from the side. So
from the side it is the painting; and from anywhere else it is that same paint on the boat's own shape.

It writes the boat's surface as points with their colours. Lengths are in boat-lengths; x runs from the bow (which is
on the left in the painting) to the stern, y is up, z is across the boat. Needs numpy and opencv."""
import sys
import numpy as np, cv2
out = sys.argv[1]; rng = np.random.default_rng(11)
paint = cv2.imread('out-starry/boat.png').astype(np.float32); PH, PW = paint.shape[:2]
# WHERE THE BOAT IS IN ITS PAINTING (in the painting's own pixels, 1024 by 768: read off the doodle it was painted from).
BOW, STERN, DECK, KEEL, MAST, MAST_TOP = 250, 790, 520, 640, 500, 105
L = STERN - BOW; S = PW / 1024      # one boat-length in pixels; and the painting's size against the doodle's
def colour(px, py): return paint[np.clip((py * S).astype(int), 0, PH - 1), np.clip((px * S).astype(int), 0, PW - 1)]
pts, cols = [], []
def add(x, y, z, c): pts.append(np.stack([x, y, z], 1)); cols.append(c)
unit = lambda px: (px - (BOW + STERN) / 2) / L; up = lambda py: (DECK - py) / L
# THE HULL. How wide it is at each place along it: nothing at the bow, widest a little behind the middle, three fifths
# of that at the stern. And how deep: its keel comes up to the deck at the bow, and half way up at the stern.
BEAM = 0.17
half = lambda u: BEAM * np.minimum(1, (u / 0.5) ** 0.75) * (1 - 0.4 * np.clip((u - 0.6) / 0.4, 0, 1) ** 1.5)
keel = lambda u: DECK + (KEEL - DECK) * np.minimum(1, np.minimum(u / 0.12, 0.45 + (1 - u) / 0.24))
n = 150000; u, v, side = rng.random(n), rng.random(n), np.where(rng.random(n) < 0.5, -1.0, 1.0)
py = DECK + (keel(u) - DECK) * v ** 0.85; px = BOW + L * u
add(unit(px), up(py), side * half(u) * (1 - v ** 2.2), colour(px, py))
# THE DECK, and THE STERN (which is flat, and as wide as the hull is there).
n = 40000; u, t = rng.random(n), rng.random(n) * 2 - 1; px = BOW + L * u
add(unit(px), up(np.full(n, DECK - 3.0)), t * half(u), colour(px, np.full(n, DECK + 6.0)) * 0.55 + np.array([60, 110, 150], np.float32) * 0.45)      # the hull's own paint, turned toward wood
n = 12000; v, t = rng.random(n), rng.random(n) * 2 - 1; py = DECK + (keel(np.ones(n)) - DECK) * v
add(unit(np.full(n, STERN - 2.0)), up(py), t * half(np.ones(n)) * (1 - v ** 2.2), colour(np.full(n, STERN - 14.0), py))
# THE MAST: a thin round post.
n = 9000; h, a = rng.random(n), rng.random(n) * 2 * np.pi; py = DECK + (MAST_TOP - DECK) * h
add(unit(np.full(n, MAST + 0.0)) + 0.008 * np.cos(a), up(py), 0.008 * np.sin(a), colour(np.full(n, MAST + 0.0), py))
# THE SAILS. Each is a flat triangle of cloth in the painting. On the boat it is swung a little off the boat's middle
# line, about the edge it is fastened by: the large one about the mast, the small one about its own front edge.
def sail(corners, hinge_px, swing_degrees, count):
    a, b, c = (np.array(p, np.float64) for p in corners); r1, r2 = np.sqrt(rng.random(count)), rng.random(count)
    p = (1 - r1)[:, None] * a + (r1 * (1 - r2))[:, None] * b + (r1 * r2)[:, None] * c; off = (p[:, 0] - hinge_px) / L; s = np.radians(swing_degrees)
    add(unit(np.full(count, hinge_px + 0.0)) + off * np.cos(s), up(p[:, 1]), np.abs(off) * np.sin(s), colour(p[:, 0], p[:, 1]))
sail([(515, 480), (760, 480), (515, 140)], 515, 26, 90000)      # the large sail, behind the mast
sail([(320, 480), (485, 480), (485, 200)], 485, 18, 50000)      # the small sail, before it
P, C = np.concatenate(pts), np.concatenate(cols)
np.savez_compressed(out, points=P.astype(np.float32), colours=C.astype(np.float32))
print(f'the boat: {len(P)} points; it is {np.ptp(P[:, 0]):.2f} long, {np.ptp(P[:, 1]):.2f} tall, {np.ptp(P[:, 2]):.2f} across')
