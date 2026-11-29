#!/usr/bin/env python3
"""The paintings of the rings, drawn by hand in code and written as dots.

    python3 playground/demos/rings/make-paintings.py

Each painting is drawn on a canvas as shapes, each shape in one colour of its palette (and some
shapes in a scatter of colours). Dots are then scattered evenly over what is painted, each taking
its shape's colour. A thing that may turn in space is given a depth for each dot ("z"): near the
edge of its outline it is thin, in the middle thick, front and back alike, so it is dots in space
and never a surface. Needs numpy and Pillow. Writes paintings-rings.js beside this file.
"""
import json, math
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
rng = np.random.default_rng(7)

# THE BOOK'S COLOURS. One warm light for people; and the colours of the world, which are in people
# too (a person's dots are mostly the warm light, with some of each of these).
SKIN = '#f3e6cc'
GOLD = '#ffd58a'
SKY = '#8fb4d9'
DEEP = '#4f6f9c'
LEAF = '#86b874'
MOSS = '#4f7d4c'
EARTH = '#a8835a'
SOIL = '#6b5038'
HEART = '#e8675f'
WATER = '#5fb3b3'
DUST = '#5d6478'
PALE = '#c8cbd6'
FEATHER = '#b9c6d8'
FUR = '#c9a36e'

WORLD_IN_ME = [(SKIN, 0.78), (GOLD, 0.06), (SKY, 0.05), (LEAF, 0.04), (EARTH, 0.04), (WATER, 0.03)]


class Canvas:
    """A canvas of so many pixels, on which each shape is drawn as the number of its colour."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.layers = []  # (mask, colours: [(hex, share)])

    def shape(self, colours, draw):
        img = Image.new('L', (self.w, self.h), 0)
        draw(ImageDraw.Draw(img), self.w, self.h)
        self.layers.append((np.array(img) > 127, colours if isinstance(colours, list) else [(colours, 1)]))

    def dots(self, n, depth=0.0, soft=0.0):
        """n dots over all that is painted. depth: how thick it is in its middle, as a share of the
        canvas's width (front and back). soft: dots thin out toward the edge."""
        owner = np.full((self.h, self.w), -1, np.int16)
        for k, (mask, _) in enumerate(self.layers):
            owner[mask] = k
        painted = owner >= 0
        dist = distance(painted) if (depth or soft) else None
        weight = painted.astype(np.float64)
        if soft:
            weight *= np.clip(dist / (soft * self.w), 0, 1) ** 1.5
        flat = weight.ravel() / weight.sum()
        pick = rng.choice(flat.size, size=n, p=flat)
        ys, xs = np.divmod(pick, self.w)
        x = xs + rng.random(n)
        y = ys + rng.random(n)
        palette, c = [], []
        for i in range(n):
            colours = self.layers[owner[ys[i], xs[i]]][1]
            hexes = [h for h, _ in colours]
            shares = np.array([s for _, s in colours], float)
            hx = hexes[rng.choice(len(hexes), p=shares / shares.sum())]
            if hx not in palette:
                palette.append(hx)
            c.append(palette.index(hx))
        out = {
            'picture': 'drawn',
            'width': self.w,
            'height': self.h,
            'painted': round(float(painted.mean()), 4),
            'palette': palette,
            'x': [round(float(v), 1) for v in x],
            'y': [round(float(v), 1) for v in y],
            'c': c,
        }
        if depth:
            d = dist[ys, xs]
            top = max(d.max(), 1)
            thick = depth * self.w * np.sqrt(np.clip(d / top, 0, 1))
            side = np.where(rng.random(n) < 0.5, -1, 1)
            out['z'] = [round(float(v), 1) for v in side * thick * rng.random(n) ** 0.35]
        return out


