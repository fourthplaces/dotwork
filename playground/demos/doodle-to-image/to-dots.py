#!/usr/bin/env python3
"""A 3D model, or a cut-out picture -> coloured dots, for the first-particles demo.
A throwaway test.

  python3 to-dots.py out/rabbit-0.7.glb ../first-particles/real-rabbit.js model-rabbit [dots] [colours] [preview.png]
  python3 to-dots.py out/rabbit-0.7.glb ../particles-3d/rabbit.js rabbit 7000 6 --all-sides
  python3 to-dots.py a-layer.png ../first-particles/scene-pieces.js scene-fire [dots] [colours] [preview.png]

The name is what the demo calls the thing. Several things can share one
file: write each to its own file and join them, or see the README.
Needs numpy, pillow and trimesh (pip install numpy pillow trimesh).

A cut-out picture (a .png with a clear background, such as one layer
from Qwen-Image-Layered) is simpler: points are scattered over the solid
part and take the colour under them. No model, no depth.

What it does with a model:
  1. Looks at the model from the side the picture was taken from.
  2. Scatters points over the surface that faces that way, evenly as seen
     on the page, and drops any that are hidden behind a nearer part.
  3. Reads each point's colour from the model's texture.
  4. Reduces the colours to a few, because a particle is a name and a
     colour and nothing else. Each colour becomes one kind of particle.
  5. Writes the dots in a shuffled order, so the first N are a thinner
     version of the same rabbit.

Each dot is x, y, depth, colour number. x and y run from 0 to at most 1,
with y downward; depth is 0 at the nearest point. The demo is flat and
ignores depth; it is kept for when that is decided.

With --all-sides the dots cover every side of the model, and x, y and z
are centred on 0 with the longest side 1 (y downward, z away).
"""
import json
import sys

import numpy as np
import trimesh
from PIL import Image

ALL_SIDES = '--all-sides' in sys.argv           # every side of a model, for a scene that can be turned
sys.argv = [a for a in sys.argv if a != '--all-sides']
src, dst, name = sys.argv[1], sys.argv[2], sys.argv[3]
count = int(sys.argv[4]) if len(sys.argv) > 4 else 3000
colours = int(sys.argv[5]) if len(sys.argv) > 5 else 6
rng = np.random.default_rng(1)


def from_picture():
    im = np.asarray(Image.open(src).convert('RGBA')).astype(float)
    ys, xs = np.nonzero(im[..., 3] > 128)
    pick = rng.choice(len(xs), size=min(len(xs), count * 4), replace=False)
    ys, xs = ys[pick], xs[pick]
    size = max(xs.max() - xs.min(), ys.max() - ys.min()) + 1
    x = (xs - xs.min() + rng.random(len(xs))) / size
    y = (ys - ys.min() + rng.random(len(ys))) / size
    return x, y, np.zeros(len(x)), im[ys, xs, :3]


def colour_at(mesh, texture, uv, faces, bary):
    at = (uv[mesh.faces[faces]] * bary[:, :, None]).sum(1)
    h, w = texture.shape[:2]
    return texture[np.clip(((1 - at[:, 1]) * (h - 1)).astype(int), 0, h - 1),
                   np.clip((at[:, 0] * (w - 1)).astype(int), 0, w - 1)].astype(float)


def from_model():
  mesh = trimesh.load(src, force='mesh')
  texture = np.asarray(mesh.visual.material.baseColorTexture.convert('RGB'))
  uv = np.asarray(mesh.visual.uv)

  if ALL_SIDES:
    many = count * 4
    faces = rng.choice(len(mesh.faces), size=many, p=mesh.area_faces / mesh.area_faces.sum())
    bary = rng.dirichlet([1, 1, 1], size=many)
    points = (mesh.triangles[faces] * bary[:, :, None]).sum(1) * [-1, -1, 1]      # x to the right, y downward, z away
    points -= (points.max(0) + points.min(0)) / 2
    points /= (points.max(0) - points.min(0)).max()                                # the longest side is 1, centred on 0
    return points[:, 0], points[:, 1], points[:, 2], colour_at(mesh, texture, uv, faces, bary)

  # 1 and 2. The camera sits on the -z side (where Stable Fast 3D puts the picture's view).
  facing = np.clip(-mesh.face_normals[:, 2], 0, None)
  weight = mesh.area_faces * facing
  many = count * 30
  faces = rng.choice(len(mesh.faces), size=many, p=weight / weight.sum())
  bary = rng.dirichlet([1, 1, 1], size=many)
  points = (mesh.triangles[faces] * bary[:, :, None]).sum(1)
  x, y, depth = -points[:, 0], -points[:, 1], points[:, 2]
  lo = np.array([x.min(), y.min()])
  size = max(x.max() - x.min(), y.max() - y.min())
  x, y = (x - lo[0]) / size, (y - lo[1]) / size
  depth = (depth - depth.min()) / size

  G = 160                                   # hidden behind a nearer part?
  cell = np.minimum((y * G).astype(int), G - 1) * G + np.minimum((x * G).astype(int), G - 1)
  nearest = np.full(G * G, np.inf)
  np.minimum.at(nearest, cell, depth)
  seen = depth <= nearest[cell] + 0.03
  faces, bary, x, y, depth = faces[seen], bary[seen], x[seen], y[seen], depth[seen]

  return x, y, depth, colour_at(mesh, texture, uv, faces, bary)


x, y, depth, rgb = from_picture() if src.lower().endswith('.png') else from_model()

# 4. A few colours (k-means), darkest first.
centres = rgb[rng.choice(len(rgb), colours, replace=False)]
for _ in range(25):
    which = ((rgb[:, None, :] - centres[None]) ** 2).sum(2).argmin(1)
    centres = np.array([rgb[which == k].mean(0) if (which == k).any() else centres[k] for k in range(colours)])
order = centres.sum(1).argsort()
centres, which = centres[order], order.argsort()[which]

# 5. Write.
keep = slice(0, count)                    # the samples are already in random order
dots = np.column_stack([x[keep].round(4), y[keep].round(4), depth[keep].round(4), which[keep]])
out = {
    'from': src.split('/')[-1],
    'width': round(float(x.max()), 4), 'height': round(float(y.max()), 4),
    'palette': ['#%02X%02X%02X' % tuple(int(round(v)) for v in c) for c in centres],
    'dots': [[float(d[0]), float(d[1]), float(d[2]), int(d[3])] for d in dots],
}
with open(dst, 'w') as f:
    f.write('// Made by ../doodle-to-image/to-dots.py from %s. Do not edit by hand.\n' % out['from'])
    f.write('window.GENERATED = window.GENERATED || {};\n')
    f.write('window.GENERATED[%s] = ' % json.dumps(name) + json.dumps(out, separators=(',', ':')) + ';\n')
print('%d dots, %d colours: %s' % (len(out['dots']), colours, ' '.join(out['palette'])))

if len(sys.argv) > 6:                     # optional: a picture of the dots, to check by eye
    S = 512
    im = np.full((S, S, 3), 11, np.uint8)
    px, py = (dots[:, 0] * (S - 3)).astype(int), (dots[:, 1] * (S - 3)).astype(int)
    for dx in (0, 1):
        for dy in (0, 1):
            im[py + dy, px + dx] = centres[dots[:, 3].astype(int)]
    Image.fromarray(im).save(sys.argv[6])
