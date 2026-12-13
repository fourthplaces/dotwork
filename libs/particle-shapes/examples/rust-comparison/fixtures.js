/* PUBLIC COMPARISON FIXTURES. Original pictures made of seeded arithmetic: no assets, no artwork.

   catalog, build, DEFAULTS and lookOf stand where a work atlas would for the comparison host.
   build(entry) -> { ground, look, rate(settings), clock(at), frame(seconds, settings) }. A frame is a
   3-point stroke frame (src/motion/frames.js), written over at the next asking. It depends only on the
   moment and settings.hidden, and loops every 36 s. life, length and size belong to the stroke finish.

   hillside is a native Brushwork book (no strokes), moved by the Rust engine alone. It is not in the
   catalog. cottage, window and smoke share one local frame whose origin is the foundation, so giving
   the three holds one `at` and one `size` keeps them registered, and resizing keeps the house planted.

   Places in a frame are page units (2.4 x 1.8, origin at the centre, y down). Places in the book's
   paintings are pixels of that painting. */
import { seedOf, sourceOf } from '../../src/chance.js';

const TAU = Math.PI * 2;
const LOOP = 36; // seconds: also the period of the stroke finish's drift

export const catalog = Object.freeze([
  Object.freeze({
    id: 'tide',
    title: 'Tide',
    kind: 'living',
    loop: LOOP,
    note: 'A nocturnal ocean: rolling ribbons of petrol, indigo, sea-green and gold under a pale moon.'
  })
]);

export const DEFAULTS = Object.freeze({
  hidden: Object.freeze([]),
  speed: 1,
  life: 1,
  length: 1,
  size: 1
});

const clamp = (v, least, most) => Math.max(least, Math.min(most, v));
const mix = (a, b, t) => a.map((v, k) => v + (b[k] - v) * clamp(t, 0, 1));
// (steps of 4, so that a book made of these colours keeps a small palette)
const byte = v => clamp(Math.round(v / 4) * 4, 0, 255);
const smooth = (v, from, to) => {
  const t = clamp((v - from) / (to - from), 0, 1);
  return t * t * (3 - 2 * t);
};

/* ---- Tide ---- */

const GROUND = [7, 12, 30];
const HORIZON = -0.16;
const MOON = { x: 0.5, y: -0.52, r: 0.125 };
// a travelling mark crosses this much and comes round again, out of sight past the page's sides
const SPAN = 2.7;
const round = x => ((((x + SPAN / 2) % SPAN) + SPAN) % SPAN) - SPAN / 2;

const LOOK = Object.freeze({
  mark: 'brush',
  blend: 'paint',
  wideBy: 1,
  vary: 0.2,
  strength: 1,
  vivid: 1.08,
  fat: 1.25,
  big: 1.12,
  bristles: 5,
  dry: 0.35,
  grain: 0.35,
  dab: 0.55,
  longest: 14,
  glow: 0.07,
  glowWide: 3.5,
  trail: 0
});

// Three places along y = level(x), tail first, the head at x.
function along(path, at, x, long, level) {
  for (let k = 0; k < 3; k++) {
    const px = x - long * (1 - k / 2);
    path[at + k * 2] = px;
    path[at + k * 2 + 1] = level(px);
  }
}

// Three places round a circle, the head at `angle`.
function arc(path, at, radius, angle, long) {
  const sweep = Math.min(1.2, long / Math.max(radius, 0.001));
  for (let k = 0; k < 3; k++) {
    const a = angle - sweep * (1 - k / 2);
    path[at + k * 2] = MOON.x + Math.cos(a) * radius;
    path[at + k * 2 + 1] = MOON.y + Math.sin(a) * radius;
  }
}

/* Each family below adds marks. A mark is { part, rgb, size, z, pose(T, path, at) }: pose writes its
   three places at T (0 to 1 of the loop) and answers how much of it is seen. */