def distance(mask):
    """How far each painted pixel is from the edge, in pixels (by eroding, one pixel at a time)."""
    d = np.zeros(mask.shape, np.float64)
    img = Image.fromarray((mask * 255).astype(np.uint8))
    for step in range(1, 120):
        arr = np.array(img) > 127
        if not arr.any():
            break
        d[arr] = step
        img = img.filter(ImageFilter.MinFilter(3))
    return d


def limb(d, pts, width):
    d.line(pts, fill=255, width=int(width), joint='curve')
    for x, y in (pts[0], pts[-1]):
        r = width / 2
        d.ellipse((x - r, y - r, x + r, y + r), fill=255)


def ell(d, cx, cy, rx, ry):
    d.ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=255)


# ---------------------------------------------------------------
# A PERSON, at the ages of a life. Canvas 300 x 600: the figure's middle is the canvas's middle.
def person(kind):
    c = Canvas(300, 600)
    W = 300

    def body(d, w, h):
        if kind == 'adult':
            ell(d, 150, 92, 34, 40)  # head
            limb(d, [(150, 128), (150, 150)], 30)  # neck
            d.polygon([(100, 160), (200, 160), (190, 330), (110, 330)], fill=255)  # torso
            ell(d, 150, 168, 52, 22)  # shoulders
            limb(d, [(108, 172), (86, 260), (80, 340)], 24)  # arm
            limb(d, [(192, 172), (214, 260), (220, 340)], 24)
            limb(d, [(128, 320), (122, 430), (118, 540)], 32)  # leg
            limb(d, [(172, 320), (178, 430), (182, 540)], 32)
            ell(d, 112, 548, 22, 10)
            ell(d, 188, 548, 22, 10)
        elif kind == 'mother':
            ell(d, 150, 92, 33, 39)
            d.polygon([(118, 80), (182, 80), (192, 170), (108, 170)], fill=255)  # long hair
            limb(d, [(150, 128), (150, 150)], 28)
            ell(d, 150, 168, 46, 20)
            d.polygon([(110, 162), (190, 162), (232, 470), (68, 470)], fill=255)  # dress
            limb(d, [(112, 172), (92, 260), (86, 330)], 22)
            limb(d, [(188, 172), (208, 260), (214, 330)], 22)
            limb(d, [(130, 460), (128, 540)], 24)
            limb(d, [(170, 460), (172, 540)], 24)
            ell(d, 124, 548, 18, 9)
            ell(d, 176, 548, 18, 9)
        elif kind == 'child':
            ell(d, 150, 250, 32, 36)
            limb(d, [(150, 284), (150, 300)], 24)
            d.polygon([(118, 306), (182, 306), (176, 420), (124, 420)], fill=255)
            ell(d, 150, 312, 36, 15)
            limb(d, [(120, 316), (100, 370), (96, 420)], 18)
            limb(d, [(180, 316), (200, 370), (204, 420)], 18)
            limb(d, [(136, 412), (132, 480), (130, 540)], 24)
            limb(d, [(164, 412), (168, 480), (170, 540)], 24)
            ell(d, 126, 546, 16, 8)
            ell(d, 174, 546, 16, 8)
        elif kind == 'baby':
            # curled, as if held: a round body, a big head
            ell(d, 150, 420, 62, 52)
            ell(d, 120, 360, 40, 38)
            limb(d, [(178, 448), (210, 470), (200, 500)], 22)
            limb(d, [(128, 452), (150, 490), (176, 498)], 20)
            limb(d, [(150, 400), (172, 380)], 16)
        elif kind == 'elder':
            # bent a little, with a stick
            ell(d, 166, 118, 32, 37)
            limb(d, [(160, 150), (156, 170)], 26)
            d.polygon([(110, 176), (196, 168), (194, 334), (112, 336)], fill=255)
            ell(d, 152, 180, 48, 22)
            limb(d, [(112, 186), (100, 270), (100, 340)], 22)
            limb(d, [(192, 184), (220, 260), (236, 300)], 22)
            limb(d, [(130, 326), (126, 436), (122, 540)], 30)
            limb(d, [(174, 326), (178, 436), (180, 540)], 30)
            ell(d, 116, 548, 20, 9)
            ell(d, 186, 548, 20, 9)
            limb(d, [(238, 298), (246, 552)], 8)

    c.shape(WORLD_IN_ME, body)
    # its heart: warm, in its chest
    hx, hy, hr = {'adult': (150, 210, 16), 'mother': (150, 210, 15), 'child': (150, 340, 11),
                  'baby': (140, 410, 13), 'elder': (155, 222, 15)}[kind]
    c.shape([(HEART, 0.85), (GOLD, 0.15)], lambda d, w, h: ell(d, hx, hy, hr, hr))
    return c.dots(9000, depth=0.07)


