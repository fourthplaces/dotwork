// Current: the illustration repainted entirely in moving dabs. The composition is the painting's
// own; only the direction of flow is added. Every mark is a particle, with no picture underneath.
//   current(art, profile) -> the `full` impact tide.js takes, { full, ocean, editions, draw }
//   facePath(x, q, out)   -> one face stroke's way up the central wave: { x, y, white, alpha }
// art is the reference's raw 960x720 RGBA; the recording (field.js) sets the water's pace.
// controls: motion 0..1.6 (0 freezes), foam 0.3..1.4. Any t scrubs to the same frame.
import { tideField } from './field.js';

const WIDE = 960, HIGH = 720, LOOP = 12, TAU = Math.PI * 2;
const KNOT = 0.25, KNOTS = LOOP / KNOT + 1, COLUMN = 40, COLUMNS = WIDE / COLUMN + 1;
const FACE = 15000, SIDE = 4200;
const CREAM = [244, 236, 208], JADE = [178, 216, 176];
const LAND = 1, SKY = 2, FOAM = 3, WATER = 4;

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

// The top of the central wave's foam, [x, y]: the fallback for what is read from the art.
const CREST = [[240, 188], [300, 150], [360, 108], [420, 74], [480, 58], [540, 68], [600, 96], [660, 138], [720, 182]];
function crestAt(x) {
  let k = 0;
  while (k < CREST.length - 2 && x > CREST[k + 1][0]) k++;
  const a = CREST[k], b = CREST[k + 1];
  return mix(a[1], b[1], clamp((x - a[0]) / (b[0] - a[0])));
}

/**
 * The way of a face stroke that starts at x near the foot of the wave: up toward the left, nearly
 * upright, hooking right at the crest, then falling a little toward us. q runs 0..1. `top` is the
 * height of the crest it reaches.
 */
export function facePath(x, q, out, top = crestAt(x - 42)) {
  const u = clamp(q), foot = 342 + 11 * Math.sin(x * 0.071);
  if (u < 0.66) {
    const s = u / 0.66, r = 1 - s;
    const a = r * r * r, b = 3 * r * r * s, c = 3 * r * s * s, d = s * s * s;
    out.x = a * x + b * (x - 46) + c * (x - 74) + d * (x - 62);
    out.y = a * foot + b * (foot - 44) + c * (top + 78) + d * (top + 16);
  } else if (u < 0.82) {
    const s = (u - 0.66) / 0.16, r = 1 - s;
    out.x = r * r * (x - 62) + 2 * r * s * (x - 57) + s * s * (x - 24);
    out.y = r * r * (top + 16) + 2 * r * s * (top - 12) + s * s * (top - 1);
  } else {
    const s = (u - 0.82) / 0.18, r = 1 - s;
    out.x = r * r * (x - 24) + 2 * r * s * (x - 2) + s * s * (x + 7);
    out.y = r * r * (top - 1) + 2 * r * s * (top + 7) + s * s * (top + 44);
  }
  out.white = smooth(0.46, 0.68, u);
  out.alpha = smooth(0, 0.11, u) * (1 - smooth(0.82, 1, u));
  return out;
}

// Bilinear colour of the art at (x, y), written into out.
function sample(art, x, y, out) {
  const gx = clamp(x, 0, WIDE - 1.001), gy = clamp(y, 0, HIGH - 1.001);
  const i = gx | 0, j = gy | 0, fx = gx - i, fy = gy - j;
  const p = (j * WIDE + i) * 4, s = p + WIDE * 4;
  for (let c = 0; c < 3; c++) {
    const top = art[p + c] + (art[p + 4 + c] - art[p + c]) * fx;
    const low = art[s + c] + (art[s + 4 + c] - art[s + c]) * fx;
    out[c] = top + (low - top) * fy;
  }
  return out;
}

const lumOf = (c) => c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
const ivory = (c) => lumOf(c) > 182 && c[0] - c[1] < 28 && c[2] > 132;
const inRocks = (x, y) => (x < 395 && y > 462 && y < 598) || (x > 595 && y > 392 && y < 572)
  || (x > 462 && x < 618 && y > 502 && y < 628);

// What the painting shows at a place.
function kindOf(x, y, c) {
  const [r, g, b] = c;
  if (y < 305 && r > b + 28 && r > g + 24) return SKY;
  if (inRocks(x, y) && r > b + 6 && r + g + b < 500) return LAND;
  if (y > 390 && r > b + 24 && r >= g + 6 && !ivory(c)) return LAND;
  return ivory(c) ? FOAM : WATER;
}

