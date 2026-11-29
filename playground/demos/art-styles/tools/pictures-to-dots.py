#!/usr/bin/env python3
"""Illustrations -> dots, every picture treated THE SAME WAY, so that styles can be compared as particles.

    python pictures-to-dots.py out.js name=picture.png [name=picture.png ...] [--dots 20000] [--colours 10] [--const NAME]

For each picture:
  1. A dot is more likely to land where the picture is bright or strongly coloured, and unlikely where it is
     dark. On a dark page a dark dot is nothing, so the dark of a night sky is left to be the page.
  2. Each dot takes the colour under it, and the colours are reduced to a few, because a particle is a colour.
Nothing is cut out and nothing is recognised: this does not know a boat from a wave. Needs numpy and opencv."""
import sys, json
import numpy as np, cv2
args = sys.argv[1:]; opt = lambda k, d: int(args[args.index(k) + 1]) if k in args else d
DOTS, COLOURS = opt('--dots', 20000), opt('--colours', 10)
CONST = args[args.index('--const') + 1] if '--const' in args else 'ART_STYLES'      # the name the page knows the result by
out = args[0]; pictures = [a.split('=', 1) for a in args[1:] if '=' in a]
rng = np.random.default_rng(3); all_ = {}
for name, path in pictures:
    im = cv2.imread(path); h, w = im.shape[:2]; im = cv2.resize(im, (640, round(640 * h / w)), interpolation=cv2.INTER_AREA); h, w = im.shape[:2]
    lab = cv2.cvtColor(im, cv2.COLOR_BGR2LAB).astype(np.float32)
    light, colour = lab[..., 0] / 255, np.hypot(lab[..., 1] - 128, lab[..., 2] - 128) / 128
    weight = np.clip(light - 0.22, 0, 1) ** 1.5 + 0.8 * np.clip(colour - 0.12, 0, 1) * light + 0.004          # the dark gets very few
    pick = rng.choice(h * w, DOTS, p=(weight / weight.sum()).ravel()); ys, xs = np.divmod(pick, w)
    got = lab[ys, xs]
    _, which, centres = cv2.kmeans(got, COLOURS, None, (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_MAX_ITER, 30, 0.5), 3, cv2.KMEANS_PP_CENTERS)
    rgb = cv2.cvtColor(np.clip(centres, 0, 255).astype(np.uint8).reshape(1, -1, 3), cv2.COLOR_LAB2RGB).reshape(-1, 3)
    all_[name] = {'picture': path, 'width': w, 'height': h, 'palette': ['#%02x%02x%02x' % tuple(int(v) for v in c) for c in rgb],
                  'x': [int(v) for v in xs], 'y': [int(v) for v in ys], 'c': [int(v) for v in which.ravel()]}
    print(f'{name}: {DOTS} dots; {100 * (weight > 0.05).mean():.0f}% of the picture is bright or coloured enough to draw dots')
open(out, 'w').write('// Written by tools/pictures-to-dots.py: illustrations as dots, all made the same way.\nconst ' + CONST + ' = ' + json.dumps(all_, separators=(',', ':')) + ';\n')
