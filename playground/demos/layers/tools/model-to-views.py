#!/usr/bin/env python3
"""ONE MODEL, SEEN FROM ALL ROUND: a 3D model of a thing (.glb) made into dots as it is seen from each of several sides.

    python tools/model-to-views.py model.glb out.js --const NAME [--views 8] [--dots 9000] [--colours 8] [--above 10] [--sheet sheet.png]
    python tools/model-to-views.py --points points.npz out.js ...        (a model as points with colours: see boat-model.py)
                                                                                           (run from demos/layers)

Craig, 22 November: "I want you to render different views. Do the sailboat in isolation ... Just throwing a bunch of
different angles for the sailboat. Like you're taking a picture from all different angles."

Painting each side from its own doodle gave a different boat each time. So there is ONE boat: a model, made from the
one painting of it (by Stability "Stable Fast 3D"), and it is looked at from each side in turn. Nothing is drawn here:
the model's own surface is taken as points, each with the model's own colour there, and for each side the points that
would be seen from that side are kept (what is behind something nearer is not seen).

It writes, like paintings-to-dots.py, one painting for each side: v000 is the model as the picture showed it, and each
next one is it turned a step further about its upright. A painting here is its dots (x, y), their colours (c, into
palette), how much of the canvas is paint (painted), and a (255 for every dot: a model has no brush).
Needs numpy and opencv."""
import sys, json, struct
import numpy as np, cv2
args = sys.argv[1:]; opt = lambda k, d: type(d)(args[args.index(k) + 1]) if k in args else d
POINTS = opt('--points', '')
if POINTS: args = [a for i, a in enumerate(args) if a != '--points' and (i == 0 or args[i - 1] != '--points')]; args.insert(0, POINTS)
model, out = args[0], args[1]; ABOVE = opt('--above', 0.0); NAME, VIEWS, DOTS, COLOURS, SHEET = opt('--const', 'MODEL_VIEWS'), opt('--views', 8), opt('--dots', 9000), opt('--colours', 8), opt('--sheet', '')
W, H = 640, 480

rng = np.random.default_rng(7)
if POINTS:
    data = np.load(POINTS); surf, col = data['points'].astype(np.float64), data['colours'].astype(np.float32); N = len(surf); print(f'the model: {N} points with their colours')
else:
    # The model: its points, the corners of its faces, where on its picture each point is, and its picture.
    raw = open(model, 'rb').read(); assert raw[:4] == b'glTF', 'not a .glb'
    at = 12; chunks = {}
    while at < len(raw): size, kind = struct.unpack('<I4s', raw[at:at + 8]); chunks[kind] = raw[at + 8:at + 8 + size]; at += 8 + size
    doc, blob = json.loads(chunks[b'JSON']), chunks[b'BIN\x00']
    def view(n): v = doc['bufferViews'][n]; return blob[v.get('byteOffset', 0):v.get('byteOffset', 0) + v['byteLength']]
    def numbers(n):
        a = doc['accessors'][n]; kind = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[a['componentType']]; per = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[a['type']]
        v = doc['bufferViews'][a['bufferView']]; start = v.get('byteOffset', 0) + a.get('byteOffset', 0); stride = v.get('byteStride', 0); size = np.dtype(kind).itemsize * per
        if stride and stride != size: return np.stack([np.frombuffer(blob, kind, per, start + i * stride) for i in range(a['count'])])
        return np.frombuffer(blob, kind, a['count'] * per, start).reshape(a['count'], per) if per > 1 else np.frombuffer(blob, kind, a['count'], start)
    prim = doc['meshes'][0]['primitives'][0]; pts = numbers(prim['attributes']['POSITION']).astype(np.float64); uv = numbers(prim['attributes']['TEXCOORD_0']).astype(np.float64); tri = numbers(prim['indices']).astype(np.int64).reshape(-1, 3)
    image = doc['images'][doc['textures'][doc['materials'][prim['material']]['pbrMetallicRoughness']['baseColorTexture']['index']]['source']]
    skin = cv2.imdecode(np.frombuffer(view(image['bufferView']), np.uint8), cv2.IMREAD_COLOR)
    for node in doc.get('nodes', []):      # (a model may be written lying another way up, with a turn to set it right)
        if 'mesh' in node and 'rotation' in node:
            x, y, z, w = node['rotation']; R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]); pts = pts @ R.T
    print(f'the model: {len(pts)} points, {len(tri)} faces; it is {np.ptp(pts[:, 0]):.2f} across, {np.ptp(pts[:, 1]):.2f} tall, {np.ptp(pts[:, 2]):.2f} deep; its picture is {skin.shape[1]} by {skin.shape[0]}')

    # Its surface as points, evenly: more on a larger face. Each has the model's colour there.
    a, b, c = pts[tri[:, 0]], pts[tri[:, 1]], pts[tri[:, 2]]; area = np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2
    N = 400000; which = rng.choice(len(tri), N, p=area / area.sum()); r1, r2 = np.sqrt(rng.random(N)), rng.random(N); wa, wb, wc = (1 - r1)[:, None], (r1 * (1 - r2))[:, None], (r1 * r2)[:, None]
    surf = wa * a[which] + wb * b[which] + wc * c[which]; st = wa * uv[tri[which, 0]] + wb * uv[tri[which, 1]] + wc * uv[tri[which, 2]]
    col = skin[np.clip((st[:, 1] * skin.shape[0]).astype(int), 0, skin.shape[0] - 1), np.clip((st[:, 0] * skin.shape[1]).astype(int), 0, skin.shape[1] - 1)].astype(np.float32)