// The central crest as the art has it: the first ivory run down each column, kept near CREST.
function readCrest(art) {
  const c = [0, 0, 0], found = [];
  for (let x = 240; x <= 720; x += 12) {
    let top = crestAt(x);
    for (let y = 42, run = 0; y < 240; y += 2) {
      run = ivory(sample(art, x, y, c)) ? run + 1 : 0;
      if (run === 3) {
        top = clamp(y - 4, crestAt(x) - 32, crestAt(x) + 36);
        break;
      }
    }
    found.push(top);
  }
  return (x) => {
    const at = clamp((x - 240) / 12, 0, found.length - 1.001), i = at | 0;
    const before = found[Math.max(0, i - 1)], after = found[Math.min(found.length - 1, i + 2)];
    return mix((before + found[i] * 2 + found[i + 1]) / 4, (found[i] + found[i + 1] * 2 + after) / 4, at - i);
  };
}

// The small second wave: the side of the picture that holds more foam, and where that foam lies.
function readSecond(art) {
  const c = [0, 0, 0];
  const sides = [[0, 260], [705, 956]].map(([from, to]) => {
    const xs = [], ys = [];
    for (let y = 196; y < 392; y += 4) {
      for (let x = from; x < to; x += 4) if (ivory(sample(art, x, y, c))) { xs.push(x); ys.push(y); }
    }
    return { xs: xs.sort((a, b) => a - b), ys: ys.sort((a, b) => a - b) };
  });
  const { xs, ys } = sides[0].xs.length > sides[1].xs.length ? sides[0] : sides[1];
  if (xs.length < 30) return { x0: 720, x1: 920, top: 250, foot: 352 };
  const at = (a, q) => a[Math.floor((a.length - 1) * q)];
  const x0 = at(xs, 0.05), top = at(ys, 0.1);
  return { x0, x1: Math.max(x0 + 90, at(xs, 0.95)), top, foot: clamp(at(ys, 0.9) + 40, top + 55, 392) };
}

// Which way the water runs at a place: radians, y down.
function heading(x, y, second) {
  const main = y < 175 ? mix(-10, -100, smooth(100, 175, y)) : mix(-100, -143, smooth(205, 315, y));
  // over the right shoulder the crest is coming down toward us
  let degrees = mix(main, 52, smooth(575, 690, x) * (1 - smooth(150, 235, y)));
  const inSecond = smooth(second.x0 - 50, second.x0, x) * (1 - smooth(second.x1, second.x1 + 50, x))
    * smooth(second.top - 40, second.top, y) * (1 - smooth(second.foot - 10, second.foot + 25, y));
  if (inSecond) {
    const h = clamp((y - second.top) / (second.foot - second.top));
    const own = h < 0.4 ? mix(-10, -100, smooth(0, 0.4, h)) : mix(-100, -143, smooth(0.45, 0.95, h));
    degrees = mix(degrees, own, inSecond);
  }
  degrees = mix(degrees, -166, smooth(318, 352, y) * (1 - smooth(365, 400, y)));
  // below the trough the wash runs down the ground, spreading from the middle
  const ground = 90 - 68 * Math.tanh((x - 480) / 190);
  return (mix(degrees, ground, smooth(372, 430, y)) * Math.PI) / 180;
}

