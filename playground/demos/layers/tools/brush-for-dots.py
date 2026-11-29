#!/usr/bin/env python3
"""THE BRUSH FOR EVERY DOT, worked out from the illustration itself.

    python brush-for-dots.py paintings.js [paintings-land.js ...]      (run from demos/layers)

paintings-to-dots.py turns each illustration into dots. This adds, to dots that are already made, what a painter's
brush would do at each one. It reads the same illustration again (each painting's "picture") and changes nothing
that is there: the dots, their colours and their parts stay as they are.

Why here and not in the page: for a day the page guessed all this from the dots alone, twelve thousand of them in a
few colours. The illustration has every pixel. (Craig, 21 November, of what that guess gave: "I'm looking at the
mountain and it still looks wild to me." And asked whether to work the brush out in the tool: "Yes, fix both".)

The method is that of painting with curved strokes of several sizes (Hertzmann 1998, which Craig pointed to): a
stroke lies along the picture's own lines, is as wide and as long as the paint of its colour allows, and bends as
those lines bend.

For each dot, four numbers are written:
  w    THE WAY a stroke lies there, in degrees from 0 to 179 (255: no way can be told). It is the way the picture's
       lines run, found over a wide patch so that neighbours agree; and where the paint is too plain for that, over a
       wider patch still, so that plain paint takes the way of what is round it.
  ra   ROOM ACROSS: how far, in the picture's own pixels, the paint stays this colour to either side of the stroke
       (the nearer side). A brush wider than twice this would lie over what is beside it.
  rl   ROOM ALONG: the same, forward and back along the stroke (the nearer end).
  b    THE BEND: how many degrees the way turns over the next twelve pixels along the stroke, from -60 to 60.
Needs numpy and opencv."""
import sys, json, os
import numpy as np, cv2

SOFT = 5.0      # how far out of focus the picture is when its colours are read
FAR, STEP_BEND, OTHER = 120, 12, 17.0      # how far it looks for the edge of a colour; how far ahead for the bend; how far apart two colours are (in Lab) before they are different paint

def tensor(gx, gy, sigma):
    jxx, jyy, jxy = (cv2.GaussianBlur(v, (0, 0), sigma) for v in (gx * gx, gy * gy, gx * gy))
    way = (np.degrees(0.5 * np.arctan2(2 * jxy, jxx - jyy)) + 90) % 180        # along the stroke is across the way the picture changes fastest
    sure = np.sqrt((jxx - jyy) ** 2 + 4 * jxy ** 2) / (jxx + jyy + 1e-3)
    return way, sure, jxx + jyy

def brush(painting):
    im = cv2.imread(painting['picture']); h, w = im.shape[:2]
    im = cv2.resize(im, (640, round(640 * h / w)), interpolation=cv2.INTER_AREA); h, w = im.shape[:2]
    assert (w, h) == (painting['width'], painting['height']), 'the picture is not the size the dots were made from'
    xs, ys = np.array(painting['x']), np.array(painting['y']); n = len(xs)
    # Colour is read with the picture a little out of focus, as a painter half shuts the eyes: the illustration's own small
    # strokes run together into the plain areas and the edges that a brush has to keep to. (Read sharp, the room at a dot
    # was the one small stroke it sat on: a pixel or two across, on every painting.)
    lab = cv2.cvtColor(cv2.GaussianBlur(im, (0, 0), SOFT), cv2.COLOR_BGR2LAB).astype(np.float32)
    grey = cv2.GaussianBlur(cv2.cvtColor(im, cv2.COLOR_BGR2GRAY).astype(np.float32), (0, 0), 1.5)
    gx, gy = cv2.Sobel(grey, cv2.CV_32F, 1, 0), cv2.Sobel(grey, cv2.CV_32F, 0, 1)
    # THE WAY: over a wide patch; and where that cannot tell, over a wider one.
    near, sure, strong = tensor(gx, gy, 7); wide, sure2, strong2 = tensor(gx, gy, 20)
    told = (sure > 0.18) & (strong > 6); told2 = (sure2 > 0.08) & (strong2 > 1.5)
    way = np.where(told, near, np.where(told2, wide, np.nan))
    # WHERE THE LAYER'S PAINT IS: the dots lie evenly over it, so it is wherever dots are close together.
    there = np.zeros((h, w), np.uint8); there[ys, xs] = 1
    gap = max(3, int(round(2.2 * np.sqrt(max(1.0, painting['painted'] * w * h / n)))))
    paint = cv2.morphologyEx(cv2.dilate(there, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (2 * gap + 1, 2 * gap + 1))), cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8)) > 0
    here = lab[ys, xs]; theta = np.radians(way[ys, xs]); known = ~np.isnan(theta); theta = np.where(known, theta, 0.0)
    dx, dy = np.cos(theta), np.sin(theta)

    def room(ux, uy):      # how far each dot can go that way before the colour is another, or the paint ends
        far = np.full(n, FAR, np.float32); going = np.ones(n, bool)
        for k in range(1, FAR + 1):
            x, y = np.round(xs + ux * k).astype(int), np.round(ys + uy * k).astype(int)
            inside = (x >= 0) & (y >= 0) & (x < w) & (y < h)      # the edge of the picture is not the edge of a thing
            xc, yc = np.clip(x, 0, w - 1), np.clip(y, 0, h - 1)
            stop = going & inside & ((np.linalg.norm(lab[yc, xc] - here, axis=1) > OTHER) | ~paint[yc, xc])
            far[stop] = k - 1; going &= ~stop & inside
            if not going.any(): break
        return far
    along = np.minimum(room(dx, dy), room(-dx, -dy)); across = np.minimum(room(-dy, dx), room(dy, -dx))
    # THE BEND: the way a little farther along, less the way here.
    ax, ay = np.clip(np.round(xs + dx * STEP_BEND).astype(int), 0, w - 1), np.clip(np.round(ys + dy * STEP_BEND).astype(int), 0, h - 1)
    ahead = way[ay, ax]; turn = np.where(np.isnan(ahead), 0.0, ahead - way[ys, xs]); turn = np.where(known, (turn + 90) % 180 - 90, 0.0)
    painting['w'] = [int(round(v)) % 180 if k else 255 for v, k in zip(np.degrees(theta), known)]
    painting['ra'] = [int(v) if k else 0 for v, k in zip(across, known)]; painting['rl'] = [int(v) if k else 0 for v, k in zip(along, known)]
    painting['b'] = [int(np.clip(round(v), -60, 60)) for v in turn]
    return known.mean(), float(np.median(across[known])) if known.any() else 0, float(np.median(along[known])) if known.any() else 0

for path in sys.argv[1:]:
    text = open(path).read(); start = text.index('= {') + 2; head, body = text[:start], text[start:].rstrip().rstrip(';')
    paintings = json.loads(body)
    for name, painting in paintings.items():
        if not os.path.exists(painting['picture']): print(f'{path} {name}: no picture at {painting["picture"]}; left as it is'); continue
        told, across, along = brush(painting)
        print(f'{path} {name}: a way at {100 * told:.0f}% of the dots; room across {across:.0f} px, along {along:.0f} px (the middle dot)')
    open(path, 'w').write(head + json.dumps(paintings, separators=(',', ':')) + ';\n')
