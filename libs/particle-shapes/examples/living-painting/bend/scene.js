// The Bend: an 18 s one-way shot of a little boat on a winding river, painted from five
// transparent 960x720 Brushwork planes (sky, clouds, valley, boat, reeds).
//   makeBend(layers) -> { frame(seconds, look, controls), counts, ground, dotsGround }
// Every mark is laid once from its plane and keeps its identity; only marks move, never a plate.
// controls: motion 0..1.6 (0 freezes), depth 0..1.6 (0 flat), stroke 0..1.6 (0 dabs), wind 0..1.6,
// show [sky, clouds, valley, boat and reflection, reeds].
// The look 'Filament' also takes vibration 0..2 (filament.js; 0 leaves the strokes as they are)
// and hold, a time 0..18 at which everything that moves stands while the threads go on quivering
// by `seconds` (null or unset: not held).
// ambient, seconds >= 0 (unset: none), keeps the picture alive after the shot: sky, river, boat bob
// and reflection, grass, clouds and reeds run by it (times motion) without end, while the camera and
// the boat's course still follow `seconds` and stop at 18. A held Filament stands as above.
// clouds: 'air' (default) drifts and reshapes them, 'drift' only drifts them, 'off' hides them.
import { makeFilament } from './filament.js';
import { tide } from '../tide/tide.js';
import { makeWeather } from './weather.js';

const WIDE = 960, HIGH = 720, DURATION = 18, TAU = Math.PI * 2;
const MOST = 101000; // marks, with room to spare under tide's 110000
const MAST = 517;
// Total horizontal parallax travel over the shot, in pixels.
const PARALLAX = { clouds: 1.5, valley: 4, boat: 10, reeds: 32 };
// Relief of each layer, -1..1, positive toward us. The spans do not overlap, so layers never trade places.
const DEPTH = {
  sky: -0.9, clouds: [-0.75, -0.55], valley: [-0.45, 0.2],
  mirrored: 0.26, contact: 0.32, boat: 0.4, reeds: [0.6, 1],
};

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const hash = (i, salt = 0) => {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};
const amount = (v, hi) => clamp(Number.isFinite(Number(v ?? 1)) ? Number(v ?? 1) : 1, 0, hi);

const at = (x, y) => (clamp(y | 0, 0, HIGH - 1) * WIDE + clamp(x | 0, 0, WIDE - 1)) * 4;
const alphaAt = (art, x, y) => art[at(x, y) + 3];

// The direction paint runs in the plane at (x, y): across its dominant gradient, or `rest`
// where the plane is too even to say.
function grain(art, x, y, rest) {
  let xx = 0, yy = 0, xy = 0;
  const light = (px, py) => {
    const p = at(px, py);
    return ((art[p] * 0.3 + art[p + 1] * 0.59 + art[p + 2] * 0.11) * art[p + 3]) / 255;
  };
  for (let j = -4; j <= 4; j += 4) {
    for (let i = -4; i <= 4; i += 4) {
      const gx = light(x + i + 2, y + j) - light(x + i - 2, y + j);
      const gy = light(x + i, y + j + 2) - light(x + i, y + j - 2);
      xx += gx * gx;
      yy += gy * gy;
      xy += gx * gy;
    }
  }
  const sure = Math.hypot(xx - yy, 2 * xy) / (xx + yy + 1e-6);
  if (xx + yy < 1800 || sure < 0.3) return rest;
  return 0.5 * Math.atan2(2 * xy, xx - yy) + Math.PI / 2;
}

// A jittered grid over one plane. visit(id, x, y) is called for every cell.
function grid(spacing, salt, box, visit) {
  const [x0, y0, x1, y1] = box;
  const columns = Math.ceil((x1 - x0) / spacing), rows = Math.ceil((y1 - y0) / spacing);
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < columns; col++) {
      const id = salt + row * columns + col;
      const x = x0 + (col + (row % 2 ? 0.7 : 0.3) + (hash(id, 1) - 0.5) * 0.6) * spacing;
      const y = y0 + (row + 0.5 + (hash(id, 2) - 0.5) * 0.7) * spacing;
      visit(id, x, y);
    }
  }
}