# ---------------------------------------------------------------
def ring():
    c = Canvas(400, 400)

    def draw(d, w, h):
        d.ellipse((20, 20, 380, 380), outline=255, width=7)
    c.shape([(GOLD, 0.8), (SKIN, 0.2)], draw)
    return c.dots(1400)


def dust():
    """Dust: dots everywhere, faint."""
    c = Canvas(640, 480)
    c.shape([(DUST, 0.55), (PALE, 0.15), (DEEP, 0.2), (GOLD, 0.05), (SKY, 0.05)],
            lambda d, w, h: d.rectangle((0, 0, w, h), fill=255))
    p = c.dots(9000)
    p['painted'] = 1.0
    return p


def ground():
    c = Canvas(640, 120)

    def draw(d, w, h):
        pts = [(x, 46 + 6 * math.sin(x / 70) + 3 * math.sin(x / 23)) for x in range(0, 641, 8)]
        d.polygon(pts + [(640, 120), (0, 120)], fill=255)
    c.shape([(SOIL, 0.5), (EARTH, 0.25), (MOSS, 0.2), (LEAF, 0.05)], draw)
    return c.dots(7000, soft=0.05)


def hand():
    c = Canvas(500, 640)

    def draw(d, w, h):
        ell(d, 250, 400, 130, 140)  # palm
        d.rectangle((150, 470, 340, 640), fill=255)  # wrist
        for (x0, y0, x1, y1, wd) in [(150, 330, 118, 150, 50), (210, 290, 200, 70, 54),
                                     (270, 290, 284, 60, 54), (325, 320, 350, 120, 50)]:
            limb(d, [(x0, y0), ((x0 + x1) / 2, (y0 + y1) / 2), (x1, y1)], wd)
        limb(d, [(370, 420), (420, 340), (450, 250)], 52)  # thumb
    c.shape([(SKIN, 0.7), (GOLD, 0.08), (EARTH, 0.08), (LEAF, 0.07), (SKY, 0.07)], draw)
    return c.dots(9000, depth=0.08)


def earth():
    """A painting to go once round a ball: across is round it, down is from its top to its bottom."""
    W, H = 640, 320
    c = Canvas(W, H)
    c.shape([(DEEP, 0.6), (WATER, 0.25), (SKY, 0.15)], lambda d, w, h: d.rectangle((0, 0, w, h), fill=255))

    def land(d, w, h):
        lr = np.random.default_rng(11)
        for _ in range(7):
            cx, cy = lr.uniform(0, w), lr.uniform(0.2 * h, 0.8 * h)
            for _ in range(14):
                x = cx + lr.normal(0, 40)
                y = cy + lr.normal(0, 26)
                r = lr.uniform(14, 34)
                for dx in (-w, 0, w):
                    ell(d, x + dx, y, r * 1.3, r)
    c.shape([(LEAF, 0.45), (MOSS, 0.3), (EARTH, 0.25)], land)

    def poles(d, w, h):
        d.rectangle((0, 0, w, 20), fill=255)
        d.rectangle((0, h - 20, w, h), fill=255)
    c.shape([(PALE, 0.8), (SKIN, 0.2)], poles)
    p = c.dots(12000)
    p['painted'] = 1.0
    return p


