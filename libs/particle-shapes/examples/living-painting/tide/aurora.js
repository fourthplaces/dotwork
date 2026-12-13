// Veil: northern lights as one soft ribbon hanging from a sprung spine. A chain of nodes is nudged by
// pulses passing left to right, and every dab of the ribbon (and, fading, the sky around it) rides that
// one line, so nothing slides apart. The stars, pines, mountain and cabin hold still.
//   veil(art) -> { at, bind(s), begin(u, motion), breathe(s, u, motion), extra(u, motion, relief, stroke, put) }
// Coordinates are the 960x720 art; u is the share of the 12 s loop.
import { sample } from './surf.js';

const TAU = Math.PI * 2, UNDER = 0;
const INDIGO = [34, 52, 104];

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const fract = (v) => v - Math.floor(v);
const hash = (i, salt = 0) => fract(Math.sin(i * 127.1 + salt * 311.7 + 0.5) * 43758.5453);
const swell = (q) => smooth(0, 0.18, q) * (1 - smooth(0.78, 1, q));
const lumOf = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;

// ------------------------------------------------------------------------------------------ the spine

// The bright lower hem of the ribbon at rest.
const HEM = [
  [0, 120], [56, 198], [150, 235], [272, 260], [365, 306], [405, 381], [475, 416], [540, 420],
  [620, 405], [727, 351], [811, 295], [890, 266], [960, 271],
];

function hemAt(x) {
  let i = 1;
  while (i < HEM.length - 1 && x > HEM[i][0]) i++;
  const [ax, ay] = HEM[i - 1], [bx, by] = HEM[i];
  return mix(ay, by, clamp((x - ax) / (bx - ax)));
}

// the hem rounded off at its knots, one value a column
const REST = Float32Array.from({ length: 961 }, (_, x) => {
  let sum = 0;
  for (let o = -30; o <= 30; o += 6) sum += hemAt(x + o);
  return sum / 11;
});
const restAt = (x) => {
  const g = clamp(x, 0, 959.999), i = g | 0;
  return mix(REST[i], REST[i + 1], g - i);
};
const slopeAt = (x) => Math.atan2(restAt(x + 8) - restAt(x - 8), 16);

const LEFT = -64, GAP = 16, NODES = 69, FRAMES = 360, STEPS = 4; // 30 kept frames a second
const PEAK = 10; // furthest any node swings, pixels
// whole passes per loop, starting place, push
const PULSES = [[1, 0.05, 1], [1, 0.42, -0.62], [1, 0.72, -0.45]];

let baked = null;

// The sprung chain run for a few loops until it repeats itself; the last loop is kept.
function bake() {
  if (baked) return baked;
  const at = new Float64Array(NODES * 2), speed = new Float64Array(NODES * 2);
  const kept = new Float32Array(FRAMES * NODES * 2);
  const dt = 1 / (30 * STEPS), loops = 4;
  for (let step = 0; step < loops * FRAMES * STEPS; step++) {
    const u = fract(step / (FRAMES * STEPS));
    const pulses = PULSES.map(([passes, start, push]) => {
      const q = fract(u * passes + start);
      return [-220 + 1400 * q, push * smooth(0, 0.2, q) * (1 - smooth(0.8, 1, q))];
    });
    for (let n = 0; n < NODES; n++) {
      const x = LEFT + n * GAP;
      let force = 0;
      for (const [px, push] of pulses) force += push * Math.exp(-(((x - px) / 200) ** 2));
      for (let c = 0; c < 2; c++) {
        const i = n * 2 + c;
        const before = n > 0 ? at[i - 2] : at[i], after = n < NODES - 1 ? at[i + 2] : at[i];
        const drive = (c ? 1 : 0.08) * 400 * force;
        speed[i] += dt * (drive + 150 * (before + after - 2 * at[i]) - 20 * at[i] - 6 * speed[i]);
      }
    }
    for (let i = 0; i < at.length; i++) at[i] += dt * speed[i];
    const done = step - (loops - 1) * FRAMES * STEPS;
    if (done >= 0 && done % STEPS === 0) kept.set(at, (done / STEPS) * NODES * 2);
  }
  let most = 0;
  for (let i = 1; i < kept.length; i += 2) most = Math.max(most, Math.abs(kept[i]));
  for (let i = 0; i < kept.length; i++) kept[i] *= PEAK / most;
  baked = kept;
  return kept;
}