// One layer of seeds on a jittered grid. Each has its own short way, centred where it was sown.
function sow(art, second, spacing, salt, fine, sea, land) {
  const c = [0, 0, 0], near = [0, 0, 0];
  const columns = Math.ceil((WIDE + 8) / spacing), rows = Math.ceil((HIGH + 8) / spacing);
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < columns; col++) {
      const id = salt + row * columns + col;
      const x = -4 + (col + 0.5 + (hash(id, 1) - 0.5) * 0.92) * spacing;
      const y = -4 + (row + 0.5 + (hash(id, 2) - 0.5) * 0.92) * spacing;
      sample(art, x, y, c);
      const kind = kindOf(x, y, c), lum = lumOf(c);
      let contrast = 0;
      for (const [ox, oy] of [[4, 0], [-4, 0], [0, 4], [0, -4]]) {
        contrast = Math.max(contrast, Math.abs(lumOf(sample(art, x + ox, y + oy, near)) - lum));
      }
      const edge = smooth(16, 70, contrast), key = hash(id, 3);
      const shore = kind === FOAM && y > 385;
      let angle, travel, length, period = 3.4 + 2.6 * hash(id, 4), bend = 0;
      if (kind === LAND) {
        angle = (hash(id, 5) - 0.5) * 1.3 + (x < 480 ? 0.2 : -0.2);
        travel = 0.44;
        length = 3 + 4 * hash(id, 6);
      } else if (kind === SKY) {
        angle = -0.27 + 0.13 * Math.sin(x * 0.009 + y * 0.022);
        travel = 24;
        period += 2;
        length = 9 + 8 * hash(id, 6);
        bend = 3 * Math.sin(x * 0.012 - y * 0.02);
      } else if (shore) {
        angle = Math.atan2(0.14, x < 480 ? -1 : 1);
        travel = 13;
        length = 6 + 5 * hash(id, 6);
        bend = 1.2;
      } else {
        angle = heading(x, y, second) + (hash(id, 5) - 0.5) * 0.16;
        travel = kind === FOAM ? 19 : 31;
        length = 7 + 6 * hash(id, 6);
        bend = y < 375 ? 4.5 : 1.5;
      }
      const sharp = 1 - 0.6 * edge;
      (kind === LAND ? land : sea).push({
        x, y, kind, shore, key,
        ux: Math.cos(angle), uy: Math.sin(angle),
        travel: travel * (kind === LAND ? 1 : sharp),
        bend: bend * sharp,
        length: length * (1 - 0.48 * edge),
        size: (fine ? 1.62 : 2.75) * (0.84 + 0.34 * hash(id, 7)) * (1 - 0.3 * edge) * (kind === LAND ? 0.9 : 1),
        period, phase: hash(id, 8),
        shade: 0.945 + 0.11 * hash(id, 9),
        opacity: fine ? 0.93 : 0.98,
        own: [c[0], c[1], c[2]],
      });
    }
  }
}

// The held wave's extras (`suspended`): colours of its climbing groups and of its spindrift.
const PALE = [166, 214, 184], BLUE = [54, 112, 124], SPUME = [251, 237, 207], WARM = [250, 216, 164];
const GROUPS = 38;

// Gathers about a quarter of the face strokes into loose groups that climb together as broken
// striations. Most strokes, grouped or not, take the whole loop to climb once.
function gather(strokeList) {
  strokeList.forEach((s, n) => {
    s.cycles = hash(n, 29) < 0.8 ? 1 : 2;
    if (hash(n, 23) >= 0.25) return;
    const g = Math.floor(hash(n, 24) * GROUPS);
    s.x = 340 + 350 * fract((g + 0.5) * 0.61803398875) + (hash(n, 25) - 0.5) * 24;
    s.depth = hash(g, 31) * 0.85 + (hash(n, 26) - 0.5) * 0.11;
    s.drift = (hash(g, 32) - 0.5) * 7;
    s.ease = Math.max(0, hash(g, 33) - 0.45) * 52;
    s.cycles = hash(g, 34) < 0.8 ? 1 : 2;
    s.tone = hash(n, 27) < 0.34 ? BLUE : PALE;
    s.phase = fract(hash(g, 35) + (hash(n, 28) - 0.5) * 0.115);
  });
}

// How each dab of painted foam rolls: neighbours share a way and a beat, which runs along the lip.
function roll(seeds, crest) {
  for (const s of seeds) {
    if (s.kind !== FOAM) continue;
    const gx = Math.floor((s.x + 9 * Math.sin(s.y * 0.11)) / 23);
    const gy = Math.floor((s.y + 7 * Math.sin(s.x * 0.083)) / 17);
    const g = (gy + 10) * 101 + gx + 10;
    let tx = 0.94, ty = 0.34;
    if (s.shore) {
      tx = s.x < 480 ? -1 : 1;
      ty = 0.14;
    } else if (s.y < 330 && s.x > 236 && s.x < 724) {
      tx = 1;
      ty = 0.35 + 0.8 * clamp((crest(s.x + 10) - crest(s.x - 10)) / 20, -1, 1);
    }
    const angle = Math.atan2(ty, tx) + (hash(g, 43) - 0.5) * 0.5;
    // whitewater along the lip works harder than the foam below it
    const lip = smooth(236, 266, s.x) * (1 - smooth(694, 724, s.x)) * (1 - smooth(24, 62, s.y - crest(s.x)));
    s.roll = {
      gain: 1 + 0.6 * lip,
      tx: Math.cos(angle), ty: Math.sin(angle),
      cycles: hash(g, 41) < 0.3 ? 3 : 2,
      phase: -s.x / 170 + s.y / 410 + 0.22 * hash(g, 42),
    };
  }
}

