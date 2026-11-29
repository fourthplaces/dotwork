#!/usr/bin/env python3
"""THE BOOK'S PAINTINGS, MADE INTO THINGS IN SPACE. Run from this folder:  python3 make-data.py

Reads the Starry Night paintings in ../layers/out-starry and the gull in ../layers/out-bird/side-starry.png, and
writes data.js: for every particle its place on its thing, its colour, and which actor it belongs to.

  sky, clouds   a painting keeps its strokes: every dab is three dots in a row, lying the way the brush went there.
                The sky is hung on a dome (and once more, mirrored, behind us); the clouds on a nearer one.
  sea           the three wave paintings laid down flat as the water, row behind row, to the horizon.
  boat          the hull, deck, mast and two sails built as a shape (after ../layers/tools/boat-model.py); every point
                takes its colour from the boat painting, from the place it is seen at from the side.
  gull          a whole bird built as a shape: body, neck and head, beak, eyes, tail, legs, and two wings with their
                feathers; every point takes its colour from the gull painting in the same way. Three gulls.

Needs numpy and Pillow."""
import base64, json, math
import numpy as np
from PIL import Image, ImageFilter
rng = np.random.default_rng(11)
L = '../layers/'
def load(p): return np.asarray(Image.open(L + p).convert('RGB'), np.float32)
def blur(a, r):
    k = np.exp(-0.5 * (np.arange(-int(3 * r), int(3 * r) + 1) / r) ** 2); k /= k.sum(); a = np.pad(a, len(k) // 2, mode='edge')
    a = np.apply_along_axis(lambda m: np.convolve(m, k, 'valid'), 0, a); return np.apply_along_axis(lambda m: np.convolve(m, k, 'valid'), 1, a).astype(np.float32)

WHO = dict(sky=0, clouds=1, sea=2, boat=3, gull_a=4, gull_b=5, gull_c=6, lamps=7)
P, C, W = [], [], []          # place (x, y, z, part), colour, who
def put(who, xyzw, col): P.append(np.asarray(xyzw, np.float32)); C.append(np.clip(np.asarray(col, np.float32), 0, 255)); W.append(np.full(len(xyzw), WHO[who], np.float32))

def dabs(img, count, rows=(0.0, 1.0), dark=40.0, power=0.6, reach=5.0):
    """Scatter dabs over a painting's paint: more where it is light, none where it is the dark of the page.
    Gives, for three dots per dab, the place in the painting (0..1) and the dab's colour."""
    H, Wd = img.shape[:2]; lum = img @ np.array([0.3, 0.59, 0.11], np.float32)
    gy, gx = np.gradient(blur(lum, 1.5)); jxx, jyy, jxy = blur(gx * gx, 5), blur(gy * gy, 5), blur(gx * gy, 5)
    way = 0.5 * np.arctan2(2 * jxy, jxx - jyy) + np.pi / 2          # along the stroke, not across it
    sat = img.max(2) - img.min(2); w = np.clip(np.maximum(lum, sat * 1.3) - dark, 0, None) ** power
    r0, r1 = int(rows[0] * H), int(rows[1] * H); w[:r0] = 0; w[r1:] = 0
    idx = rng.choice(H * Wd, count, p=(w / w.sum()).ravel()); ys, xs = np.divmod(idx, Wd)
    a = way[ys, xs]; col = img[ys, xs]; k = np.array([-1.0, 0.0, 1.0])
    px = (xs[:, None] + rng.random((count, 1)) + np.cos(a)[:, None] * k * reach).ravel(); py = (ys[:, None] + rng.random((count, 1)) + np.sin(a)[:, None] * k * reach).ravel()
    return px / Wd, py / H, np.repeat(col, 3, 0)

# ---------------------------------------------------------------- THE SKY: the painting above its village, once before us and once, mirrored, behind
sky = load('out-starry/sky.png'); u, v, col = dabs(sky, 13000, rows=(0, 0.72), dark=55)
back = rng.random(len(u)) < 0.42                                   # fewer behind us
xx = np.where(back, 1.45 - u, u - 0.55)                            # the turn round the dome, in half-turns
put('sky', np.stack([xx - 0.45, 1 - 2 * (v / 0.72), np.zeros_like(u), np.zeros_like(u)], 1), col)

# ---------------------------------------------------------------- THE CLOUDS
cl = load('out-starry/clouds.png'); u, v, col = dabs(cl, 3600, dark=95, power=0.8)
back = rng.random(len(u)) < 0.4
put('clouds', np.stack([np.where(back, -u, u) * 2 - np.where(back, -1, 1), 1 - 2 * v, back.astype(np.float32), np.zeros_like(u)], 1), col)

# ---------------------------------------------------------------- THE SEA: the wave paintings laid flat, near to far
R, TW, TD = 4.7, 4.7, 1.57
rows = [('wave-near', 0.30), ('wave-near', 0.30), ('wave-mid', 0.33), ('wave-mid', 0.33), ('wave-far', 0.42), ('wave-far', 0.42)]
for r, (name, top) in enumerate(rows):
    img = load(f'out-starry/{name}.png'); u, v, col = dabs(img, 2700, rows=(top, 1.0), dark=38, power=0.55, reach=6)
    vv = (v - top) / (1 - top); vv = np.where(r % 2 == 0, vv, 1 - vv)       # every other row turned over, so the rows meet
    side = rng.random(len(u)) < 0.5; x = np.where(side, u, -u) * TW; z = -R + (r + 1 - vv) * TD
    lum = col @ np.array([0.3, 0.59, 0.11], np.float32) / 255
    keep = x * x + z * z < R * R
    put('sea', np.stack([x / 5, lum, z / 5, np.zeros_like(u)], 1)[keep], col[keep])

# ---------------------------------------------------------------- THE BOAT (after tools/boat-model.py)
paint = load('out-starry/boat.png'); PH, PW = paint.shape[:2]
BOW, STERN, DECK, KEEL, MAST, MAST_TOP = 250, 790, 520, 640, 500, 105; BL = STERN - BOW
def colour(px, py): return paint[np.clip(py.astype(int), 0, PH - 1), np.clip(px.astype(int), 0, PW - 1)]
unit = lambda px: (px - (BOW + STERN) / 2) / BL; up = lambda py: (DECK - py) / BL + 0.2      # the keel sits a little under the water
bp, bc = [], []
def add(x, y, z, c, part=0): bp.append(np.stack([x, y, z, np.full(len(x), part, np.float64)], 1)); bc.append(c)
BEAM = 0.17
half = lambda u: BEAM * np.minimum(1, (u / 0.5) ** 0.75) * (1 - 0.4 * np.clip((u - 0.6) / 0.4, 0, 1) ** 1.5)
keel = lambda u: DECK + (KEEL - DECK) * np.minimum(1, np.minimum(u / 0.12, 0.45 + (1 - u) / 0.24))
n = 7600; u, v, side = rng.random(n), rng.random(n), np.where(rng.random(n) < 0.5, -1.0, 1.0)
py = DECK + (keel(u) - DECK) * v ** 0.85; px = BOW + BL * u; add(unit(px), up(py), side * half(u) * (1 - v ** 2.2), colour(px, py))
n = 1900; u, t = rng.random(n), rng.random(n) * 2 - 1; px = BOW + BL * u
add(unit(px), up(np.full(n, DECK - 3.0)), t * half(u), colour(px, np.full(n, DECK + 6.0)) * 0.6 + np.array([150, 110, 60], np.float32) * 0.4)
n = 600; v, t = rng.random(n), rng.random(n) * 2 - 1; py = DECK + (keel(np.ones(n)) - DECK) * v
add(unit(np.full(n, STERN - 2.0)), up(py), t * half(np.ones(n)) * (1 - v ** 2.2), colour(np.full(n, STERN - 14.0), py))
n = 700; h, a = rng.random(n), rng.random(n) * 2 * np.pi; py = DECK + (MAST_TOP - DECK) * h
add(unit(np.full(n, MAST + 0.0)) + 0.008 * np.cos(a), up(py), 0.008 * np.sin(a), colour(np.full(n, MAST + 0.0), py))
def sail(corners, hinge_px, swing, count, part):
    a, b, c = (np.array(p, np.float64) for p in corners); r1, r2 = np.sqrt(rng.random(count)), rng.random(count)
    p = (1 - r1)[:, None] * a + (r1 * (1 - r2))[:, None] * b + (r1 * r2)[:, None] * c; off = (p[:, 0] - hinge_px) / BL; s = np.radians(swing)
    belly = 0.05 * 27 * (1 - r1) * (r1 * (1 - r2)) * (r1 * r2)                                  # cloth with wind in it
    add(unit(np.full(count, hinge_px + 0.0)) + off * np.cos(s), up(p[:, 1]), np.abs(off) * np.sin(s) + belly, colour(p[:, 0], p[:, 1]), part)
sail([(515, 480), (760, 480), (515, 140)], 515, 26, 6200, 1)
sail([(320, 480), (485, 480), (485, 200)], 485, 18, 3400, 2)
put('boat', np.concatenate(bp), np.concatenate(bc))

# ---------------------------------------------------------------- THE GULL: a whole bird, painted from its one painting
gp = load('out-bird/side-starry.png'); GH, GW = gp.shape[:2]; GL = 580.0
def gcol(px, py): return gp[np.clip(np.asarray(py).astype(int), 0, GH - 1), np.clip(np.asarray(px).astype(int), 0, GW - 1)]
gx = lambda px: (np.asarray(px, np.float64) - 515) / GL; gy = lambda py: (425 - np.asarray(py, np.float64)) / GL
def gull(total):
    pts, cols = [], []
    def add(x, y, z, c, part): pts.append(np.stack([x, y, z, np.full(len(x), part, np.float64)], 1)); cols.append(c)
    # the body: round, fullest at the breast, drawn out toward the tail
    n = int(total * 0.27); u, th, dd = rng.random(n), rng.random(n) * 2 * np.pi, rng.random(n) ** 0.35
    px = 335 + 330 * u; ry = 70 * np.sin(np.pi * np.clip(u * 0.92 + 0.06, 0, 1)) ** 0.62; cy = 432 - 12 * u
    py = cy - ry * np.cos(th) * dd; add(gx(px), gy(py), ry * 0.86 * np.sin(th) * dd / GL, gcol(px, py), 0)
    # the neck and the head: a ball that goes from the breast up to the head
    n = int(total * 0.13); q, d = rng.random(n) ** 0.7, rng.normal(size=(n, 3)); d /= np.linalg.norm(d, axis=1)[:, None]; d *= (rng.random(n) ** 0.35)[:, None]
    cx, cyy, rad = 640 + 60 * q, 398 - 63 * q, 56 - 14 * q; px, py = cx + d[:, 0] * rad, cyy - d[:, 1] * rad; add(gx(px), gy(py), d[:, 2] * rad * 0.9 / GL, gcol(px, py), 0)
    # the beak, and an eye on each side
    n = int(total * 0.03); q, a = rng.random(n), rng.random(n) * 2 * np.pi; rad = 12 * (1 - q) ** 0.8 * np.sqrt(rng.random(n)); px, py = 742 + 63 * q, 346 + 9 * q - rad * np.cos(a)
    add(gx(px), gy(py), rad * np.sin(a) / GL, gcol(742 + 63 * q, 349 + 6 * q), 0)
    n = int(total * 0.012); a, rr = rng.random(n) * 2 * np.pi, 5 * np.sqrt(rng.random(n)); side = np.where(rng.random(n) < 0.5, -1.0, 1.0)
    add(gx(708 + rr * np.cos(a)), gy(331 + rr * np.sin(a)), side * 37 / GL, np.tile(np.array([40, 34, 20], np.float32), (n, 1)), 0)
    # the tail: a fan of feathers
    n = int(total * 0.07); q, f = rng.random(n), rng.random(n) * 2 - 1; fan = np.round(f * 4) / 4 + rng.normal(0, 0.03, n)
    px, py = 350 - 125 * q, 432 - 14 * q + rng.normal(0, 3, n); add(gx(px), gy(py), fan * (18 + 62 * q) / GL, gcol(px, py), 3)
    # the legs, tucked back, and the feet
    n = int(total * 0.028); q, side = rng.random(n), np.where(rng.random(n) < 0.5, -1.0, 1.0); foot = q > 0.72
    px = np.where(side < 0, 474 - 8 * q, 528 + 7 * q) + rng.normal(0, 2.5, n) + np.where(foot, rng.normal(0, 7, n), 0); py = 496 + 66 * q
    add(gx(px), gy(py), side * 22 / GL + np.where(foot, rng.normal(0, 0.012, n), 0), gcol(np.where(side < 0, 470, 532) + rng.normal(0, 3, n), 505 + 50 * q), 4)
    # the wings: an arm with small feathers over it, and the long feathers fingering out toward the tip
    n = total - sum(len(p) for p in pts); w, ch, side = rng.random(n) ** 0.85, rng.random(n), np.where(rng.random(n) < 0.5, -1.0, 1.0)
    feather = (w * 13) % 1; long = np.clip((w - 0.45) / 0.3, 0, 1)
    chord = 0.33 * (1 - 0.62 * w ** 1.7) * (1 - 0.22 * long * feather * (ch > 0.55))
    lead = 0.12 - 0.05 * w - 0.2 * w ** 2.2
    x = lead - ch * chord; y = 0.03 * np.sin(np.pi * ch) * (1 - w) + 0.07 + 0.012 * np.sin(feather * np.pi) * (ch > 0.5) * long; z = side * (0.07 + 1.0 * w)
    lr, lt, tr, tt = np.array([560.0, 352]), np.array([300.0, 99]), np.array([432.0, 398]), np.array([332.0, 142])
    pp = ((1 - w)[:, None] * lr + w[:, None] * lt) * (1 - ch)[:, None] + ((1 - w)[:, None] * tr + w[:, None] * tt) * ch[:, None]
    add(x, y, z, gcol(pp[:, 0], pp[:, 1]), np.where(side > 0, 1, 2))
    return np.concatenate(pts), np.concatenate(cols)
for who in ('gull_a', 'gull_b', 'gull_c'): put(who, *gull(3300))

# ---------------------------------------------------------------- THE LAMPS have no painting: they are light, and the page works them out
n = 5000; put('lamps', np.zeros((n, 4)), np.full((n, 3), 255.0))

P, C, W = np.concatenate(P), np.concatenate(C), np.concatenate(W)
order = rng.permutation(len(P)); P, C, W = P[order], C[order], W[order]        # shuffled, so a small screen can draw the first part of them
assert np.abs(P[:, :3]).max() <= 1.31, np.abs(P[:, :3]).max()
pos = np.clip(np.round(P / np.array([1.31, 1.31, 1.31, 8.0]) * 32767), -32767, 32767).astype('<i2')
col = np.concatenate([C, W[:, None]], 1).astype(np.uint8)
open('data.js', 'w').write('// Written by make-data.py: the paintings as things in space.\nconst PAINTED = ' + json.dumps({
    'count': int(len(P)), 'reach': 1.31, 'pos': base64.b64encode(pos.tobytes()).decode(), 'col': base64.b64encode(col.tobytes()).decode()}, separators=(',', ':')) + ';\n')
print(len(P), 'particles;', {k: int((W == v).sum()) for k, v in WHO.items()})