def heart():
    c = Canvas(400, 400)

    def draw(d, w, h):
        pts = []
        for k in range(200):
            t = k / 200 * 2 * math.pi
            x = 16 * math.sin(t) ** 3
            y = 13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)
            pts.append((200 + x * 11, 190 - y * 11))
        d.polygon(pts, fill=255)
    c.shape([(HEART, 0.8), (GOLD, 0.1), (SKIN, 0.1)], draw)
    return c.dots(5000, depth=0.12)


def deer():
    c = Canvas(640, 560)

    def draw(d, w, h):
        ell(d, 300, 300, 150, 70)  # body
        limb(d, [(420, 270), (460, 190), (480, 140)], 50)  # neck
        ell(d, 500, 128, 40, 28)  # head
        limb(d, [(520, 128), (552, 140)], 26)  # muzzle
        for x0, x1 in [(190, 180), (240, 236), (370, 380), (420, 430)]:
            limb(d, [(x0, 320), ((x0 + x1) / 2, 420), (x1, 520)], 22)
        limb(d, [(160, 270), (138, 250)], 18)  # tail
        limb(d, [(486, 100), (470, 40), (440, 10)], 8)  # antlers
        limb(d, [(470, 50), (500, 20)], 7)
        limb(d, [(508, 100), (530, 40), (560, 12)], 8)
        limb(d, [(528, 48), (500, 22)], 7)
        ell(d, 470, 92, 12, 18)  # ear
    c.shape([(FUR, 0.6), (EARTH, 0.25), (SKIN, 0.1), (GOLD, 0.05)], draw)
    c.shape([(HEART, 0.85), (GOLD, 0.15)], lambda d, w, h: ell(d, 400, 310, 22, 22))
    return c.dots(9000, depth=0.06)


def bird():
    c = Canvas(640, 400)

    def draw(d, w, h):
        ell(d, 320, 220, 110, 48)  # body
        ell(d, 432, 186, 38, 34)  # head
        d.polygon([(466, 180), (520, 192), (466, 200)], fill=255)  # beak
        d.polygon([(220, 210), (110, 180), (80, 240), (220, 240)], fill=255)  # tail
        d.polygon([(250, 200), (320, 190), (380, 196), (300, 40), (180, 20)], fill=255)  # wing up
    c.shape([(FEATHER, 0.6), (SKY, 0.25), (PALE, 0.1), (GOLD, 0.05)], draw)
    c.shape([(HEART, 0.85), (GOLD, 0.15)], lambda d, w, h: ell(d, 380, 228, 18, 18))
    return c.dots(7000, depth=0.05)


def fish():
    c = Canvas(640, 360)

    def draw(d, w, h):
        ell(d, 300, 180, 180, 76)
        d.polygon([(130, 180), (40, 100), (64, 180), (40, 260)], fill=255)  # tail
        d.polygon([(260, 110), (330, 60), (360, 112)], fill=255)  # fin
        d.polygon([(280, 250), (320, 300), (350, 250)], fill=255)
    c.shape([(WATER, 0.55), (SKY, 0.25), (PALE, 0.1), (GOLD, 0.1)], draw)
    c.shape([(HEART, 0.85), (GOLD, 0.15)], lambda d, w, h: ell(d, 380, 190, 18, 18))
    return c.dots(7000, depth=0.05)