// Spindrift: beads that leave the brightest clumps along the lip.
function readSpindrift(art, crest) {
  const c = [0, 0, 0], beads = [];
  for (let i = 0; i < 9; i++) {
    const from = 266 + i * 49 + (hash(i, 51) - 0.5) * 34;
    let best = null, bright = 0;
    for (let x = from - 12; x <= from + 12; x += 4) {
      // only the very top of the lip, so beads are not buried inside the foam
      for (let y = crest(x); y <= crest(x) + 10; y += 2) {
        sample(art, x, y, c);
        if (ivory(c) && lumOf(c) > bright) { bright = lumOf(c); best = [x, y]; }
      }
    }
    if (!best) continue;
    // where the lip climbs to the right, a bead must lift more steeply to get clear of it
    const climbing = clamp((crest(best[0] - 12) - crest(best[0] + 12)) / 24);
    const count = 3 + Math.floor(hash(i, 52) * 3);
    for (let n = 0; n < count; n++) {
      const id = i * 16 + n;
      const far = n === 0 || hash(id, 62) < 0.1;
      beads.push({
        x: best[0] + (hash(id, 53) - 0.5) * 13,
        y: best[1] + (hash(id, 54) - 0.8) * 6,
        far,
        reach: far ? 30 + 6 * hash(id, 55) : 14 + 8 * hash(id, 55),
        rise: 0.45 + 0.45 * hash(id, 56) + 0.6 * climbing,
        cycles: far || hash(id, 57) < 0.5 ? 2 : 3,
        phase: hash(id, 58),
        size: 0.85 + 1.1 * hash(id, 59) * hash(id, 60),
        key: hash(id, 61),
      });
    }
  }
  return beads;
}

/**
 * `suspended` (opt in) holds the wave for a seamless 12 s loop: the recording only warps each
 * column's phase, everything runs whole cycles, and `motion` scales how far marks go, not the clock.
 */