function sky(add, rnd) {
  for (let i = 0; i < 17000; i++) {
    const x0 = rnd() * 2.52 - 1.26,
      v = -0.92 + rnd() * (HORIZON + 0.92);
    const height = (v + 0.92) / (HORIZON + 0.92);
    let rgb =
      height < 0.6
        ? mix([9, 11, 38], [22, 30, 80], height / 0.6)
        : mix([22, 30, 80], [20, 70, 92], (height - 0.6) / 0.4);
    const current = Math.sin(2.2 * x0 + 17 * v + Math.sin(3 * x0));
    if (current > 0.5) rgb = mix(rgb, [36, 104, 116], current - 0.5);
    if (current < -0.55) rgb = mix(rgb, [62, 40, 112], current * -1 - 0.55);
    const near = ((x0 - MOON.x) ** 2 + (v - MOON.y) ** 2) / 0.06;
    rgb = mix(rgb, [98, 122, 154], 0.7 * Math.exp(-near));
    const shade = (rnd() - 0.5) * 14,
      long = 0.022 + rnd() * 0.045;
    const level = (x, T) =>
      v +
      0.05 * Math.sin(2.2 * x + 6 * v - TAU * T) +
      0.022 * Math.sin(5.3 * x - 11 * v + TAU * 2 * T);
    add('sky', rgb.map(c => c + shade), 0.9 + rnd() * 0.95, 0.2, (T, path, at) => {
      along(path, at, x0 + 0.04 * Math.sin(TAU * T + 5 * v), long, x => level(x, T));
      return 1;
    });
  }
}

function stars(add, rnd) {
  for (let i = 0; i < 900; i++) {
    let x, y;
    do {
      x = rnd() * 2.4 - 1.2;
      y = -0.9 + rnd() ** 1.4 * 0.66;
    } while (Math.hypot(x - MOON.x, y - MOON.y) < MOON.r * 2.4);
    const rgb = rnd() < 0.2 ? [240, 204, 134] : [184, 200, 236];
    const beat = 2 + Math.floor(rnd() * 5),
      phase = rnd() * TAU,
      most = 0.35 + rnd() * 0.65;
    add('stars', rgb, 0.3 + rnd() ** 3 * 0.75, 0.2, (T, path, at) => {
      for (let k = 0; k < 3; k++) {
        path[at + k * 2] = x;
        path[at + k * 2 + 1] = y;
      }
      return most * (0.65 + 0.35 * Math.sin(TAU * beat * T + phase));
    });
  }
}

function moon(add, rnd) {
  // the light round it: a slow swirl, once round in a loop
  for (let i = 0; i < 2600; i++) {
    const out = rnd() ** 1.7 * 2.2,
      radius = MOON.r * (1.08 + out),
      angle = rnd() * TAU,
      long = 0.012 + rnd() * 0.035,
      seen = 0.05 + 0.5 * (1 - out / 2.2) ** 2;
    const rgb = mix([220, 192, 132], [72, 102, 152], out / 1.3);
    add('moon', rgb, 0.65 + rnd() * 0.85, 0.16, (T, path, at) => {
      arc(path, at, radius, angle + TAU * T, long);
      return seen;
    });
  }
  const maria = [
    [-0.3, -0.22, 0.42],
    [0.27, 0.08, 0.34],
    [-0.04, 0.42, 0.27]
  ];
  for (let i = 0; i < 2900; i++) {
    const share = Math.sqrt(rnd()),
      angle = rnd() * TAU,
      long = 0.006 + rnd() * 0.012;
    const u = share * Math.cos(angle),
      v = share * Math.sin(angle);
    let rgb = mix([246, 238, 206], [212, 202, 172], (share - 0.72) / 0.28);
    for (const [x, y, wide] of maria)
      rgb = mix(rgb, [180, 188, 192], 1.1 - Math.hypot(u - x, v - y) / wide);
    const shade = (rnd() - 0.5) * 16;
    add('moon', rgb.map(c => c + shade), 0.8 + rnd() * 0.6, 0.15, (T, path, at) => {
      arc(path, at, share * MOON.r, angle + 0.05 * Math.sin(TAU * T + share * 9), long);
      return 1;
    });
  }
}