def tree():
    c = Canvas(600, 760)
    tr = np.random.default_rng(5)
    twigs = []

    def branch(d, x, y, angle, length, width, depth):
        x2 = x + length * math.cos(angle)
        y2 = y - length * math.sin(angle)
        limb(d, [(x, y), (x2, y2)], width)
        if depth == 0:
            twigs.append((x2, y2))
            return
        for turn in (-0.45, 0.4):
            branch(d, x2, y2, angle + turn + tr.normal(0, 0.12), length * 0.74, width * 0.66, depth - 1)

    def wood(d, w, h):
        limb(d, [(300, 640), (300, 470)], 46)
        branch(d, 300, 480, math.pi / 2, 120, 34, 5)
        # roots, under the ground
        for a in (-0.3, -0.9, -1.6, -2.3, -2.85):
            limb(d, [(300, 630), (300 + 120 * math.cos(a), 640 - 90 * math.sin(a))], 12)

    c.shape([(EARTH, 0.55), (SOIL, 0.35), (GOLD, 0.1)], wood)

    def leaves(d, w, h):
        for x, y in twigs:
            for _ in range(3):
                ell(d, x + tr.normal(0, 18), y + tr.normal(0, 18), tr.uniform(16, 30), tr.uniform(14, 26))
    c.shape([(LEAF, 0.5), (MOSS, 0.3), (GOLD, 0.12), (SKY, 0.08)], leaves)
    return c.dots(14000, depth=0.05)


# THE THREADS AND THE CIRCLES. The last scenes set every thing at a centre of overlapping circles:
# nineteen circles, each through the centres of its neighbours. R is how far apart two centres are,
# as a share of the scene's width. Each thread joins two neighbours, along the flower's own lines,
# and is also an arrow, so dots run along it: "follow the movements".
R = 0.118
def _nodes():
    out = [(0.0, 0.0)]
    for k in range(6):
        a = math.pi / 3 * k
        out.append((R * math.cos(a), R * math.sin(a)))
    for k in range(6):
        a = math.pi / 3 * k
        out.append((2 * R * math.cos(a), 2 * R * math.sin(a)))
        a2 = a + math.pi / 6
        out.append((math.sqrt(3) * R * math.cos(a2), math.sqrt(3) * R * math.sin(a2)))
    return out
NODES = _nodes()
WHO = ['me', 'heart', 'mother', 'father', 'mind', 'child', 'hand',
       'deer', 'tree', 'bird', 'bee', 'sun', 'bloom', 'cloud', 'earth', 'moon', 'fish', 'wave', 'fawn']
PLACES = {who: (round(x, 4), round(y, 4)) for who, (x, y) in zip(WHO, NODES)}
LINKS = [(a, b) for i, a in enumerate(WHO) for b in WHO[i + 1:]
         if abs(math.dist(PLACES[a], PLACES[b]) - R) < 0.01 or
         (a == 'me' and math.dist(PLACES[a], PLACES[b]) < 2.1 * R)]


def threads():
    W, H = 640, 480
    c = Canvas(W, H)
    arrows = []
    px = lambda p: (W / 2 + p[0] * W, H / 2 + p[1] * W)

    def draw(d, w, h):
        for k, (a, b) in enumerate(LINKS):
            (x0, y0), (x1, y1) = px(PLACES[a]), px(PLACES[b])
            mx, my = (x0 + x1) / 2, (y0 + y1) / 2
            nx, ny = -(y1 - y0), x1 - x0
            bend = 0.06 * (1 if k % 2 else -1)
            cx, cy = mx + nx * bend, my + ny * bend
            pts = []
            for s in np.linspace(0, 1, 24):
                x = (1 - s) ** 2 * x0 + 2 * (1 - s) * s * cx + s * s * x1
                y = (1 - s) ** 2 * y0 + 2 * (1 - s) * s * cy + s * s * y1
                pts.append((x, y))
            d.line(pts, fill=255, width=2, joint='curve')
            # the arrow, in shares of the painting's width from its middle; every other one runs back
            way = pts if k % 3 else pts[::-1]
            arrows.append([[round((x - W / 2) / W, 4), round((y - H / 2) / W, 4)] for x, y in way[::3]])
    c.shape([(GOLD, 0.55), (SKIN, 0.25), (SKY, 0.1), (LEAF, 0.1)], draw)
    p = c.dots(9000)
    return p, arrows


def sun():
    c = Canvas(400, 400)
    c.shape([(GOLD, 0.7), (SKIN, 0.2), (HEART, 0.1)], lambda d, w, h: ell(d, 200, 200, 150, 150))
    return c.dots(5000, soft=0.25)