export function current(art, profile, { suspended = false } = {}) {
  const field = tideField(profile);
  const crest = readCrest(art), second = readSecond(art);
  const seaUnder = [], seaFine = [], landUnder = [], landFine = [];
  sow(art, second, 6, 0, false, seaUnder, landUnder);
  sow(art, second, 4.15, 100000, true, seaFine, landFine);

  // Seconds the water has travelled by each knot, column by column: faster where the sea is busy.
  const run = new Float32Array(COLUMNS * KNOTS), read = {};
  for (let i = 0; i < COLUMNS; i++) {
    let last = 0;
    for (let k = 0; k < KNOTS; k++) {
      field.sample(i * COLUMN, 340, k * KNOT, read);
      let pace = 0.82 + 0.36 * clamp(read.energy) + 0.08 * clamp(read.lift, 0, 2);
      // held: both ends of the loop run at one pace, so the seam has no change of speed
      if (suspended) pace = 1 + (pace - 1) * Math.sin((Math.PI * k) / (KNOTS - 1)) ** 2;
      if (k) run[i * KNOTS + k] = run[i * KNOTS + k - 1] + (KNOT * (pace + last)) / 2;
      last = pace;
    }
  }
  const now = new Float32Array(COLUMNS);
  const paceAt = (x) => {
    const at = clamp(x / COLUMN, 0, COLUMNS - 1.001), i = at | 0;
    return mix(now[i], now[i + 1], at - i);
  };

  const strokes = (count, salt, from, span) => Array.from({ length: count }, (_, n) => {
    const id = salt + n;
    // even along the foot, each its own depth, pace and phase
    const x = from + span * fract((n + 0.5) * 0.61803398875);
    return {
      x,
      depth: hash(id, 11),
      drift: (hash(id, 12) - 0.5) * 7,
      period: 5.6 + 2.8 * hash(id, 13),
      phase: hash(id, 14),
      shade: 0.84 + 0.32 * hash(id, 15),
      jade: hash(id, 16) < 0.09,
      length: 7 + 8 * hash(id, 17),
      size: 0.82 + 0.78 * hash(id, 18),
      key: hash(id, 19),
      // a few fly clear as spray, a few run long and green up the foot, some sweep less far left
      fleck: hash(id, 20) < 0.035,
      accent: hash(id, 21) < 0.035,
      ease: Math.max(0, hash(id, 22) - 0.45) * 52,
    };
  });
  const main = strokes(FACE, 200000, 340, 350);
  const small = strokes(SIDE, 300000, 340, 350);
  let beads = [];
  if (suspended) {
    gather(main);
    gather(small);
    roll(seaUnder, crest);
    roll(seaFine, crest);
    beads = readSpindrift(art, crest);
  }

  return {
    full: true,
    ocean: true,
    editions: ['Current'],
    draw(t, controls = {}, put) {
      let time = clamp(Number.isFinite(t) ? t : 0, 0, LOOP);
      if (suspended) time %= LOOP;
      const motion = clamp(Number.isFinite(controls.motion) ? controls.motion : 1, 0, 1.6);
      const foam = clamp(Number.isFinite(controls.foam) ? controls.foam : 1, 0.3, 1.4);
      const knot = Math.min(KNOTS - 2, Math.floor(time / KNOT)), part = time / KNOT - knot;
      for (let i = 0; i < COLUMNS; i++) {
        now[i] = mix(run[i * KNOTS + knot], run[i * KNOTS + knot + 1], part);
        // held: the share of the loop gone by, 0..1, so whole cycles close exactly
        if (suspended) now[i] /= run[i * KNOTS + KNOTS - 1];
      }
      const here = [0, 0, 0];
      // held: `reach` shortens travel below 1; `fades` hides each wrap once anything travels
      const reach = Math.min(1, motion), fades = smooth(0, 0.12, motion);

      const lay = (seeds) => {
        for (const s of seeds) {
          const { ux, uy, kind } = s;
          let x, y, lean = 0, opacity = s.opacity;
          if (kind === LAND) {
            // grounded: a breath of under a third of a pixel, with no wrap to hide
            const a = Math.sin(TAU * ((time * motion) / s.period + s.phase)) * s.travel * 0.5;
            x = s.x + ux * a;
            y = s.y + uy * a;
          } else {
            const clock = kind === SKY ? time : paceAt(s.x);
            const q = fract((clock * motion) / s.period + s.phase);
            const along = (q - 0.5) * s.travel;
            const arc = ((q - 0.5) * (q - 0.5) - 1 / 12) * s.bend * 4;
            x = s.x + ux * along - uy * arc;
            y = s.y + uy * along + ux * arc;
            lean = ((q - 0.5) * s.bend * 8) / Math.max(1, s.travel);
            opacity *= smooth(0, 0.17, q) * (1 - smooth(0.83, 1, q));
          }
          // the colour it set out with, and the painting's colour where it is now
          sample(art, x, y, here);
          const lift = s.shade * (s.kind === FOAM ? 1 + (foam - 1) * 0.07 : 1);
          put(x, y, (ux - uy * lean) * s.length, (uy + ux * lean) * s.length, s.size,
            mix(s.own[0], here[0], 0.66) * lift, mix(s.own[1], here[1], 0.66) * lift, mix(s.own[2], here[2], 0.66) * lift,
            opacity, s.key);
        }
      };

      const p = {}, ahead = {}, near = [0, 0, 0];
      // Where a face stroke is at q: the shared way, plus its own depth and easing.
      const place = (s, q, top, out) => {
        facePath(s.x, q, out, top);
        const rise = Math.sin(Math.PI * clamp(q / 0.66));
        // stacked through the depth of the wave: the deeper ones turn over lower in the foam
        out.x += s.drift + s.ease * rise * rise;
        out.y += s.depth * s.depth * 62 * smooth(0.1, 0.7, q) + (s.depth - 0.5) * 12;
        return out;
      };
      // How much of the painting's own cream foam a colour is: not sky, blue shadow or jade hole.
      const coverOf = (c) => smooth(160, 214, lumOf(c))
        * (1 - smooth(16, 36, c[0] - c[1])) * (1 - smooth(-2, 16, c[1] - c[0]));
      // The held wave's dabs. The under layer only sways, so nothing ever opens beneath the fine
      // layer, which carries the travel: water along its heading, foam rolling and dissolving.
      const hold = (seeds, fine) => {
        for (const s of seeds) {
          const { ux, uy, kind } = s;
          let x = s.x, y = s.y, lean = 0, opacity = s.opacity, gleam = 1, carried = 0.66;
          if (kind === LAND || kind === SKY) {
            // one slow swell, shared by neighbours so the quiet parts do not shimmer
            const w = TAU * (paceAt(s.x) + (kind === SKY ? s.x / 320 + s.y / 210 : s.phase));
            const a = Math.sin(w) * (kind === SKY ? 2.4 : 0.2) * motion;
            x += ux * a;
            y += uy * a;
          } else if (kind === FOAM) {
            const r = s.roll, beat = r.cycles * paceAt(s.x) + r.phase;
            if (fine) {
              const f = fract(beat + (s.phase - 0.5) * 0.24);
              const work = r.gain * motion;
              const along = (f - 0.4) * 13 * work, spill = (f * f - 0.25) * 3.5 * work;
              x += r.tx * along;
              y += r.ty * along + spill;
              opacity *= mix(1, smooth(0, 0.22, f) * (1 - smooth(0.64, 1, f)), fades);
              gleam = 1 + 0.07 * Math.sin(Math.PI * f) * reach;
              // it takes its own paint with it, and thins where it leaves the foam
              carried = 0.18;
              const gone = smooth(0, 4, Math.hypot(x - s.x, y - s.y));
              if (gone > 0) opacity *= mix(1, 0.25 + 0.75 * coverOf(sample(art, x, y, here)), gone);
            } else {
              const a = Math.sin(TAU * beat) * 2.2 * motion;
              x += r.tx * a;
              y += r.ty * a;
              gleam = 1 + 0.04 * Math.cos(TAU * beat) * reach;
            }
          } else if (fine) {
            const cycles = s.shore || s.period > 4.7 ? 2 : 3;
            const q = fract(cycles * paceAt(s.x) + s.phase);
            const along = (q - 0.5) * s.travel * 0.55 * motion;
            const bent = (q - 0.5) * reach;
            const arc = (bent * bent - 1 / 12) * s.bend * 4;
            x += ux * along - uy * arc;
            y += uy * along + ux * arc;
            lean = (bent * s.bend * 8) / Math.max(1, s.travel);
            opacity *= mix(1, smooth(0, 0.2, q) * (1 - smooth(0.8, 1, q)), fades);
          } else {
            const w = TAU * (2 * paceAt(s.x) - s.x / 260 + s.y / 190 + 0.15 * s.phase);
            const a = Math.sin(w) * s.travel * 0.11 * motion;
            x += ux * a;
            y += uy * a;
          }
          sample(art, x, y, here);
          const lift = s.shade * gleam * (kind === FOAM ? 1 + (foam - 1) * 0.07 : 1);
          put(x, y, (ux - uy * lean) * s.length, (uy + ux * lean) * s.length, s.size,
            mix(s.own[0], here[0], carried) * lift, mix(s.own[1], here[1], carried) * lift,
            mix(s.own[2], here[2], carried) * lift, opacity, s.key);
        }
      };

      // A face stroke; `box` carries the same way, smaller, onto the second wave.
      const climb = (strokeList, box) => {
        const sx = box ? (box.x1 - box.x0) / 370 : 1;
        const sy = box ? (box.foot - box.top) / 270 : 1;
        for (const s of strokeList) {
          const pace = paceAt(box ? box.x0 + (s.x - 340) * sx : s.x);
          const f = fract(suspended ? s.cycles * pace + s.phase
            : (pace * motion) / (s.period * (box ? 0.86 : 1)) + s.phase);
          // held below 1, a stroke goes only part of the way either side of its own place
          const q = suspended && reach < 1 ? s.phase + (f - s.phase) * reach : f;
          const top = box ? crestAt(s.x - 42) : crest(s.x - 42);
          place(s, q, top, p);
          place(s, q < 0.98 ? q + 0.016 : q - 0.016, top, ahead);
          const forward = q < 0.98 ? 1 : -1;
          let x = p.x, y = p.y;
          let dx = (ahead.x - p.x) * forward, dy = (ahead.y - p.y) * forward;
          if (box) {
            x = box.x0 + (x - 290) * sx;
            y = box.foot + (y - 342) * sy;
            dx *= sx;
            dy *= sy;
          }
          sample(art, x, y, here);
          const kind = kindOf(x, y, here);
          if (kind === LAND) continue;
          const accent = s.accent ? smooth(0.04, 0.15, q) * (1 - smooth(0.36, 0.56, q)) : 0;
          const cover = coverOf(here);
          // continuous, so no mark blinks as it crosses the sky's edge
          const sky = smooth(16, 36, here[0] - here[1]) * smooth(18, 38, here[0] - here[2]) * (1 - smooth(290, 320, y));
          // spray: a few small dots over the sky, only just above painted foam
          const spray = s.fleck && sky > 0
            ? sky * p.white * coverOf(sample(art, x, y + 20 * (box ? sy : 1), near)) : 0;
          // how much this dab is showing as one of a group: low and mid face only, never toward ivory
          const group = s.tone
            ? smooth(0.08, 0.22, q) * (1 - smooth(0.56, 0.74, q)) * (1 - sky) * (1 - smooth(118, 180, lumOf(here))) : 0;
          let long = (s.length * (box ? 0.72 : 1) * (1 + 1.2 * accent) * (1 - 0.35 * smooth(0.82, 1, q))
            * (1 - 0.6 * spray)) / (Math.hypot(dx, dy) || 1);
          const white = Math.max(p.white * cover, 0.8 * spray) * clamp(0.66 + 0.24 * foam);
          let opacity = p.alpha * (0.34 + 0.11 * p.white) * (1 - 0.65 * sky);
          opacity *= 1 - 0.3 * smooth(150, 225, lumOf(here)) * smooth(0.72, 0.94, q);
          opacity *= 1 - 0.45 * smooth(368, 408, y);
          opacity = mix(opacity, p.alpha * 0.45, Math.max(spray, accent));
          // pale green marks carry the eye up the face before the water turns white
          const green = Math.max(s.jade ? 0.62 * smooth(0.12, 0.38, q) : 0, 0.75 * accent) * (1 - sky);
          const shade = mix(s.shade, 0.96 + 0.08 * s.key, white);
          let r = here[0] * shade, g = here[1] * shade, b = here[2] * shade;
          if (group > 0) {
            const strength = group * (0.25 + 0.07 * Math.min(1.6, motion));
            r = mix(r, s.tone[0], strength);
            g = mix(g, s.tone[1], strength);
            b = mix(b, s.tone[2], strength);
            opacity = mix(opacity, p.alpha * 0.54, group);
          }
          if (suspended) opacity *= mix(1, smooth(0, 0.08, f) * (1 - smooth(0.9, 1, f)), fades);
          const red = mix(mix(r, JADE[0], green), CREAM[0] * shade, white);
          const gre = mix(mix(g, JADE[1], green), CREAM[1] * shade, white);
          const blu = mix(mix(b, JADE[2], green), CREAM[2] * shade, white);
          put(x, y, dx * long, dy * long,
            s.size * (box ? 0.82 : 1) * (1 + 0.14 * white * (foam - 0.6)) * (1 - 0.35 * spray) * (1 + 0.2 * group),
            red, gre, blu, opacity, s.key);
        }
      };

      // Each bead leaves its clump, lifting to the right, and fades within 27 pixels; a few carry
      // out over the orange, warming as they go.
      const drift = () => {
        for (const d of beads) {
          const q = fract(d.cycles * paceAt(d.x) + d.phase);
          const far = d.reach * Math.min(1.15, motion);
          const ox = far * q * 0.7, oy = far * d.rise * Math.sin(q * Math.PI * 0.62);
          const bound = Math.min(1, 27 / (Math.hypot(ox, oy) || 1));
          const opacity = 0.92 * mix(0.6, smooth(0, 0.14, q) * (1 - smooth(d.far ? 0.62 : 0.46, 1, q)), fades)
            * clamp(0.6 + 0.4 * foam);
          const warm = d.far ? smooth(0.15, 0.7, q) * reach : 0;
          put(d.x + ox * bound, d.y - oy * bound, 1.9, -d.rise, d.size * (1 - 0.3 * q * reach),
            mix(SPUME[0], WARM[0], warm), mix(SPUME[1], WARM[1], warm), mix(SPUME[2], WARM[2], warm),
            opacity, d.key);
        }
      };

      if (suspended) {
        hold(seaUnder, false);
        hold(seaFine, true);
      } else {
        lay(seaUnder);
        lay(seaFine);
      }
      climb(main, null);
      climb(small, second);
      drift();
      // rocks and sand last, so no water is painted over them
      if (suspended) {
        hold(landUnder, false);
        hold(landFine, true);
      } else {
        lay(landUnder);
        lay(landFine);
      }
    },
  };
}
