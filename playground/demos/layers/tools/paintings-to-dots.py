#!/usr/bin/env python3
"""One painting for each layer -> dots. A layer is painted ALONE ON A PLAIN GROUND, so the rule here is simple:
whatever is not the ground is paint.

    python paintings-to-dots.py out.js name=painting.png [...] [--dots 12000] [--colours 8] [--const NAME] [--inside DIR] [--parts PATH] [--soft name,name] [--whole name,name]

For each painting:
  1. The ground's colour is read from the edge of the picture.
  2. Paint is every place whose colour is far enough from the ground's. Dots are scattered evenly over the paint,
     and each takes the colour under it, reduced to a few colours.
  2b. Each dot also takes THE WAY THE BRUSH WENT under it ("a", in degrees from 0 to 179, lying along the stroke; 255
     where the paint is flat and has no way). A painting is not only colours: its strokes have a direction, and a dot
     that keeps it can be drawn as a dab lying that way. (A trial, 21 November. Craig: "they should feel like oil paint.")
  3. It is written with HOW MUCH OF IT IS PAINT ("painted", from 0 to 1). A layer's particles are counted from that:
     a small boat and a wide wave each get what their paint covers, whatever empty canvas lies round them.

A painterly style does not leave its subject alone on a plain ground: it fills the canvas. Then two other ways:
  --inside DIR   if DIR/name.png is there, THE DOODLE says where the layer's thing is: that picture is white inside
                 the doodle's strokes, and only the painting inside it is kept.
  --parts PATH   THE DOODLE ALSO SAYS WHICH PART IS WHICH. For every picture PATH.<part>.png (white inside that part's
                 strokes), a dot inside it is marked as that part. Only the painting inside some part is kept. The
                 parts' names are written with the dots, so a layer can say "the left wing swings".
  --soft a,b     these layers have no hard edge: dots thin out towards the edge of the doodle (a meadow, not a boat).
  --whole a,b    these paintings are meant to fill their canvas (a sky). All of it is kept, but the dark is left
                 to be the page, as on a night picture.
Needs numpy and opencv."""
import sys, json
import numpy as np, cv2
args = sys.argv[1:]; opt = lambda k, d: int(args[args.index(k) + 1]) if k in args else d
DOTS, COLOURS = opt('--dots', 12000), opt('--colours', 8)
word = lambda k, d: args[args.index(k) + 1] if k in args else d
CONST, INSIDE, WHOLE, SOFT = word('--const', 'PAINTINGS'), word('--inside', ''), word('--whole', '').split(','), word('--soft', '').split(',')
import glob
PARTS = sorted(glob.glob(word('--parts', '') + '.*.png')) if '--parts' in args else []
import os
out = args[0]; pictures = [a.split('=', 1) for a in args[1:] if '=' in a]
rng = np.random.default_rng(3); all_ = {}
for name, path in pictures:
    im = cv2.imread(path); h, w = im.shape[:2]; im = cv2.resize(im, (640, round(640 * h / w)), interpolation=cv2.INTER_AREA); h, w = im.shape[:2]
    lab = cv2.cvtColor(cv2.GaussianBlur(im, (0, 0), 1), cv2.COLOR_BGR2LAB).astype(np.float32)
    # The way the brush went: along the stroke is across the way the picture changes fastest. Found over a small patch
    # round each place, so that it follows a stroke and not the grain of the paint.
    grey = cv2.GaussianBlur(cv2.cvtColor(im, cv2.COLOR_BGR2GRAY).astype(np.float32), (0, 0), 1.2)
    gx, gy = cv2.Sobel(grey, cv2.CV_32F, 1, 0), cv2.Sobel(grey, cv2.CV_32F, 0, 1)
    jxx, jyy, jxy = (cv2.GaussianBlur(v, (0, 0), 4) for v in (gx * gx, gy * gy, gx * gy))
    across = 0.5 * np.arctan2(2 * jxy, jxx - jyy); sure = np.sqrt((jxx - jyy) ** 2 + 4 * jxy ** 2) / (jxx + jyy + 1e-3)
    way = (np.degrees(across) + 90) % 180; way = np.where((sure > 0.25) & (jxx + jyy > 12), np.round(way) % 180, 255).astype(np.int16)
    edge = np.concatenate([lab[:6].reshape(-1, 3), lab[-6:].reshape(-1, 3), lab[:, :6].reshape(-1, 3), lab[:, -6:].reshape(-1, 3)])
    # The ground is the commonest colour along the edge (a wave runs off both sides, so the edge is not all ground).
    q = (edge // 8).astype(int); keys, counts = np.unique(q, axis=0, return_counts=True); ground = edge[(q == keys[counts.argmax()]).all(1)].mean(0)
    paint = cv2.morphologyEx((np.linalg.norm(lab - ground, axis=2) > 22).astype(np.uint8), cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    weight = paint.astype(np.float32); how = 'not the ground'
    light = lab[..., 0] / 255; colour = np.hypot(lab[..., 1] - 128, lab[..., 2] - 128) / 128
    lit = np.clip(light - 0.2, 0, 1) ** 1.3 + 0.8 * np.clip(colour - 0.12, 0, 1) * light             # bright or strongly coloured
    part_of = None
    if PARTS:
        masks = [cv2.resize(cv2.imread(f, 0), (w, h), interpolation=cv2.INTER_AREA) > 127 for f in PARTS]
        part_of = np.full((h, w), -1, np.int16)
        for n in range(len(masks) - 1, -1, -1): part_of[masks[n]] = n          # where two overlap, the first named has it
        inside = part_of >= 0; paint = inside.astype(np.uint8); weight = inside * (0.12 + lit); how = 'inside the doodle, by part'
    elif INSIDE and os.path.exists(os.path.join(INSIDE, name + '.png')):
        inside = cv2.resize(cv2.imread(os.path.join(INSIDE, name + '.png'), 0), (w, h), interpolation=cv2.INTER_AREA) > 127
        paint = inside.astype(np.uint8); weight = inside * (0.12 + lit); how = 'inside the doodle'
        if name in SOFT: weight = weight * np.clip(cv2.distanceTransform(paint, cv2.DIST_L2, 5) / 46, 0.04, 1) ** 1.4; how += ', thinning to its edge'
    elif name in WHOLE:
        paint = (lit > 0.08).astype(np.uint8); weight = lit + 0.003; how = 'the whole canvas, less the dark'
    flat = (weight / weight.sum()).ravel(); pick = rng.choice(h * w, DOTS, p=flat); ys, xs = np.divmod(pick, w)
    _, which, centres = cv2.kmeans(lab[ys, xs], COLOURS, None, (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_MAX_ITER, 30, 0.5), 3, cv2.KMEANS_PP_CENTERS)
    rgb = cv2.cvtColor(np.clip(centres, 0, 255).astype(np.uint8).reshape(1, -1, 3), cv2.COLOR_LAB2RGB).reshape(-1, 3)
    all_[name] = {'picture': path, 'width': w, 'height': h, 'painted': round(float(paint.mean()), 4), 'palette': ['#%02x%02x%02x' % tuple(int(v) for v in c) for c in rgb],
                  'x': [int(v) for v in xs], 'y': [int(v) for v in ys], 'c': [int(v) for v in which.ravel()], 'a': [int(v) for v in way[ys, xs]]}
    if part_of is not None: all_[name]['parts'] = [os.path.basename(f).split('.')[-2] for f in PARTS]; all_[name]['p'] = [int(v) for v in part_of[ys, xs]]
    print(f'{name}: {100 * paint.mean():.1f}% of the canvas is paint ({how})')
open(out, 'w').write('// Written by tools/paintings-to-dots.py: one painting for each layer, as dots.\nconst ' + CONST + ' = ' + json.dumps(all_, separators=(',', ':')) + ';\n')