def flows(paths, W=640, H=640, width=3, colours=None):
    """Lines of dots that are also arrows: each path, drawn, and handed back as an arrow (in
    shares of the painting's width, from its middle), so that its dots run along it."""
    c = Canvas(W, H)
    c.shape(colours or [(GOLD, 0.45), (SKIN, 0.3), (SKY, 0.15), (LEAF, 0.1)],
            lambda d, w, h: [d.line(p, fill=255, width=width, joint='curve') for p in paths])
    arrows = [[[round((x - W / 2) / W, 4), round((y - H / 2) / W, 4)] for x, y in p] for p in paths]
    return c, arrows


ARROWS = {}


def flower(kind):
    """THE SHARED CENTRE IS NEVER DRAWN: it cannot be seen or measured, being between all that can.
    What is drawn is the flow round each thing and through the place they share. "two": one flow
    round two things, crossing between them, a figure of eight. "seed", "life": the flow round
    each circle of the flower, seven and nineteen, every one running through its neighbours."""
    W = H = 640
    if kind == 'two':
        paths = []
        for k, s in enumerate((0.8, 0.9, 1.0, 1.1, 1.2)):
            a = 150 * s
            pts = []
            for t in np.linspace(0, 2 * math.pi, 49):
                q = 1 + math.sin(t) ** 2
                pts.append((W / 2 + a * math.cos(t) / q, H / 2 + a * 1.6 * math.sin(t) * math.cos(t) / q))
            paths.append(pts)
        c, arrows = flows(paths, width=3)
        ARROWS[kind] = arrows
        return c.dots(5000)
    r = 100
    cs = [(W / 2, H / 2)] + [(W / 2 + r * math.cos(math.pi / 3 * k), H / 2 + r * math.sin(math.pi / 3 * k)) for k in range(6)]
    if kind == 'life':
        for k in range(6):
            a = math.pi / 3 * k
            cs.append((W / 2 + 2 * r * math.cos(a), H / 2 + 2 * r * math.sin(a)))
            a2 = a + math.pi / 6
            cs.append((W / 2 + math.sqrt(3) * r * math.cos(a2), H / 2 + math.sqrt(3) * r * math.sin(a2)))
    paths = []
    for n, (x, y) in enumerate(cs):
        turn = 1 if n % 2 == 0 else -1
        paths.append([(x + r * math.cos(turn * t), y + r * math.sin(turn * t)) for t in np.linspace(0, 2 * math.pi, 37)])
    c, arrows = flows(paths, width=3)
    ARROWS[kind] = arrows
    return c.dots(6000 if kind == 'life' else 4000)


def mind():
    """A head, and in it a turning spiral: what thinks."""
    c = Canvas(400, 400)
    c.shape([(SKIN, 0.8), (SKY, 0.2)], lambda d, w, h: d.ellipse((90, 40, 310, 300), outline=255, width=8))

    def spiral(d, w, h):
        pts = [(200 + 6 * t * math.cos(t), 170 + 6 * t * math.sin(t)) for t in np.linspace(0, 16, 300)]
        d.line(pts, fill=255, width=7, joint='curve')
    c.shape([(GOLD, 0.6), (SKY, 0.4)], spiral)
    c.shape([(SKIN, 1)], lambda d, w, h: limb(d, [(200, 300), (200, 360)], 60))
    return c.dots(4000, depth=0.05)


def bee():
    c = Canvas(400, 300)
    c.shape([(GOLD, 0.8), (SOIL, 0.2)], lambda d, w, h: ell(d, 200, 170, 80, 50))
    c.shape([(SOIL, 1)], lambda d, w, h: [d.rectangle((x, 120, x + 16, 220), fill=255) for x in (170, 205, 240)])
    c.shape([(PALE, 0.7), (SKY, 0.3)], lambda d, w, h: (ell(d, 170, 90, 50, 36), ell(d, 240, 84, 50, 36)))
    c.shape([(SOIL, 1)], lambda d, w, h: ell(d, 112, 160, 30, 28))
    return c.dots(3000, depth=0.05)