surf = surf - (surf.max(0) + surf.min(0)) / 2; reach = np.linalg.norm(surf[:, [0, 2]], axis=1).max(); tall = np.ptp(surf[:, 1]); scale = 0.86 * min(W / (2 * reach), H / (tall + 0.4 * reach * np.sin(np.radians(ABOVE))))
# A few colours for all its sides alike, so that turned from one to the next it keeps its colours.
_, label, centre = cv2.kmeans(col[rng.choice(N, 40000)], COLOURS, None, (cv2.TERM_CRITERIA_EPS + cv2.TERM_CRITERIA_MAX_ITER, 30, 0.5), 3, cv2.KMEANS_PP_CENTERS)
kind = np.argmin(((col[:, None, :] - centre[None]) ** 2).sum(2), axis=1); palette = ['#%02x%02x%02x' % (int(c[2]), int(c[1]), int(c[0])) for c in centre]

paintings, sheet = {}, []
for n in range(VIEWS):
    turn = 2 * np.pi * n / VIEWS; cs, sn = np.cos(turn), np.sin(turn)
    x = surf[:, 0] * cs + surf[:, 2] * sn; z = -surf[:, 0] * sn + surf[:, 2] * cs; y = surf[:, 1]      # turned about its upright; z is toward us
    if ABOVE: tip = np.radians(ABOVE); y, z = y * np.cos(tip) - z * np.sin(tip), y * np.sin(tip) + z * np.cos(tip)      # ... and seen from a little above
    px, py = np.round(W / 2 + x * scale).astype(int), np.round(H / 2 - y * scale).astype(int)
    # WHAT IS SEEN FROM HERE: in each small square of the picture, only what is nearest us, and what lies just behind it.
    cell = (py // 2) * W + (px // 2); nearest = np.full(W * H, -np.inf); np.maximum.at(nearest, cell, z); seen = np.where(z >= nearest[cell] - 0.012 * reach)[0]
    # Dots evenly over what is seen: one from each small square, then thinned to the number asked for.
    order = rng.permutation(seen); _, first = np.unique(py[order] * W + px[order], return_index=True); keep = order[first]
    if len(keep) > DOTS: keep = rng.choice(keep, DOTS, replace=False)
    covered = np.zeros((H, W), np.uint8); covered[py[seen].clip(0, H - 1), px[seen].clip(0, W - 1)] = 1; covered = cv2.morphologyEx(covered, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
    name = 'v%03d' % round(360 * n / VIEWS)
    paintings[name] = { 'picture': f'{model}@{name}', 'width': W, 'height': H, 'painted': round(float(covered.mean()), 4), 'palette': palette,
      'x': px[keep].clip(0, W - 1).tolist(), 'y': py[keep].clip(0, H - 1).tolist(), 'c': kind[keep].tolist(), 'a': [255] * len(keep) }
    shot = np.full((H, W, 3), (15, 12, 11), np.uint8); far_first = keep[np.argsort(z[keep])]
    for i in far_first: cv2.circle(shot, (int(px[i]), int(py[i])), 2, tuple(int(v) for v in centre[kind[i]]), -1)
    cv2.putText(shot, name, (12, 28), cv2.FONT_HERSHEY_SIMPLEX, 0.8, (230, 230, 230), 2); sheet.append(shot)
    print(f'  {name}: {len(seen)} of its points are seen from here; {len(keep)} dots; {100 * covered.mean():.1f}% of the canvas is paint')
open(out, 'w').write(f'// Written by tools/model-to-views.py: one model seen from {VIEWS} sides, each as dots.\nconst {NAME} = ' + json.dumps(paintings, separators=(',', ':')) + ';\n')
if SHEET: rows = [np.hstack(sheet[i:i + 4]) for i in range(0, len(sheet), 4)]; cv2.imwrite(SHEET, np.vstack([r if r.shape[1] == rows[0].shape[1] else np.hstack([r, np.zeros((H, rows[0].shape[1] - r.shape[1], 3), np.uint8)]) for r in rows]))