function farSea(add, rnd) {
  for (let i = 0; i < 9000; i++) {
    const x0 = rnd() * 2.52 - 1.26,
      down = rnd() ** 1.3,
      y = HORIZON + down * 0.25,
      phase = rnd() * TAU,
      long = 0.012 + rnd() * 0.035 * (0.4 + down);
    let rgb = mix([58, 118, 132], [13, 56, 76], down * 1.8);
    if (Math.sin(y * 190 + Math.sin(x0 * 5)) > 0.45) rgb = mix(rgb, [30, 40, 96], 0.75);
    rgb = mix(rgb, [164, 170, 142], 0.5 * Math.exp(-(((x0 - MOON.x) / 0.19) ** 2)));
    const shade = (rnd() - 0.5) * 16;
    add('sea', rgb.map(c => c + shade), 0.6 + rnd() * 0.65, 0.1, (T, path, at) => {
      along(
        path,
        at,
        x0 + 0.018 * Math.sin(TAU * 2 * T + phase),
        long,
        x => y + 0.004 * Math.sin(26 * x + 90 * y - TAU * 3 * T)
      );
      return 1;
    });
  }
}

// Far to near. `flow` is how many spans its marks travel in a loop, `roll` how many swells pass.
const BANDS = [
  { y: -0.05, rise: 0.012, deep: 0.11, k: 9, roll: 2, flow: 0, marks: 3000 },
  { y: 0.04, rise: 0.022, deep: 0.13, k: 7.5, roll: 3, flow: 0, marks: 3800 },
  { y: 0.16, rise: 0.035, deep: 0.16, k: 6, roll: 3, flow: 1, marks: 5000 },
  { y: 0.3, rise: 0.05, deep: 0.18, k: 5, roll: 4, flow: -1, marks: 6400 },
  { y: 0.45, rise: 0.063, deep: 0.2, k: 4.3, roll: 4, flow: 1, marks: 7400 },
  { y: 0.61, rise: 0.072, deep: 0.22, k: 3.6, roll: 5, flow: -1, marks: 8200 },
  { y: 0.79, rise: 0.078, deep: 0.2, k: 3.1, roll: 5, flow: 1, marks: 8200 }
].map((band, j) => ({ ...band, j, phase: j * 2.1, way: band.flow < 0 ? -1 : 1 }));

// a swell that leans forward, from -1 to 1
const swell = (band, x, T, lag) => {
  const turn = band.k * x + band.phase + lag - TAU * band.roll * band.way * T;
  return Math.sin(turn + 0.6 * Math.sin(turn));
};

// how high the water lies at x, `down` (0 to 1) below a band's crest
const water = (band, down, x, T) =>
  band.y +
  down * band.deep -
  band.rise * (1 - 0.5 * down) * swell(band, x, T, down * 2.2) +
  0.011 * Math.sin(2.1 * band.k * x - TAU * (band.roll + 1) * band.way * T + down * 9);

// where a travelling mark that began at x0 is at T
const carried = (band, x0, T, phase) =>
  band.flow ? round(x0 + band.flow * SPAN * T) : x0 + 0.03 * Math.sin(TAU * T + phase);