// One mark from the plane, or null where the plane is clear. Its stroke is shortened until both
// ends stay on the paint, so outlines keep their shape.
function mark(art, id, x, y, angle, length, size, opacity) {
  const p = at(x, y), alpha = art[p + 3];
  if (alpha < 110) return null;
  let ux = Math.cos(angle), uy = Math.sin(angle), long = length;
  for (let tries = 0; tries < 3; tries++) {
    const h = long / 2;
    if (alphaAt(art, x + ux * h, y + uy * h) >= 110 && alphaAt(art, x - ux * h, y - uy * h) >= 110) break;
    long *= 0.55;
  }
  let thin = 1;
  for (const [ox, oy] of [[3, 0], [-3, 0], [0, 3], [0, -3]]) {
    if (alphaAt(art, x + ox, y + oy) < 110) thin = 0.75;
  }
  const shade = 0.96 + 0.08 * hash(id, 9);
  // a cut-out's thin edge can keep a pink spill of its chroma key: take back most of that blue
  let blue = art[p + 2];
  if (thin < 1 && art[p] > blue && blue > art[p + 1]) blue = mix(art[p + 1], blue, 0.25);
  return {
    x, y, dx: ux * long, dy: uy * long,
    size: size * (0.85 + 0.3 * hash(id, 7)) * thin,
    r: art[p] * shade, g: art[p + 1] * shade, b: blue * shade,
    opacity: opacity * (alpha / 255),
    key: hash(id, 3), z: 0, phase: hash(id, 4), fine: false,
  };
}

// Backing, underpaint and fine paint of one plane, far to near.
function lay(art, box, salt, spacing, angleAt, skip = null) {
  const marks = [];
  const passes = [
    { step: spacing.back, size: 0.56, length: 1.7, opacity: 1 },
    { step: spacing.under, size: 0.52, length: 1.8, opacity: 0.96 },
    { step: spacing.fine, size: 0.38, length: 2.1, opacity: 0.88, fine: true },
  ];
  passes.forEach((pass, k) => {
    if (!pass.step) return;
    grid(pass.step, salt + k * 100000, box, (id, x, y) => {
      if (skip?.(x, y)) return;
      // overscan beyond the frame repeats the edge paint, so parallax opens no side holes
      const sx = clamp(x, 0, WIDE - 1), sy = clamp(y, 0, HIGH - 1);
      const m = mark(art, id, sx, sy, angleAt(sx, sy, id), pass.step * pass.length * (0.75 + 0.5 * hash(id, 6)),
        pass.step * pass.size, pass.opacity);
      if (!m) return;
      m.x = x;
      m.fine = Boolean(pass.fine);
      marks.push(m);
    });
  });
  return marks;
}

// ---- river -----------------------------------------------------------------------------------

// The water's outline, and its course from the far reach to the foreground.
const WATER = [
  [337, 314], [480, 318], [563, 325], [762, 341], [960, 365], [1000, 368], [1000, 740], [-40, 740],
  [-40, 572], [0, 570], [244, 545], [342, 501], [160, 462], [95, 436], [175, 402], [415, 375], [460, 358],
];
const COURSE = [
  [337, 316], [500, 332], [640, 355], [740, 372], [640, 394], [530, 406], [444, 417], [300, 440],
  [240, 462], [330, 490], [450, 520], [520, 580], [505, 650], [485, 740],
];