const spline = (a, b, c, d, q) =>
  b + 0.5 * q * (c - a + q * (2 * a - 5 * b + 4 * c - d + q * (3 * (b - c) + d - a)));
// cubic B-spline: eases through the kept frames with no kink in speed or pull at any refresh rate
const glide = (a, b, c, d, q) =>
  (a + 4 * b + c + q * (3 * (c - a) + q * (3 * (a - 2 * b + c) + q * (d - a + 3 * (b - c))))) / 6;

// The chain's displacement every 4 px at one moment, remade only when the moment changes.
const COLUMNS = 273;
const swayX = new Float32Array(COLUMNS), swayY = new Float32Array(COLUMNS);
const node = new Float32Array(NODES * 2);
let loaded = NaN;

function load(u) {
  if (u === loaded) return;
  loaded = u;
  const kept = bake();
  const f = fract(u) * FRAMES, i = Math.floor(f), q = f - i, wide = NODES * 2;
  const before = ((i + FRAMES - 1) % FRAMES) * wide, here = (i % FRAMES) * wide;
  const next = ((i + 1) % FRAMES) * wide, after = ((i + 2) % FRAMES) * wide;
  for (let k = 0; k < wide; k++) {
    node[k] = glide(kept[before + k], kept[here + k], kept[next + k], kept[after + k], q);
  }
  for (let col = 0; col < COLUMNS; col++) {
    const g = (col * 4) / GAP, n = Math.min(NODES - 2, Math.floor(g)), p = g - n;
    const a = Math.max(0, n - 1) * 2, b = n * 2, c = n * 2 + 2, d = Math.min(NODES - 1, n + 2) * 2;
    swayX[col] = spline(node[a], node[b], node[c], node[d], p);
    swayY[col] = spline(node[a + 1], node[b + 1], node[c + 1], node[d + 1], p);
  }
}

function read(table, x) {
  const g = clamp((x - LEFT) / 4, 0, COLUMNS - 1.001), i = g | 0;
  return mix(table[i], table[i + 1], g - i);
}

// Where the hem point resting at column x is at loop share u.
export function spine(x, u, motion = 1) {
  load(u);
  const reach = clamp(motion);
  const dx = read(swayX, x) * reach, dy = read(swayY, x) * reach;
  return { x: x + dx, y: restAt(x) + dy, dx, dy };
}

// ----------------------------------------------------------------------------------------------- Veil

const still = (angle = 0, z = -0.2) => ({ kind: 'land', angle, span: 0, lift: 0, z });
const auroral = (r, g, b) => g > 65 && g > r + 8 && g > b * 0.82;
const golden = (r, g, b) => r > 140 && g > 100 && r >= g * 0.94 && b < r * 0.82;
const pine = (y, r, g, b) => y > 370 && lumOf(r, g, b) < 75 && b < g * 1.12;
// gold that is a star: the yellow in the yellow-green hem is ribbon paint
const starry = (x, y, r, g, b) => {
  const h = restAt(x) - y;
  return golden(r, g, b) && (h < -30 || h > 45);
};
// the way the upper fibres rise: all alike, bending gently rightward as they climb
const fibreAt = (x, h) => -Math.PI / 2 + 0.16 + 0.24 * smooth(20, 220, h) + 0.07 * Math.sin(x * 0.009);

// How a mark hangs from the spine, or null where the painting holds still.
function hang(s) {
  const [r, g, b] = s.own;
  if (s.y >= 493 || starry(s.x, s.y, r, g, b) || pine(s.y, r, g, b)) return null;
  const h = restAt(s.x) - s.y;
  const hold = smooth(-95, -28, h) * (1 - 0.75 * smooth(150, 290, h)) * (1 - smooth(290, 350, h))
    * (1 - smooth(452, 493, s.y));
  if (!(hold > 0)) return null;
  const ribbon = auroral(r, g, b) && h > -26 && h < 290;
  const up = smooth(18, 75, h), angle = fibreAt(s.x, h);
  return {
    h, hold, up, ribbon,
    // fibres answer to the root below them
    root: s.x - 0.25 * Math.max(0, h) * up,
    flows: ribbon && !s.backing,
    cos: Math.cos(angle), sin: Math.sin(angle), rest: restAt(s.x),
  };
}