function waves(add, rnd) {
  const ribbons = 22;
  const tones = [
    [28, 118, 108],
    [38, 162, 164],
    [10, 66, 88],
    [32, 36, 102],
    [14, 84, 100]
  ];
  for (const band of BANDS) {
    const lines = Array.from({ length: ribbons }, (_, r) => {
      const down = (r + rnd() * 0.35) / ribbons;
      let rgb = tones[Math.floor(rnd() * tones.length)];
      if (r === 0) rgb = [118, 216, 202];
      else if (down < 0.55 && rnd() < 0.1) rgb = [188, 148, 78];
      rgb = mix(rgb, [8, 15, 44], 0.62 * down);
      return { down, rgb: mix(rgb, [34, 74, 102], 0.45 * (1 - band.j / 6)) };
    });
    for (let i = 0; i < band.marks; i++) {
      const line = lines[i % ribbons],
        x0 = rnd() * SPAN - SPAN / 2,
        down = line.down + (rnd() + rnd() - 1) * 0.04,
        phase = rnd() * TAU,
        long = (0.016 + rnd() * 0.034) * (0.6 + band.j * 0.09),
        shade = (rnd() - 0.5) * 24;
      add(
        'waves',
        line.rgb.map(c => c + shade),
        (0.65 + rnd() * 0.75) * (0.75 + band.j * 0.09),
        0.05 - band.j * 0.02,
        (T, path, at) => {
          along(path, at, carried(band, x0, T, phase), long * band.way, x =>
            water(band, down, x, T)
          );
          return 1;
        }
      );
    }
  }
}

function glints(add, rnd) {
  // the moon's road on the water, widening toward us
  for (let i = 0; i < 3200; i++) {
    const down = rnd() ** 1.2,
      y = HORIZON + 0.008 + down * 0.94,
      x = MOON.x + (rnd() + rnd() - 1) * (0.035 + down * 0.24),
      long = 0.006 + rnd() * (0.012 + down * 0.028),
      beat = 3 + Math.floor(rnd() * 7),
      phase = rnd() * TAU;
    const rgb = mix([232, 182, 90], [252, 238, 194], rnd());
    add('glints', rgb, 0.45 + rnd() * 0.6 * (0.6 + down), 0, (T, path, at) => {
      const bob = y + 0.008 * Math.sin(TAU * 3 * T + 31 * y),
        sway = x + 0.012 * Math.sin(TAU * 2 * T + phase);
      along(path, at, sway + long / 2, long, () => bob);
      return 0.06 + 0.9 * (0.5 + 0.5 * Math.sin(TAU * beat * T + phase)) ** 3;
    });
  }
  // gold caught along the nearer crests
  for (let i = 0; i < 1800; i++) {
    const band = BANDS[2 + (i % 5)],
      x0 = rnd() * SPAN - SPAN / 2,
      down = 0.012 + rnd() * 0.05,
      long = 0.008 + rnd() * 0.022,
      beat = 2 + Math.floor(rnd() * 5),
      phase = rnd() * TAU;
    const rgb = mix([204, 150, 66], [250, 220, 142], rnd());
    add('glints', rgb, 0.45 + rnd() * 0.55, -0.08, (T, path, at) => {
      along(path, at, carried(band, x0, T, phase), long * band.way, x => water(band, down, x, T));
      return (0.5 + 0.5 * Math.sin(TAU * beat * T + phase)) ** 2;
    });
  }
}

function foam(add, rnd) {
  for (let i = 0; i < 2520; i++) {
    const band = BANDS[1 + (i % 6)],
      x0 = rnd() * SPAN - SPAN / 2,
      lift = rnd() ** 2 * 0.04,
      long = 0.002 + rnd() * 0.008,
      phase = rnd() * TAU,
      most = 0.35 + rnd() * 0.65;
    const rgb = mix([150, 214, 208], [228, 244, 228], rnd());
    add('foam', rgb, 0.35 + rnd() * 0.6, -0.1, (T, path, at) => {
      const x = carried(band, x0, T, phase);
      along(path, at, x, long * band.way, px => water(band, 0, px, T) - lift);
      return most * smooth(swell(band, x, T, 0), 0.25, 0.95);
    });
  }
}

// every mark of Tide, in the order it is painted: back to front
function tide() {
  const marks = [],
    add = (part, rgb, size, z, pose) => marks.push({ part, rgb: rgb.map(byte), size, z, pose });
  for (const family of [sky, stars, moon, farSea, waves, glints, foam])
    family(add, sourceOf(seedOf('tide/' + family.name)));
  return marks;
}

