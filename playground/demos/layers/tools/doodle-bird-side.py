#!/usr/bin/env python3
"""A STAND-IN DOODLE: the bird seen from the side, with a stroke for each part.

    python tools/doodle-bird-side.py        (run from demos/layers)

Writes doodles/bird-side.png (the doodle: black strokes on white) and, for each part, doodles/parts/bird-side.<part>.png
(white inside that part's strokes), as paintings-to-dots.py --parts wants them.

Drawn by Claude on 21 November because Craig asked for a second view of the bird ("maybe you have a profile view,
right? I think that would probably be the first good step"). It is not the author's doodle. The parts:
  body   the body, the head and beak, the tail and the legs
  wing   the one wing seen, raised. It turns about the shoulder: (0.50, 0.47) of the picture.
Needs numpy and opencv."""
import os
import numpy as np, cv2
W, H, INK = 1024, 768, 9
def curve(pts, n=40):      # a smooth line through the points
    pts = np.array(pts, np.float32); out = []
    for i in range(len(pts) - 1):
        p0, p1, p2, p3 = pts[max(0, i - 1)], pts[i], pts[i + 1], pts[min(len(pts) - 1, i + 2)]
        for t in np.linspace(0, 1, n, endpoint=False):
            out.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (-p0 + 3 * p1 - 3 * p2 + p3) * t ** 3))
    out.append(pts[-1]); return np.round(np.array(out)).astype(np.int32)
def ellipse(cx, cy, rx, ry, turn=0, n=90):
    a = np.linspace(0, 2 * np.pi, n); c, s = np.cos(np.radians(turn)), np.sin(np.radians(turn)); x, y = rx * np.cos(a), ry * np.sin(a)
    return np.round(np.stack([cx + x * c - y * s, cy + x * s + y * c], 1)).astype(np.int32)
# The bird faces right. Its body lies a little nose-up.
body = ellipse(505, 420, 170, 74, -8)
head = ellipse(690, 345, 50, 46)
beak = np.array([[735, 338], [800, 352], [735, 366]], np.int32)
tail = np.array([[352, 420], [235, 400], [228, 448], [350, 462]], np.int32)
wing = np.concatenate([curve([[560, 372], [520, 250], [430, 150], [300, 96]]), curve([[300, 96], [380, 210], [450, 330], [470, 392]])])
legs = [np.array([[480, 490], [468, 560]], np.int32), np.array([[530, 492], [540, 560]], np.int32)]
doodle = np.full((H, W, 3), 255, np.uint8)
for shape in (body, head, beak, tail, wing): cv2.polylines(doodle, [shape], True, (20, 20, 20), INK, cv2.LINE_AA)
for leg in legs: cv2.polylines(doodle, [leg], False, (20, 20, 20), INK, cv2.LINE_AA)
cv2.circle(doodle, (705, 335), 5, (20, 20, 20), -1, cv2.LINE_AA)      # an eye
os.makedirs('doodles/parts', exist_ok=True); cv2.imwrite('doodles/bird-side.png', doodle)
masks = { 'body': np.zeros((H, W), np.uint8), 'wing': np.zeros((H, W), np.uint8) }
for shape in (body, head, beak, tail): cv2.fillPoly(masks['body'], [shape], 255)
for leg in legs: cv2.polylines(masks['body'], [leg], False, 255, 26)
cv2.fillPoly(masks['wing'], [wing], 255)
masks['body'][masks['wing'] > 0] = 0      # where the wing lies over the body, it is wing
for part, mask in masks.items(): cv2.imwrite(f'doodles/parts/bird-side.{part}.png', mask)
print('wrote doodles/bird-side.png and its parts: body, wing')