def bloom():
    c = Canvas(400, 500)
    c.shape([(MOSS, 0.6), (LEAF, 0.4)], lambda d, w, h: (limb(d, [(200, 250), (210, 380), (200, 490)], 12),
                                                         ell(d, 250, 400, 44, 16)))

    def petals(d, w, h):
        for k in range(6):
            a = math.pi / 3 * k
            ell(d, 200 + 70 * math.cos(a), 180 + 70 * math.sin(a), 52, 52)
    c.shape([(HEART, 0.4), (SKIN, 0.3), (GOLD, 0.3)], petals)
    c.shape([(GOLD, 1)], lambda d, w, h: ell(d, 200, 180, 42, 42))
    return c.dots(4000, depth=0.05)


def cloud():
    c = Canvas(500, 400)

    def draw(d, w, h):
        for x, y, r in [(170, 140, 70), (250, 110, 90), (330, 140, 70), (250, 170, 70), (120, 170, 50), (380, 170, 50)]:
            ell(d, x, y, r, r * 0.8)
    c.shape([(PALE, 0.6), (SKY, 0.3), (SKIN, 0.1)], draw)
    c.shape([(SKY, 0.6), (WATER, 0.4)], lambda d, w, h: [limb(d, [(x, 240), (x - 14, 390)], 5)
                                                          for x in range(130, 400, 30)])
    return c.dots(4000, depth=0.06)


def moon():
    c = Canvas(400, 400)
    img_a = Image.new('L', (400, 400), 0)
    ImageDraw.Draw(img_a).ellipse((60, 60, 340, 340), fill=255)
    img_b = Image.new('L', (400, 400), 0)
    ImageDraw.Draw(img_b).ellipse((130, 30, 400, 300), fill=255)
    c.layers.append(((np.array(img_a) > 127) & ~(np.array(img_b) > 127), [(PALE, 0.7), (SKIN, 0.2), (GOLD, 0.1)]))
    return c.dots(3000, depth=0.05)


def wave():
    c = Canvas(640, 300)

    def draw(d, w, h):
        for k, y0 in enumerate((110, 170, 230)):
            pts = [(x, y0 + 26 * math.sin(x / 60 + k)) for x in range(0, 641, 6)]
            d.line(pts, fill=255, width=14 - 3 * k, joint='curve')
    c.shape([(WATER, 0.5), (SKY, 0.3), (DEEP, 0.2)], draw)
    return c.dots(4000)


if __name__ == '__main__':
    out = {}
    for kind in ('adult', 'mother', 'child', 'baby', 'elder'):
        out['person_' + kind] = person(kind)
    out['ring'] = ring()
    out['dust'] = dust()
    out['ground'] = ground()
    out['hand'] = hand()
    out['earth'] = earth()
    out['heart'] = heart()
    out['deer'] = deer()
    out['bird'] = bird()
    out['fish'] = fish()
    out['tree'] = tree()
    out['sun'] = sun()
    for kind in ('two', 'seed', 'life'):
        out['flower_' + kind] = flower(kind)
    out['mind'] = mind()
    out['bee'] = bee()
    out['bloom'] = bloom()
    out['cloud'] = cloud()
    out['moon'] = moon()
    out['wave'] = wave()
    out['threads'], arrows = threads()
    (HERE / 'paintings-rings.js').write_text(
        '// Written by make-paintings.py: the paintings of the rings, as dots.\n'
        'const RINGS = ' + json.dumps(out, separators=(',', ':')) + ';\n')
    (HERE / 'threads.json').write_text(json.dumps({'places': PLACES, 'R': R, 'arrows': arrows, 'flower': ARROWS}, indent=1))
    print({k: len(v['x']) for k, v in out.items()})