const phaseOf = seconds =>
  Number.isFinite(seconds) ? (((seconds % LOOP) + LOOP) % LOOP) / LOOP : 0;

function sceneOf(marks, ground, look) {
  const n = marks.length,
    path = new Float32Array(n * 6),
    long = new Float32Array(n),
    keys = new Float32Array(n),
    now = {};
  for (const name of ['seen', 'here', 'size', 'z', 'r', 'g', 'b']) now[name] = new Float32Array(n);
  marks.forEach(({ rgb, size, z }, i) => {
    // (from 0 to under 1, as the painter reads a key, and no two alike)
    keys[i] = ((i + 1) * 0.6180339887498949) % 1;
    now.seen[i] = 1;
    now.size[i] = size;
    now.z[i] = z;
    [now.r[i], now.g[i], now.b[i]] = rgb;
  });
  const frame = { n, places: 3, path, long, keys, now };
  const step = (a, b) => Math.sqrt((path[b] - path[a]) ** 2 + (path[b + 1] - path[a + 1]) ** 2);

  return {
    ground: [...ground],
    look,
    rate: (settings = DEFAULTS) => settings.speed ?? 1,
    clock: at => at,
    frame(seconds, settings = DEFAULTS) {
      const T = phaseOf(seconds),
        hidden = settings.hidden ?? DEFAULTS.hidden;
      for (let i = 0; i < n; i++) {
        const at = i * 6,
          seen = marks[i].pose(T, path, at);
        now.here[i] = hidden.includes(marks[i].part) ? 0 : seen;
        long[i] = step(at, at + 2) + step(at + 2, at + 4);
      }
      return frame;
    }
  };
}

export function build(entry) {
  if (entry?.id !== 'tide') throw new Error('No comparison fixture is called ' + entry?.id);
  return sceneOf(tide(), GROUND, LOOK);
}

export function lookOf(scene, settings = DEFAULTS) {
  return {
    ...scene.look,
    ground: [...scene.ground],
    longest: scene.look.longest * (settings.length ?? 1)
  };
}

/* ---- the hillside: a native book ---- */

const WIDTH = 960;
const HEIGHT = 720;
const HOUSE = 320; // the side of the house's own square painting
const FOOT = HOUSE / 2; // its origin: the middle of the foundation
const SKY_GROUND = '#d8b98c';

/* One painting, and a way to put a dab in it. `held` is the size its hold says: the engine widens a
   dot by it (within limits), so `s` is worked back from the radius wanted on the 960 x 720 page. */
function paintingOf(width, height, held) {
  const art = { width, height, palette: [], x: [], y: [], c: [], s: [], o: [], a: [], rl: [] };
  const colours = new Map();
  const dot = (WIDTH / 260) * 0.85 * clamp(Math.sqrt(held), 0.65, 1.5);
  // (never -0, which JSON would not give back)
  const two = v => Math.round(v * 100) / 100 || 0;
  const dab = (x, y, rgb, radius, angle = 0, rl = 18, opacity = 1) => {
    const colour = '#' + rgb.map(v => byte(v).toString(16).padStart(2, '0')).join('');
    if (!colours.has(colour)) {
      colours.set(colour, art.palette.length);
      art.palette.push(colour);
    }
    art.x.push(two(x));
    art.y.push(two(y));
    art.c.push(colours.get(colour));
    art.s.push(two(radius / dot));
    art.o.push(two(opacity));
    art.a.push(two(((angle % 180) + 180) % 180));
    art.rl.push(two(rl));
  };
  return { art, dab };
}

const degrees = (dx, dy) => (Math.atan2(dy, dx) * 180) / Math.PI;
const shaded = (rgb, by) => rgb.map(v => v + by);