function inWater(x, y) {
  let inside = false;
  for (let i = 0, j = WATER.length - 1; i < WATER.length; j = i++) {
    const [ax, ay] = WATER[i], [bx, by] = WATER[j];
    if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
}

// Unit direction downstream at (x, y), eased toward the horizontal of the painted ripples.
function downstream(x, y) {
  let ux = 0, uy = 0;
  for (let i = 0; i + 1 < COURSE.length; i++) {
    const [ax, ay] = COURSE[i], [bx, by] = COURSE[i + 1];
    const vx = bx - ax, vy = by - ay, length = Math.hypot(vx, vy);
    const q = clamp(((x - ax) * vx + (y - ay) * vy) / (length * length));
    const d = Math.hypot(x - ax - vx * q, (y - ay - vy * q) * 2);
    const w = 1 / (d * d * d + 2000);
    ux += (vx / length) * w;
    uy += (vy / length) * w;
  }
  uy *= 0.5;
  const l = Math.hypot(ux, uy) || 1;
  return [ux / l, uy / l];
}

// The angle a water stroke lies at, for a flow of (ux, uy) drawn `flat` times as steep. Where the
// river turns toward vertical the stroke eases over to the near level glints painted there, so
// turns do not stand up as dabs. Only the stroke turns: what moves still moves downstream.
function waterLie(art, x, y, ux, uy, flat = 1) {
  const along = Math.atan((uy * flat) / ux);
  // sin(2a) keeps a level or upright grain level and leans at most 0.3 rad, with no jumps
  const painted = 0.3 * Math.sin(2 * grain(art, x, y, 0));
  return mix(along, painted, smooth(0.45, 0.97, Math.abs(uy)));
}

// ---- paint life ------------------------------------------------------------------------------
// Every mark has its own slow way about the spot it was laid on, set once here.

// a number of the mark's own, 0..1
const own = (m, salt) => hash((m.key * 1e7) | 0, salt);

// A patch's shared turn at (x, y): neighbours nearly agree, patches farther apart do not.
const eddy = (x, y) => 2.4 * Math.sin(x * 0.047 + 1.4 * Math.sin(y * 0.021)) + 2.2 * Math.sin(y * 0.055 - x * 0.017);

// `reach` px to and fro along the painted grain, and `across` of that sideways. The grain is headed
// rightward, so that neighbours in a patch travel together.
function current(m, reach, rate, turn, across = 0) {
  const long = Math.hypot(m.dx, m.dy) || 1;
  const head = m.dx - 0.25 * m.dy < 0 ? -1 : 1;
  m.tx = (head * m.dx) / long;
  m.ty = (head * m.dy) / long;
  m.reach = reach;
  m.rate = rate;
  m.turn = turn;
  m.across = across;
}

// How much land paint may slip: less toward the plane's clear paint, so ridges stay put.
function footing(art, x, y) {
  for (const [far, share] of [[3, 0.15], [7, 0.55]]) {
    for (const [ox, oy] of [[far, 0], [-far, 0], [0, far], [0, -far]]) {
      if (alphaAt(art, x + ox, y + oy) < 110) return share;
    }
  }
  return 1;
}

// ---- planes ----------------------------------------------------------------------------------

// The sky the valley shows, or with `behind` the rest of it, which only the valley was covering.
// The two share one grid, so together they are the whole sky with no cell painted twice.
function skyMarks(art, valley, behind = false) {
  const hidden = (x, y) => {
    for (const [ox, oy] of [[0, 0], [20, 0], [-20, 0], [0, 20], [0, -20], [14, -14], [-14, -14]]) {
      if (alphaAt(valley, x + ox, y + oy) < 250) return false;
    }
    return true;
  };
  const skip = behind ? (x, y) => !hidden(x, y) : hidden;
  const angle = (x, y) => {
    const sun = Math.hypot(x - 575, y - 174);
    if (sun < 72) return Math.atan2(y - 174, x - 575) + Math.PI / 2;
    return grain(art, x, y, -0.45 + 0.3 * Math.sin(x * 0.011 + y * 0.017));
  };
  const marks = lay(art, [-4, -4, 964, 724], 1000000, { back: 9.5, under: 6, fine: 5 }, angle, skip);
  for (const m of marks) {
    const sun = Math.hypot(m.x - 575, m.y - 174);
    m.sun = sun < 48;
    m.z = DEPTH.sky;
    // gentle local eddies; the sun all but holds
    current(m, mix(0.25, 1.9 + 1.1 * own(m, 41), smooth(48, 90, sun)), 0.74 + 0.16 * own(m, 42),
      eddy(m.x, m.y) + (own(m, 43) - 0.5), 0.45 * Math.sin(eddy(m.y + 300, m.x)));
  }
  return marks;
}

const inCottage = (x, y) => x >= 110 && x <= 225 && y >= 202 && y <= 290;
const poplarAt = (x, y) => (y > 150 && y < 290 ? (Math.abs(x - 80) < 25 ? 80 : Math.abs(x - 253) < 25 ? 253 : 0) : 0);

function valleyMarks(art) {
  const angle = (x, y, id) => {
    if (inWater(x, y)) {
      const [ux, uy] = downstream(x, y);
      return waterLie(art, x, y, ux, uy) + (hash(id, 21) - 0.5) * 0.16;
    }
    if (inCottage(x, y)) return grain(art, x, y, 0);
    if (poplarAt(x, y)) return grain(art, x, y, -Math.PI / 2);
    // hills lie along their slopes, the grass banks comb upward
    const rest = y < 285 ? -0.25 * Math.cos(x * 0.016) : -0.55 + 0.25 * Math.sin(x * 0.03 + y * 0.05);
    return grain(art, x, y, rest) + (hash(id, 21) - 0.5) * 0.2;
  };
  const marks = lay(art, [-14, 130, 974, 724], 2000000, { back: 9.5, under: 6, fine: 4.6 }, angle);

  const classify = (m) => {
    const pole = poplarAt(m.x, m.y);
    if (inCottage(m.x, m.y)) m.kind = 'house';
    else if (inWater(m.x, m.y)) {
      m.kind = 'water';
      [m.ux, m.uy] = downstream(m.x, m.y);
      m.span = mix(7, 26, smooth(320, 640, m.y)) * (0.8 + 0.4 * hash((m.key * 1e6) | 0, 22));
    } else if (pole && m.g > m.b * 0.9 && m.y < 285) {
      m.kind = 'poplar';
      m.pole = pole;
    } else m.kind = 'land';
  };
  marks.forEach(classify);

  const extra = (id, x, y, angle_, length, size, opacity, kind) => {
    const m = mark(art, id, x, y, angle_, length, size, opacity);
    if (!m) return null;
    m.kind = kind;
    marks.push(m);
    return m;
  };
  // rooted tufts of bright ochre grass
  grid(8.5, 2400000, [0, 262, 960, 600], (id, x, y) => {
    if (inWater(x, y) || inCottage(x, y) || poplarAt(x, y)) return;
    const p = at(x, y);
    if (!(art[p] > 145 && art[p + 1] > 85 && art[p + 2] < 120)) return;
    const tall = mix(5, 12, smooth(270, 520, y)) * (0.7 + 0.6 * hash(id, 6));
    const m = extra(id, x, y, -Math.PI / 2, 3, 1.1, 0.92, 'grass');
    if (!m) return;
    m.tall = tall;
    m.lean = 0.28 + (hash(id, 23) - 0.5) * 0.6;
    m.r = Math.min(255, m.r * 1.08);
    m.g = Math.min(255, m.g * 1.07);
  });
  // small leaf clusters on the two poplars
  grid(4.5, 2500000, [52, 155, 282, 282], (id, x, y) => {
    const pole = poplarAt(x, y);
    if (!pole || inCottage(x, y) || hash(id, 19) > 0.55) return;
    const p = at(x, y);
    if (art[p + 2] > art[p + 1]) return; // sky or far hill, not leaf
    const m = extra(id, x, y, -Math.PI / 2 + (hash(id, 24) - 0.5), 6, 1.2, 0.85, 'poplar');
    if (m) m.pole = pole;
  });
  // ripple flicks and glints, anchored where they are painted
  grid(9, 2600000, [0, 316, 960, 716], (id, x, y) => {
    if (!inWater(x, y)) return;
    const p = at(x, y);
    const warm = art[p] > 165 && art[p] > art[p + 2] + 35;
    if (!warm && hash(id, 19) > 0.28) return;
    const near = smooth(320, 700, y);
    const [ux, uy] = downstream(x, y);
    const m = extra(id, x, y, waterLie(art, x, y, ux, uy, 0.5), mix(6, 19, near) * (0.6 + 0.8 * hash(id, 6)),
      mix(0.8, 1.5, near), warm ? 0.85 : 0.5, 'glint');
    if (!m) return;
    if (!warm) {
      m.r = mix(m.r, 150, 0.4);
      m.g = mix(m.g, 196, 0.4);
      m.b = mix(m.b, 204, 0.4);
    }
  });
  for (const m of marks) {
    m.z = mix(...DEPTH.valley, clamp((m.y - 200) / 520));
    if (m.kind === 'land') {
      current(m, (0.85 + 0.6 * own(m, 41)) * footing(art, m.x, m.y), 0.62 + 0.33 * own(m, 42),
        eddy(m.x * 1.3, m.y * 1.3) + (own(m, 43) - 0.5) * 2.4);
    } else if (m.kind === 'house' || m.kind === 'poplar' || m.kind === 'grass') {
      // anchored paint only breathes, in a tiny ellipse of its own
      current(m, 0.15 + 0.1 * own(m, 41), 0.8 + 0.6 * own(m, 42), m.phase * TAU);
    }
  }
  return marks;
}

function bounds(art) {
  let x0 = WIDE, y0 = HIGH, x1 = 0, y1 = 0;
  for (let y = 0; y < HIGH; y++) {
    for (let x = 0; x < WIDE; x++) {
      if (art[(y * WIDE + x) * 4 + 3] < 128) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  }
  return x1 >= x0 ? { x0, y0, x1, y1 } : { x0: 406, y0: 236, x1: 629, y1: 496 };
}

function boatMarks(art) {
  const box = bounds(art);
  const cx = (box.x0 + box.x1) / 2, water = box.y1, high = Math.max(1, water - box.y0);
  const area = [box.x0 - 2, box.y0 - 2, box.x1 + 3, box.y1 + 3];
  const angle = (x, y) => grain(art, x, y, y > water - high * 0.2 ? 0.05 : Math.atan2(1, x < MAST ? -0.45 : 0.45));
  const marks = lay(art, area, 3000000, { back: 7, under: 4.8, fine: 3.5 }, angle);

  const mirrored = [];
  grid(5, 3500000, area, (id, x, y) => {
    const p = at(x, y);
    if (art[p + 3] < 110) return;
    const far = clamp((water - y) / high);
    // broken paint: more of it goes missing the farther it falls from the hull
    if (hash(id, 19) < 0.12 + 0.55 * far) return;
    mirrored.push({
      rx: x - cx,
      y: water + 4 + (water - y) * 0.6 + (hash(id, 2) - 0.5) * 4,
      far,
      length: (6 + 9 * hash(id, 6)) * (1 - 0.45 * far),
      size: 1.9 * (1 - 0.45 * far),
      r: art[p] * 0.92, g: art[p + 1] * 0.9, b: art[p + 2] * 0.92 + 8,
      opacity: 0.78 * (1 - 0.65 * far),
      key: hash(id, 3), phase: hash(id, 4),
    });
  });

  // the hull's shadow, and the lit ripples where it meets the water
  const contact = [];
  const half = (box.x1 - box.x0) * 0.45;
  for (let i = 0; i < 170; i++) {
    const id = 3600000 + i;
    const across = hash(id, 1) * 2 - 1, down = hash(id, 2);
    const lit = i >= 135;
    contact.push({
      rx: across * half * (lit ? 1.1 : 1 - down * 0.25),
      ry: lit ? 1 + down * 8 : -2 + down * 11,
      length: lit ? 5 + 9 * hash(id, 6) : 12 + 14 * hash(id, 6),
      size: lit ? 0.9 : 2.1,
      r: lit ? 164 : 13, g: lit ? 194 : 31, b: lit ? 190 : 52,
      opacity: lit ? 0.6 : 0.68 * (1 - 0.5 * down) * (1 - 0.35 * Math.abs(across)),
      key: hash(id, 3), phase: hash(id, 4), lit,
    });
  }
  return { marks, mirrored, contact, cx, water, high, top: box.y0 };
}

function reedMarks(art) {
  const angle = (x, y) => grain(art, x, y, -Math.PI / 2 + (x < 480 ? -0.35 : 0.35));
  const marks = lay(art, [-24, 250, 984, 726], 4000000, { back: 7.5, under: 5.2, fine: 3.9 }, angle);
  for (const m of marks) m.z = mix(...DEPTH.reeds, clamp((m.y - 390) / 340));
  return marks;
}

function cloudMarks(art) {
  const angle = (x, y) => grain(art, x, y, -0.15 + 0.3 * Math.sin(x * 0.05));
  const marks = lay(art, [-4, -4, 964, 260], 5000000, { back: 7.5, under: 5, fine: 3.7 }, angle);
  for (const m of marks) m.z = mix(...DEPTH.clouds, clamp((m.y - 25) / 100));
  return marks;
}

// The boat's way, px from where it was painted: at rest at first, on its painted spot at 8 s,
// and settling 125 px to the right at 18 s.
function course(t) {
  const hermite = (q, a, b, va, vb) => {
    const q2 = q * q, q3 = q2 * q;
    return (2 * q3 - 3 * q2 + 1) * a + (q3 - 2 * q2 + q) * va + (-2 * q3 + 3 * q2) * b + (q3 - q2) * vb;
  };
  return t < 8 ? hermite(t / 8, -95, 0, 0, 13 * 8) : hermite((t - 8) / 10, 0, 125, 13 * 10, 0);
}

// Ambient clock: eases to a stop over the last 1.5 s.
function settle(e) {
  if (e <= 16.5) return e;
  const u = (e - 16.5) / 1.5;
  return 16.5 + 1.5 * (u - (u * u) / 2);
}

export function makeBend(layers) {
  for (const name of ['sky', 'clouds', 'valley', 'boat', 'reeds']) {
    if (layers?.[name]?.length !== WIDE * HIGH * 4) throw new Error(`The Bend: layer ${name} must be 960x720 RGBA`);
  }
  const sky = skyMarks(layers.sky, layers.valley);
  const clouds = cloudMarks(layers.clouds);
  const valley = valleyMarks(layers.valley);
  const boat = boatMarks(layers.boat);
  const reeds = reedMarks(layers.reeds);

  // The sky behind the valley is only seen with the valley hidden, so it is seeded then, once.
  let backdrop = null;

  // Keep within budget by thinning the sky's and valley's fine paint, which has paint beneath.
  const fixed = clouds.length + boat.marks.length + boat.mirrored.length + boat.contact.length + reeds.length;
  const over = fixed + sky.length + valley.length - MOST;
  const fine = (m) => m.fine;
  const spare = sky.filter(fine).length + valley.filter(fine).length;
  const drop = over > 0 && spare ? Math.min(0.85, over / spare) : 0;
  const kept = (m) => !(m.fine && hash((m.key * 1e7) | 0, 31) < drop);
  const skies = drop ? sky.filter(kept) : sky;
  const lands = drop ? valley.filter(kept) : valley;

  const weather = makeWeather(clouds, reeds);
  const counts = [skies.length, clouds.length, lands.length,
    boat.marks.length + boat.mirrored.length + boat.contact.length, reeds.length];

  // this frame's state, read by draw
  let elapsed = 0, motion = 1, depth = 1, stroke = 1, wind = 1, show = [true, true, true, true, true];
  let ambient = null, sorts = 'air'; // the unbounded clock, if asked for, and the clouds' mode

  const shift = (name, p) => -(p - 0.5) * PARALLAX[name] * depth;

  // It takes what the budget leaves beside the visible sky once the valley is gone.
  function seedBackdrop() {
    const all = skyMarks(layers.sky, layers.valley, true).filter(kept);
    const room = Math.max(0, MOST - fixed - skies.length);
    const loose = all.filter(fine).length;
    const more = all.length > room && loose ? Math.min(1, (all.length - room) / loose) : 0;
    return all.filter((m) => !(m.fine && hash((m.key * 1e7) | 0, 32) < more)).slice(0, room);
  }

  function drawSky(marks, c, live, put) {
    for (const m of marks) {
      const w = c * m.rate + m.turn, reach = m.reach * live;
      const along = Math.sin(w) * reach, side = Math.cos(w) * reach * m.across;
      const glow = m.sun ? 1 + 0.035 * Math.sin(c * 1.4 - Math.hypot(m.x - 575, m.y - 174) * 0.14) * live : 1;
      put(m.x + m.tx * along - m.ty * side, m.y + m.ty * along + m.tx * side, m.dx * stroke, m.dy * stroke, m.size,
        m.r * glow, m.g * glow, m.b * glow, m.opacity, m.key, m.z);
    }
  }

  function drawValley(c, live, p, put) {
    const art = layers.valley;
    const way = shift('valley', p);
    const breeze = wind * live;
    for (const m of lands) {
      const off = way * (0.4 + 0.6 * clamp((m.y - 200) / 520));
      let x = m.x + off, y = m.y, dx = m.dx * stroke, dy = m.dy * stroke;
      let { r, g, b, opacity } = m;
      if (m.kind === 'water') {
        if (m.fine) {
          // fine paint rides downstream, fading out and back in where it began
          const q = fract((c * (7 + 8 * m.phase)) / m.span + m.phase);
          const along = (q - 0.5) * m.span * live;
          x += m.ux * along;
          y += m.uy * along + Math.sin(c * 2 + m.phase * TAU) * 0.35 * live;
          const q2 = at(x - off, y);
          if (art[q2 + 3] > 200) {
            r = mix(r, art[q2], 0.3);
            g = mix(g, art[q2 + 1], 0.3);
            b = mix(b, art[q2 + 2], 0.3);
          }
          opacity *= mix(1, smooth(0, 0.2, q) * (1 - smooth(0.8, 1, q)), Math.min(1, live));
        } else {
          const a = Math.sin(c * 1.5 + m.phase * TAU) * 0.6 * live;
          x += m.ux * a;
          y += m.uy * a;
        }
      } else if (m.kind === 'glint') {
        const beat = Math.sin(c * (1.8 + 1.6 * m.phase) + m.phase * 41 - m.y * 0.05) * live;
        const grow = 1 + 0.3 * beat;
        dx *= grow;
        dy *= grow;
        x += beat * 1.1;
        opacity *= 0.86 + 0.14 * beat;
      } else if (m.kind === 'grass') {
        const lean = m.lean + breeze * (0.1 + 0.2 * Math.sin(c * 2.1 - m.x * 0.028 + m.phase * 1.4));
        const tx = Math.sin(lean) * m.tall, ty = -Math.cos(lean) * m.tall;
        // centred half way up from its root, whatever the stroke: stroke 0 leaves a dab there
        x += tx * 0.5;
        y += ty * 0.5;
        dx = tx * stroke;
        dy = ty * stroke;
      } else if (m.kind === 'poplar') {
        const height = clamp((285 - m.y) / 120);
        const sway = Math.sin(c * 1.25 + m.pole * 0.05 - height * 1.2) * 2.2 * height * height * breeze;
        x += sway + Math.sin(c * 3.1 + m.phase * TAU + Math.floor(m.y / 14)) * 0.5 * height * breeze;
      } else if (m.kind === 'land') {
        const a = Math.sin(c * m.rate + m.turn) * m.reach * live;
        x += m.tx * a;
        y += m.ty * a;
      }
      if (m.kind === 'house' || m.kind === 'poplar' || m.kind === 'grass') {
        const w = c * m.rate + m.turn, reach = m.reach * live;
        x += Math.cos(w) * reach;
        y += Math.sin(w) * reach * 0.7;
      }
      put(x, y, dx, dy, m.size, r, g, b, opacity, m.key, m.z);
    }
  }

  function drawBoat(c, live, e, p, put) {
    const { cx, water, high, top } = boat;
    const way = course(e) + shift('boat', p);
    const bob = (Math.sin(c * 1.75) * 2.3 + Math.sin(c * 2.9 + 1) * 0.6) * live;
    const heel = (Math.sin(c * 1.45 + 0.8) * 0.02 + 0.008 * Math.sin(c * 0.6)) * wind * live;
    const cos = Math.cos(heel), sin = Math.sin(heel);

    for (const m of boat.mirrored) {
      const fall = clamp((m.y - water) / (high * 0.62));
      const ripple = Math.sin(m.y * 0.23 - c * 2.6 + m.phase * 1.2);
      const x = cx + m.rx * (1 - 0.18 * fall) + way + ripple * (1.5 + 9 * fall) - heel * (m.y - water);
      // dark water shows through in uneven level bands that travel; none right under the hull
      const band = Math.sin(m.y * 0.46 - c * 2.1 + 1.6 * Math.sin(x * 0.047 + c * 0.7))
        + 0.45 * Math.sin(m.y * 0.19 + x * 0.029 - c * 1.2);
      const gap = (1 - smooth(-0.55, 0.3, band)) * smooth(0.05, 0.35, fall);
      put(x, m.y + bob * 0.35 * (1 - fall), m.length * (1 + 0.25 * ripple) * stroke, 0.6 * ripple * fall * stroke,
        m.size, m.r, m.g, m.b, m.opacity * (0.82 + 0.18 * ripple) * 0.9 * (1 - 0.75 * gap), m.key, DEPTH.mirrored);
    }
    for (const m of boat.contact) {
      const ripple = Math.sin(c * 2.4 + m.phase * TAU);
      const x = cx + way + m.rx + ripple * (m.lit ? 2 : 0.7) * live;
      put(x, water + m.ry + bob * 0.6, m.length * (1 + 0.2 * ripple * live) * stroke, 0, m.size,
        m.r, m.g, m.b, m.opacity, m.key, DEPTH.contact);
    }

    const belly = (2.4 + 1.1 * Math.sin(c * 1.9)) * wind * Math.min(1, live);
    for (const m of boat.marks) {
      let x = m.x, y = m.y, dx = m.dx, dy = m.dy;
      const up = (water - y) / high; // 0 at the waterline, 1 at the masthead
      const out = Math.abs(x - MAST);
      if (up > 0.24 && y > top + 34 && out > 4) {
        // each sail swells between mast, foot and head, which hold
        const tall = Math.sin(Math.PI * clamp((up - 0.24) / 0.64));
        x += belly * tall * Math.sin(Math.PI * clamp((out - 4) / (20 + 90 * clamp(1 - up))));
      }
      if (y < top + 34 && x > MAST + 3) {
        const free = clamp((x - MAST - 3) / 40);
        const wave = c * 7.5 - (x - MAST) * 0.16;
        y += Math.sin(wave) * 3.8 * free * wind * Math.min(1, live);
        dy += Math.cos(wave) * -0.25 * dx * free * wind * Math.min(1, live);
      }
      const rx = x - cx, ry = y - water;
      put(cx + rx * cos - ry * sin + way, water + rx * sin + ry * cos + bob,
        (dx * cos - dy * sin) * stroke, (dx * sin + dy * cos) * stroke,
        m.size, m.r, m.g, m.b, m.opacity, m.key, DEPTH.boat);
    }
  }

  const painter = tide(layers.sky, () => ({
    full: true,
    relief: true,
    stableRows: true, // a faded mark keeps its row; only a hidden layer leaves the frame
    draw(_ignored, _asked, put) {
      // tide's own clock stops at 12 s, so the scene keeps its own
      const e = clamp(elapsed, 0, DURATION), p = smooth(0, DURATION, e);
      // what lives in place runs by c, the weather by a; the camera and the course only ever by e
      const c = ambient ?? settle(e), a = ambient ?? e;
      const live = Math.min(1, motion);
      if (show[0]) {
        // under the visible sky, which stays on top as it was
        if (!show[2]) drawSky((backdrop ??= seedBackdrop()), c, live, put);
        drawSky(skies, c, live, put);
      }
      if (show[1]) weather.draw('clouds', a, wind, stroke, shift('clouds', p), put, 1, sorts);
      if (show[2]) drawValley(c, live, p, put);
      if (show[3]) drawBoat(c, live, e, p, put);
      if (show[4]) weather.draw('reeds', a, wind, stroke, shift('reeds', p), put, live);
    },
  }));

  const filament = makeFilament();

  function frame(seconds, look = 'Oil', controls = {}) {
    motion = amount(controls.motion, 1.6);
    depth = amount(controls.depth, 1.6);
    stroke = amount(controls.stroke, 1.6);
    wind = amount(controls.wind, 1.6);
    show = Array.isArray(controls.show) ? controls.show : [true, true, true, true, true];
    // Above 1, t * motion would reach the end early and freeze. Instead run ahead mid-clip and land
    // on the end at the end: the rate goes from motion down to 2 - motion (0.4 at most), never back.
    const paced = (s) => {
      const t = Number.isFinite(s) ? clamp(s, 0, DURATION) : 0;
      return motion > 1 ? t + (motion - 1) * t * (1 - t / DURATION) : t * motion;
    };
    const time = paced(seconds);
    const { hold } = controls;
    const held = look === 'Filament' && typeof hold === 'number' && !Number.isNaN(hold);
    elapsed = held ? paced(clamp(hold, 0, DURATION)) : time;
    const free = Number.isFinite(controls.ambient) && controls.ambient >= 0 ? controls.ambient * motion : null;
    ambient = free === null ? null : held ? clamp(hold, 0, DURATION) * motion : free;
    sorts = controls.clouds === 'drift' || controls.clouds === 'off' ? controls.clouds : 'air';
    const painted = painter.frame(0, look, { relief: depth });
    return look === 'Filament' ? filament(painted, free ?? time, amount(controls.vibration, 2)) : painted;
  }

  return { frame, counts, ground: painter.ground, dotsGround: painter.dotsGround };
}