export function veil(art) {
  function at(x, y, r, g, b) {
    // the mountain, the pines and the cabin
    if (y >= 493) return still(Math.abs(x - 800) < 50 ? 0 : 0.3, y > 600 ? 0.3 : -0.1);
    if (starry(x, y, r, g, b)) return still(0, -0.55);
    if (pine(y, r, g, b)) return still(-Math.PI / 2, 0);
    const h = restAt(x) - y;
    if (auroral(r, g, b) && h > -26 && h < 290) {
      const up = smooth(18, 75, h);
      return still(mix(slopeAt(x), fibreAt(x, h), up), mix(0.12, -0.25, smooth(0, 200, h)));
    }
    return still(0.05, -0.75);
  }

  const flowing = [];
  const near = [0, 0, 0];

  // lengthen and soften each dab of sky and ribbon once
  function bind(s) {
    const veil = hang(s);
    s.veil = veil; // null where the painting holds still, so it is never asked again
    if (!veil) return;
    // anchored as land, but the ribbon's paint still answers to the Depth slider
    if (veil.ribbon) s.wet = 1;
    if (s.backing) return;
    const under = s.layer === UNDER;
    s.length = (under ? 6 : 5) + 4 * s.rank;
    if (!veil.ribbon) return;
    const { h, up } = veil;
    s.length = mix(under ? 10 : 9, under ? 8 : 6.5, up) + 3 * s.rank;
    s.size *= mix(1.08, under ? 0.94 : 0.82, up);
    s.opacity *= 1 - (under ? 0.08 : 0.16) * up - 0.22 * smooth(100, 250, h);
    // take the edge off the painted stripes, then let the tips sink into indigo
    const soft = [0, 0, 0];
    for (const offset of [-12, -5, 5, 12]) {
      sample(art, s.x + offset, s.y, near);
      for (let c = 0; c < 3; c++) soft[c] += near[c] / 4;
    }
    const deep = 0.4 * smooth(90, 260, h);
    s.own = s.own.map((v, c) => mix(mix(v, soft[c], 0.7), INDIGO[c], deep));
    veil.base = s.opacity;
    // along the hem 22..30 px every 6 s, so under 5 px a second
    veil.cycles = up > 0.5 ? 1 : 2;
    veil.travel = up > 0.5 ? 14 + 8 * s.rank : 22 + 8 * s.rank;
    veil.phase = fract(s.key * 7.31 + s.rank * 3.17);
    flowing.push(s);
  }

  // dabs streaming through the ribbon fade in and out where they start and end
  function begin(u, motion) {
    load(u);
    const fades = smooth(0, 0.12, motion);
    for (const s of flowing) {
      const { base, cycles, phase } = s.veil;
      s.opacity = base * mix(1, swell(fract(u * cycles + phase)), fades);
    }
  }

  function breathe(s, u, motion) {
    const reach = Math.min(1, motion);
    if (!reach) return null;
    const [r, g, b] = s.own;
    const veil = s.veil === undefined ? hang(s) : s.veil;
    if (veil) {
      load(u);
      const { up, hold, root } = veil;
      let bx = 0, by = 0, along = 0;
      if (veil.flows && veil.cycles) {
        const way = (fract(u * veil.cycles + veil.phase) - 0.5) * veil.travel * reach;
        if (up > 0.5) {
          bx = veil.cos * way;
          by = veil.sin * way;
        } else {
          along = way;
          bx = way;
          by = (restAt(s.x + way) - veil.rest) * hold;
        }
      }
      const x = root + along;
      bx += read(swayX, x) * hold * reach;
      by += read(swayY, x) * hold * reach;
      const lean = Math.atan2((read(swayY, x + 12) - read(swayY, x - 12)) * reach, 24);
      return [bx, by, 0, 1, lean * hold * mix(1, 0.4, up)];
    }
    if (s.kind !== 'land') return null;
    if (Math.abs(s.x - 800) < 18 && Math.abs(s.y - 625) < 18 && golden(r, g, b)) {
      return [0, 0, 0, 1 + (0.07 * Math.sin(TAU * u * 3) + 0.035 * Math.sin(TAU * u * 7)) * reach, 0];
    }
    if (s.y < 493 && starry(s.x, s.y, r, g, b)) {
      // one beat for each star, however many marks it holds
      const star = Math.floor(s.x / 9) * 97 + Math.floor(s.y / 9);
      return [0, 0, 0, 1 + 0.24 * Math.sin(TAU * (u * (3 + Math.floor(hash(star, 31) * 4)) + hash(star, 32))) * reach, 0];
    }
    return null;
  }

  // The paint round a mark's own stretch of sky, averaged and taken once, so nothing flickers as it
  // moves; and how much the painting glows there, so added light never strays into the night.
  const material = (points) => {
    const tint = [0, 0, 0];
    for (const [x, y] of points) {
      sample(art, x, y, near);
      for (let c = 0; c < 3; c++) tint[c] += near[c] / points.length;
    }
    const [r, g, b] = tint;
    return { tint, glow: smooth(0, 24, Math.min(g - 65, g - r - 8, g - b * 0.82)) };
  };

  // a fine nap of light along the hem: each dab makes its own short rightward journey, over and over
  const hems = Array.from({ length: 520 }, (_, i) => {
    const x = -40 + 1040 * ((i + hash(i, 41)) / 520);
    const high = (hash(i, 42) - 0.5) * 11 - 6;
    const slope = slopeAt(x), cos = Math.cos(slope);
    return {
      x,
      high,
      // 7.5..10.5 px a second along the hem, a journey every 6 s
      travel: (45 + 18 * hash(i, 45)) * cos,
      phase: fract(i * 0.618034 + 0.2 * hash(i, 46)),
      size: 1.1 + 0.8 * hash(i, 43),
      key: hash(i, 44),
      ...material([-20, -10, 0, 10, 20].map((d) => [x + d * cos, restAt(x + d * cos) + high])),
    };
  });
  // and short soft fibres lifting from it
  const fibreX = (x, h) => x + h / Math.tan(-fibreAt(x, h)) * 0.7;
  const fibres = Array.from({ length: 1500 }, (_, i) => {
    const x = -10 + 980 * ((i + hash(i, 51)) / 1500);
    const low = 8 + 120 * hash(i, 52) * hash(i, 53);
    const rest = restAt(x);
    return {
      x,
      low,
      rest,
      phase: hash(i, 54),
      cycles: 1 + (i % 2),
      size: 0.7 + 0.6 * hash(i, 55),
      key: hash(i, 56),
      ...material([4, 17, 30].flatMap((rise) => {
        const h = low + rise, at = fibreX(x, h);
        return [[at - 5, rest - h], [at + 5, rest - h]];
      })),
    };
  });

  function extra(u, motion, relief, stroke, put) {
    const reach = Math.min(1, motion), seen = smooth(0, 0.12, motion);
    if (!seen) return;
    load(u);
    for (const p of fibres) {
      const q = fract(u * p.cycles + p.phase);
      const h = p.low + 34 * mix(p.key, q, reach);
      const angle = fibreAt(p.x, h);
      const x = fibreX(p.x, h), y = p.rest - h;
      const { tint, glow } = p;
      const deep = smooth(30, 160, h);
      const lean = Math.atan2((read(swayY, p.x + 12) - read(swayY, p.x - 12)) * reach, 24);
      const long = (8.5 - 3.5 * deep) * stroke;
      put(x + read(swayX, p.x) * reach, y + read(swayY, p.x) * reach,
        Math.cos(angle + 0.4 * lean) * long, Math.sin(angle + 0.4 * lean) * long, p.size * (1 - 0.3 * deep),
        mix(mix(tint[0], 160, 0.3), INDIGO[0], 0.55 * deep),
        mix(mix(tint[1], 235, 0.3), INDIGO[1], 0.55 * deep),
        mix(mix(tint[2], 190, 0.2), INDIGO[2], 0.55 * deep),
        0.42 * glow * (1 - 0.6 * deep) * swell(q) * seen, p.key, 0.08);
    }
    for (const p of hems) {
      // it fades to nothing before it goes back to where it began
      const q = fract(u * 2 + p.phase);
      const x = p.x + (q - 0.5) * p.travel * reach;
      const { tint, glow } = p;
      const angle = slopeAt(x) + Math.atan2((read(swayY, x + 12) - read(swayY, x - 12)) * reach, 24);
      const long = 11 * stroke;
      put(x + read(swayX, x) * reach, restAt(x) + read(swayY, x) * reach + p.high,
        Math.cos(angle) * long, Math.sin(angle) * long, p.size,
        mix(tint[0], 196, 0.38), mix(tint[1], 250, 0.38), mix(tint[2], 200, 0.28),
        0.46 * glow * smooth(-20, 40, x) * (1 - smooth(920, 980, x)) * swell(q) * seen, p.key, 0.16);
    }
  }

  return { at, bind, begin, breathe, extra };
}