function skyPainting(rnd) {
  const { art, dab } = paintingOf(WIDTH, HEIGHT, 1);
  const sun = [215, 272];
  for (let i = 0; i < 4800; i++) {
    const x = rnd() * WIDTH,
      y = rnd() * 450,
      t = y / 420;
    let rgb =
      t < 0.45
        ? mix([108, 138, 190], [188, 162, 180], t / 0.45)
        : t < 0.72
          ? mix([188, 162, 180], [248, 180, 138], (t - 0.45) / 0.27)
          : mix([248, 180, 138], [255, 218, 140], (t - 0.72) / 0.28);
    rgb = mix(rgb, [255, 242, 192], Math.exp(-((x - sun[0]) ** 2 + (y - sun[1]) ** 2) / 12000));
    dab(x, y, shaded(rgb, (rnd() - 0.5) * 14), 6 + rnd() * 4, 7 * Math.sin(x / 140 + y / 55), 22);
  }
  for (let i = 0; i < 220; i++) {
    const r = Math.sqrt(rnd()) * 27,
      a = rnd() * TAU;
    dab(sun[0] + r * Math.cos(a), sun[1] + r * Math.sin(a), [255, 240, 184], 3.5, degrees(-Math.sin(a), Math.cos(a)), 8);
  }
  return art;
}

function cloudPainting(rnd) {
  const { art, dab } = paintingOf(WIDTH, HEIGHT, 1);
  const clouds = [
    [70, 96, 92, 22],
    [268, 168, 74, 15],
    [430, 70, 118, 26],
    [612, 188, 64, 13],
    [742, 112, 104, 25],
    [900, 222, 78, 14],
    [350, 244, 58, 10]
  ];
  for (const [cx, cy, wide, high] of clouds)
    for (let i = 0; i < 220; i++) {
      const u = rnd() + rnd() - 1,
        v = rnd() + rnd() - 1;
      const rgb = mix([255, 236, 208], [202, 148, 168], 0.5 + v * 0.9);
      dab(
        cx + u * wide,
        cy + v * high * (1 - 0.6 * u * u) - 8 * Math.max(0, Math.sin(u * 9)) * (v < 0),
        shaded(rgb, (rnd() - 0.5) * 10),
        3.5 + rnd() * 4.5,
        (rnd() - 0.5) * 14,
        24,
        0.5 + rnd() * 0.4
      );
    }
  return art;
}

// A hill: dabs from its ridge down to `bottom`, lying along the ridge, lighter at its top.
function hillPainting(rnd, count, ridge, bottom, light, dark, radius) {
  const { art, dab } = paintingOf(WIDTH, HEIGHT, 1);
  for (let i = 0; i < count; i++) {
    const x = rnd() * WIDTH,
      down = rnd() ** 1.35,
      top = ridge(x),
      y = top + down * (bottom - top);
    const furrow = 14 * Math.sin((y - top) / 9 + Math.sin(x / 70) * 2);
    const rgb = shaded(mix(light, dark, down * 1.3), furrow + (rnd() - 0.5) * 20);
    dab(x, y, rgb, radius * (0.75 + rnd() * 0.5), degrees(8, ridge(x + 4) - ridge(x - 4)), 20);
  }
  return art;
}

const farRidge = x => 352 - 34 * Math.sin(x / 150 + 1) - 14 * Math.sin(x / 57);
const midRidge = x => 402 - 30 * Math.sin(x / 180 + 3.6) - 9 * Math.sin(x / 47 + 1);
// its crown is under the house, at x = 620
const knoll = x => 438 + 70 * (1 - Math.cos((x - 620) / 260)) + 5 * Math.sin(x / 61);
const meadowTop = x => 548 + 24 * Math.sin(x / 130 + 2) + 8 * Math.sin(x / 33);

