#!/usr/bin/env python3
"""Takes a few of the book's paintings (already dots, in ../layers) and keeps a share of their dots for the maple
currents page: data.js. Places are in the painting's own frame: its middle is 0, and 1 is half its height (240 px).
    python3 make-data.py"""
import re, json, random
random.seed(7)
def load(path, const):
    s = open('../layers/' + path).read()
    return json.loads(re.search(r'const ' + const + r' = (\{.*\});', s, re.S).group(1))
def keep(p, n, part=None, lift=0, withWay=False):
    idx = [i for i in range(len(p['x'])) if part is None or p['p'][i] == part]
    idx = random.sample(idx, min(n, len(idx)))
    idx.sort(key=lambda i: (p['y'][i], p['x'][i]))
    pal = p['palette']
    if lift:  # lift the darkest colours a little, so a dark trunk is seen on a dark page
        def up(h):
            r, g, b = (int(h[k:k + 2], 16) for k in (1, 3, 5)); m = max(r, g, b)
            if m < 90: f = 90 / max(m, 1); r, g, b = (min(255, int(v * f) + 14) for v in (r, g, b))
            return '#%02x%02x%02x' % (r, g, b)
        pal = [up(h) for h in pal]
    return {'pal': pal, 'x': [round((p['x'][i] - 320) / 240, 3) for i in idx], 'y': [round((p['y'][i] - 240) / 240, 3) for i in idx],
            'c': [p['c'][i] for i in idx], **({'a': [p['a'][i] for i in idx]} if withWay else {}), **({'p': [p['p'][i] for i in idx], 'parts': p['parts']} if 'p' in p and part is None else {})}
maple = load('paintings-maple.js', 'MAPLE_TREE')['tree']
autumn = load('paintings-autumn.js', 'AUTUMN'); land = load('paintings-land.js', 'PAINTINGS_LAND')
galaxy = load('paintings-galaxy.js', 'PAINTINGS_GALAXY'); birds = load('paintings-bird.js', 'BIRDS')
out = {
  'maple_left': keep(maple, 650, 0), 'maple_right': keep(maple, 650, 1), 'maple_top': keep(maple, 800, 2), 'maple_trunk': keep(maple, 520, 3, lift=1),
  'leaf': keep(autumn['leaf'], 700), 'ground': keep(autumn['ground'], 900), 'river': keep(land['river'], 1300),
  'maple_full': keep(maple, 6000, None, lift=1, withWay=True),
  'galaxy': keep(galaxy['galaxy'], 2000), 'bird': keep(birds['flat'], 1100),
}
open('data.js', 'w').write('// Written by make-data.py from the paintings in ../layers (the maple, its leaf and ground, a river, a galaxy, a bird).\n'
                           'const PAINTED = ' + json.dumps(out, separators=(',', ':')) + ';\n')
print({k: len(v['x']) for k, v in out.items()})