// The house, its lit window and its smoke: three paintings of one frame, x and y from FOOT.
function housePaintings(rnd) {
  const size = HOUSE / WIDTH;
  const between = (a, b) => a + rnd() * (b - a);
  const block = (dab, count, [x0, x1], [y0, y1], rgb, radius, angle, rl = 14, opacity = 1) => {
    for (let i = 0; i < count; i++)
      dab(
        FOOT + between(x0, x1),
        FOOT + between(y0, y1),
        shaded(rgb, (rnd() - 0.5) * 18),
        radius,
        angle,
        rl,
        opacity
      );
  };

  const cottage = paintingOf(HOUSE, HOUSE, size);
  block(cottage.dab, 90, [-60, 60], [0, 6], [146, 112, 62], 3.4, 0, 20, 0.7);
  block(cottage.dab, 380, [-48, 20], [-52, -2], [240, 214, 172], 3.2, 0);
  block(cottage.dab, 200, [20, 48], [-52, -2], [204, 168, 138], 3.2, 90);
  block(cottage.dab, 90, [23, 35], [-100, -68], [150, 88, 70], 2.6, 0);
  block(cottage.dab, 24, [21, 37], [-102, -99], [96, 62, 56], 2.2, 0);
  for (let i = 0; i < 600; i++) {
    // uniform over the roof's triangle: eaves at -50, ridge at -94
    const rise = 1 - Math.sqrt(rnd()),
      x = between(-62, 62) * (1 - rise);
    const rgb = x < 0 ? [190, 98, 66] : [142, 66, 56];
    cottage.dab(FOOT + x, FOOT - 50 - rise * 44, shaded(rgb, (rnd() - 0.5) * 28), 3, x < 0 ? -35 : 35, 18);
  }
  block(cottage.dab, 60, [-62, 62], [-52, -49], [104, 56, 48], 2.2, 0, 22);
  block(cottage.dab, 100, [-28, -10], [-31, -2], [104, 66, 50], 2.4, 90);
  block(cottage.dab, 110, [13, 39], [-40, -14], [108, 70, 52], 2, 0);

  const light = paintingOf(HOUSE, HOUSE, size);
  block(light.dab, 40, [14, 38], [-39, -15], [255, 196, 96], 6, 0, 6, 0.16);
  block(light.dab, 90, [18, 34], [-35, -19], [255, 214, 108], 2.3, 90, 8);
  for (let k = -8; k <= 8; k += 2) {
    light.dab(FOOT + 26 + k, FOOT - 27, [132, 88, 52], 1, 0, 14);
    light.dab(FOOT + 26, FOOT - 27 + k, [132, 88, 52], 1, 90, 14);
  }

  const smoke = paintingOf(HOUSE, HOUSE, size);
  for (let i = 0; i < 160; i++) {
    const u = rnd();
    smoke.dab(
      FOOT + 29 + u * u * 24 + 6 * Math.sin(u * 7) + (rnd() - 0.5) * (4 + u * 15),
      FOOT - 104 - u * 50,
      shaded([240, 226, 218], (rnd() - 0.5) * 12),
      2 + u * 5,
      -60 + 40 * Math.sin(u * 9),
      16,
      0.55 * (1 - u * 0.75)
    );
  }
  return { cottage: cottage.art, window: light.art, smoke: smoke.art };
}

function meadowPainting(rnd) {
  const { art, dab } = paintingOf(WIDTH, HEIGHT, 1);
  for (let i = 0; i < 5200; i++) {
    const x = rnd() * WIDTH,
      top = meadowTop(x),
      down = rnd(),
      y = top + down * (HEIGHT + 6 - top);
    const patch = Math.sin(x / 83 + y / 29) + Math.sin(x / 31 - y / 47);
    const rgb = shaded(mix([232, 188, 80], [150, 118, 50], down), patch * 14 + (rnd() - 0.5) * 24);
    dab(x, y, rgb, 1.8 + down * 1.8, 90 + 14 * Math.sin(x / 44) + (rnd() - 0.5) * 30, 26);
  }
  for (let i = 0; i < 110; i++) {
    const x = rnd() * WIDTH,
      y = meadowTop(x) + 12 + rnd() * (HEIGHT - meadowTop(x) - 16);
    dab(x, y, rnd() < 0.6 ? [255, 240, 208] : [224, 112, 84], 1.6 + rnd() * 1.4, 0, 2);
  }
  return art;
}

function grassPainting(rnd) {
  const { art, dab } = paintingOf(WIDTH, HEIGHT, 1);
  const tones = [
    [126, 102, 44],
    [176, 140, 56],
    [228, 188, 90]
  ];
  for (let clump = 0; clump < 46; clump++) {
    // (thicker and taller at the sides, so that the house is left in the clear)
    const side = rnd() ** 1.8,
      root = clump % 2 ? WIDTH - side * 480 : side * 480,
      tall = 42 + (1 - side) ** 2 * 100;
    for (let blade = 0; blade < 5; blade++) {
      const x = root + (rnd() - 0.5) * 22,
        high = tall * (0.6 + rnd() * 0.55),
        lean = (rnd() - 0.45) * high * 0.6,
        rgb = tones[Math.floor(rnd() * tones.length)];
      for (let k = 0; k < 10; k++) {
        const u = k / 9;
        dab(
          x + lean * u * u,
          HEIGHT + 6 - high * u,
          shaded(rgb, u * 20),
          2.6 * (1 - 0.65 * u),
          degrees(2 * lean * u, -high),
          28
        );
      }
    }
  }
  return art;
}

function hillsideBook() {
  const rnd = name => sourceOf(seedOf('hillside/' + name));
  const paintings = {
    sky: skyPainting(rnd('sky')),
    clouds: cloudPainting(rnd('clouds')),
    'far-hills': hillPainting(rnd('far'), 2800, farRidge, 480, [168, 158, 160], [128, 138, 122], 4.6),
    'mid-hills': hillPainting(rnd('mid'), 3200, midRidge, 570, [190, 164, 94], [112, 116, 68], 4.6),
    knoll: hillPainting(rnd('knoll'), 4400, knoll, HEIGHT + 6, [226, 184, 82], [142, 110, 48], 4.8),
    ...housePaintings(rnd('house')),
    meadow: meadowPainting(rnd('meadow')),
    grass: grassPainting(rnd('grass'))
  };

  const entities = {};
  for (const id of Object.keys(paintings))
    entities[id] = { brush: 0, forms: { main: { painting: id } } };
  entities.clouds.forms.main.runs = { by: [1, 0], speed: 0.006, round: true };

  const page = depth => ({ as: 'main', at: [0, 0], size: 1, depth });
  // one place and size for all of the house, at its foundation: (620, 448) on the page
  const house = depth => ({
    as: 'main',
    at: [(620 - WIDTH / 2) / WIDTH, (448 - HEIGHT / 2) / WIDTH],
    size: HOUSE / WIDTH,
    depth,
    // the layer editor moves the three as one group, rooted at the cottage's hold
    editGroup: 'cottage'
  });

  return {
    name: 'Hillside',
    palette: { ground: SKY_GROUND },
    paintings,
    entities,
    backplates: [
      { id: 'window', pulse: [0.82, 1, 7] },
      // (anchored at the chimney's mouth, 100 above the foundation)
      { id: 'smoke', sway: [0.045, 1.1, (FOOT - 100) / HOUSE] },
      { id: 'meadow', sway: [0.035, 1.2, 1] },
      { id: 'grass', sway: [0.09, 1.5, 1] }
    ],
    scenes: [
      {
        name: 'hillside',
        holds: {
          sky: page(0.9),
          clouds: page(0.76),
          'far-hills': page(0.62),
          'mid-hills': page(0.48),
          knoll: page(0.34),
          cottage: house(0.24),
          window: house(0.235),
          smoke: house(0.23),
          meadow: page(0.12),
          grass: page(0)
        }
      }
    ]
  };
}

export const hillside = hillsideBook();
