// September Wheat: Gust's painted wheat and farmhouse over a sky whose two ivory cloud banks move
// again, as the same particles carried in moist air.
//   makeWheat(art) -> { frame(seconds, look, controls), ground, dotsGround }
// art is raw 960x720 RGBA and is left as it was. The clouds are lifted off a copy, the blue behind
// them is rebuilt, and Gust paints that clean copy on its 12 s loop. The cloud marks go on after it,
// on their own unbounded clock, and only where the sky is clear.
// controls: Gust's (motion, stroke, relief), wind, and clouds 'air' | 'drift' | 'off'.
import { tide } from '../tide/tide.js';
import { direction } from '../tide/direction.js';
import { billows } from '../bend/weather.js';

const WIDE = 960, HIGH = 720, LOOP = 12, SPEED = 8, MOST = 11800;
const HORIZON = 180; // no cloud is lifted or laid from this row down
const ROWS = HORIZON + 8;
// The cypress: nothing in this box is ever lifted or repainted.
const CYPRESS = { x0: 256, x1: 299, y0: 132 };
// Where the two banks are looked for, with room for their edges.
const BANKS = [[84, 8, 724, 142], [432, 78, 960, HORIZON]];
const FADE = 12; // px, the soft margin inside a bank's box

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const hash = (i, salt = 0) => {
  let h = Math.imul(i | 0, 0x27d4eb2d) ^ Math.imul((salt | 0) + 0x165667b1, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
};

const at = (x, y) => (clamp(y | 0, 0, HIGH - 1) * WIDE + clamp(x | 0, 0, WIDE - 1)) * 4;
const warmth = (c, p) => c[p] - c[p + 2];
const light = (c, p) => c[p] * 0.3 + c[p + 1] * 0.59 + c[p + 2] * 0.11;
const guarded = (x, y) => y >= HORIZON || (x >= CYPRESS.x0 && x <= CYPRESS.x1 && y >= CYPRESS.y0);

// The clear blue of every row: the mean of its bluer pixels, evened out from row to row.
function skyRows(art) {
  const rows = Array.from({ length: ROWS }, (_, y) => {
    const blues = [];
    for (let x = 0; x < WIDE; x += 2) {
      const p = at(x, y);
      if (!guarded(x, Math.min(y, HORIZON - 1)) && warmth(art, p) < -30) blues.push(p);
    }
    if (blues.length < 12) return null;
    blues.sort((a, b) => warmth(art, a) - warmth(art, b));
    const some = blues.slice(Math.floor(blues.length * 0.15), Math.ceil(blues.length * 0.55));
    return [0, 1, 2].map((j) => some.reduce((sum, p) => sum + art[p + j], 0) / some.length);
  });
  const known = rows.flatMap((c, y) => (c ? [y] : []));
  const filled = rows.map((c, y) => {
    if (c) return c;
    if (!known.length) return [96, 143, 190];
    return rows[known.reduce((best, k) => (Math.abs(k - y) < Math.abs(best - y) ? k : best))];
  });
  return filled.map((_, y) => {
    const near = filled.slice(Math.max(0, y - 6), y + 7);
    const c = [0, 1, 2].map((j) => near.reduce((sum, v) => sum + v[j], 0) / near.length);
    return { c, warm: c[0] - c[2], light: light(c, 0) };
  });
}

// How far a pixel stands from clear sky toward cloud: warmer, or paler. Much darker paint is not cloud.
function cloudiness(art, sky) {
  const out = new Float32Array(WIDE * ROWS);
  for (let y = 0; y < HORIZON; y++) {
    for (let x = 0; x < WIDE; x++) {
      if (guarded(x, y)) continue;
      const p = at(x, y), pale = light(art, p) - sky[y].light;
      if (pale < -34) continue;
      out[y * WIDE + x] = Math.max(0, warmth(art, p) - sky[y].warm, pale - 10);
    }
  }
  return out;
}

// The largest value within `reach` pixels, so a cloud's soft rim goes with it.
function spread(field, reach) {
  const across = new Float32Array(field.length), out = new Float32Array(field.length);
  for (let y = 0; y < ROWS; y++) {
    for (let x = 0; x < WIDE; x++) {
      let most = 0;
      for (let k = Math.max(0, x - reach); k <= Math.min(WIDE - 1, x + reach); k++) most = Math.max(most, field[y * WIDE + k]);
      across[y * WIDE + x] = most;
    }
  }
  for (let y = 0; y < ROWS; y++) {
    for (let x = 0; x < WIDE; x++) {
      let most = 0;
      for (let k = Math.max(0, y - reach); k <= Math.min(ROWS - 1, y + reach); k++) most = Math.max(most, across[k * WIDE + x]);
      out[y * WIDE + x] = most;
    }
  }
  return out;
}

// Smooth value noise, -1..1: the dry tooth of the rebuilt blue.
function noise(x, y) {
  const u = x / 11, v = y / 4.5, i = Math.floor(u), j = Math.floor(v);
  const corner = (a, b) => hash(a + b * 977, 71) * 2 - 1;
  const p = smooth(0, 1, u - i), q = smooth(0, 1, v - j);
  return mix(mix(corner(i, j), corner(i + 1, j), p), mix(corner(i, j + 1), corner(i + 1, j + 1), p), q);
}

// A copy of the art with every cloud pixel turned back to blue, textured from the clear sky mirrored
// in from either side of the cloud along its row.
function clearSky(art, sky, cloud) {
  const clean = new Uint8ClampedArray(art); // a real copy: Buffer's slice shares memory
  const near = spread(cloud, 4);
  for (let y = 0; y < HORIZON; y++) {
    const row = y * WIDE, open = (x) => x >= 0 && x < WIDE && !guarded(x, y) && near[row + x] < 7;
    const left = new Int32Array(WIDE), right = new Int32Array(WIDE);
    for (let x = 0, last = -1; x < WIDE; x++) left[x] = last = open(x) ? x : last;
    for (let x = WIDE - 1, last = -1; x >= 0; x--) right[x] = last = open(x) ? x : last;
    for (let x = 0; x < WIDE; x++) {
      const weight = smooth(7, 18, near[row + x]);
      const p = at(x, y);
      // the spread must not reach into dark foreground
      if (!weight || guarded(x, y) || light(art, p) - sky[y].light < -34) continue;
      const grain = [0, 0, 0];
      let total = 0;
      for (const edge of [left[x], right[x]]) {
        if (edge < 0) continue;
        const mirrored = 2 * edge - x, from = open(mirrored) ? mirrored : edge;
        const share = 1 / (1 + Math.abs(x - edge)), q = at(from, y);
        for (let j = 0; j < 3; j++) grain[j] += clamp(art[q + j] - sky[y].c[j], -14, 14) * share;
        total += share;
      }
      const tooth = noise(x, y) * 4;
      for (let j = 0; j < 3; j++) {
        const blue = clamp(sky[y].c[j] + (total ? grain[j] / total : 0) + tooth, 0, 255);
        clean[p + j] = mix(art[p + j], blue, weight);
      }
    }
  }
  return clean;
}

// How much cloud paint is at (x, y), 0..1, fading out toward the edge of its bank's box.
function cover(cloud, x, y) {
  const px = x | 0, py = y | 0;
  if (px < 0 || px >= WIDE || py < 0 || py >= HORIZON || guarded(px, py)) return 0;
  let inside = 0;
  for (const [x0, y0, x1, y1] of BANKS) {
    const side = Math.min(px - x0, x1 >= WIDE ? FADE : x1 - px);
    const height = Math.min(py - y0, y1 >= HORIZON ? (y1 - py) * 2 : y1 - py);
    // a bank cut off by the frame thins toward it, so no straight edge shows when it re-enters on the left
    const cut = x1 >= WIDE ? smooth(0, 52, WIDE - px) : 1;
    inside = Math.max(inside, smooth(0, FADE, side) * smooth(0, FADE, height) * cut);
  }
  return inside * smooth(22, 60, cloud[py * WIDE + px]);
}

// The way a dry stroke runs: along the cloud's edge where it has one, else a slim diagonal.
function lie(cloud, x, y, rest) {
  let xx = 0, yy = 0, xy = 0;
  for (let j = -4; j <= 4; j += 4) {
    for (let i = -4; i <= 4; i += 4) {
      const gx = cover(cloud, x + i + 2, y + j) - cover(cloud, x + i - 2, y + j);
      const gy = cover(cloud, x + i, y + j + 2) - cover(cloud, x + i, y + j - 2);
      xx += gx * gx;
      yy += gy * gy;
      xy += gx * gy;
    }
  }
  const sure = Math.hypot(xx - yy, 2 * xy) / (xx + yy + 1e-6);
  if (xx + yy < 0.08 || sure < 0.35) return rest;
  return 0.5 * Math.atan2(2 * xy, xx - yy) + Math.PI / 2;
}

// Broad paint first, fine paint over it.
function cloudMarks(art, cloud) {
  const marks = [];
  const passes = [
    { step: 6, size: 3.5, length: 12, opacity: 0.94, floor: 0.12 },
    { step: 3.8, size: 1.7, length: 9, opacity: 0.86, floor: 0.05 },
  ];
  passes.forEach((pass, k) => {
    const columns = Math.ceil(WIDE / pass.step), rows = Math.ceil(HORIZON / pass.step);
    for (let row = 0; row < rows; row++) {
      for (let col = 0; col < columns; col++) {
        const id = 6000000 + k * 100000 + row * columns + col;
        const x = (col + (row % 2 ? 0.7 : 0.3) + (hash(id, 1) - 0.5) * 0.6) * pass.step;
        const y = (row + 0.5 + (hash(id, 2) - 0.5) * 0.7) * pass.step;
        const share = cover(cloud, x, y);
        if (share < pass.floor) continue;
        const angle = lie(cloud, x, y, -0.32 + 0.22 * Math.sin(x * 0.019 + y * 0.047)) + (hash(id, 4) - 0.5) * 0.18;
        const long = pass.length * (0.7 + 0.6 * hash(id, 6)) * (0.6 + 0.4 * share);
        const p = at(x, y);
        marks.push({
          x, y, dx: Math.cos(angle) * long, dy: Math.sin(angle) * long,
          size: pass.size * (0.85 + 0.3 * hash(id, 7)) * (0.7 + 0.3 * share),
          r: art[p], g: art[p + 1], b: art[p + 2],
          opacity: pass.opacity * Math.sqrt(share),
          key: 0, z: mix(-0.75, -0.55, clamp((y - 22) / 158)),
        });
      }
    }
  });
  const stride = Math.max(1, marks.length / MOST);
  const kept = [];
  for (let i = 0; i < marks.length; i += stride) kept.push(marks[Math.floor(i)]);
  // golden-ratio steps: distinct, evenly spread and the same every time
  kept.forEach((m, i) => { m.key = ((i + 1) * 0.6180339887498949) % 1; });
  return kept;
}

// stableRows: a cloud mark behind the foreground keeps its row, unseen, instead of leaving the frame,
// so that a transition can follow each mark by its place.
export function makeWheat(art, { stableRows = false } = {}) {
  if (art?.length !== WIDE * HIGH * 4) throw new Error('September Wheat: art must be 960x720 RGBA');
  const sky = skyRows(art);
  const cloud = cloudiness(art, sky);
  const clean = clearSky(art, sky, cloud);
  const marks = cloudMarks(art, cloud);
  const drawClouds = billows(marks, SPEED);

  // what stands in front of the sky: anything on the clean copy that is darker or far warmer than it
  const front = new Uint8Array(WIDE * HORIZON);
  for (let y = 0; y < HORIZON; y++) {
    for (let x = 0; x < WIDE; x++) {
      const p = at(x, y);
      front[y * WIDE + x] = sky[y].light - light(clean, p) > 34 || warmth(clean, p) - sky[y].warm > 70 ? 1 : 0;
    }
  }
  const blocked = (x, y) => y >= HORIZON
    || (y >= 0 && x >= 0 && x < WIDE && front[(y | 0) * WIDE + (x | 0)] === 1);

  let elapsed = 0, wind = 1, live = 1, mode = 'air', sink = null;

  // a travelling cloud mark passes behind the foreground: none of its stroke may lie on it
  const behind = (x, y, dx, dy, size, r, g, b, opacity, key, z) => {
    const half = Math.hypot(dx, dy) / 2, ux = half ? dx / (2 * half) : 0, uy = half ? dy / (2 * half) : 0;
    for (let s = -1; s <= 1; s += 0.5) {
      const px = x + ux * half * s, py = y + uy * half * s;
      if (blocked(px, py) || blocked(px - size, py) || blocked(px + size, py) || blocked(px, py + size)) {
        if (stableRows) sink(x, y, dx, dy, size, r, g, b, 0, key, z);
        return;
      }
    }
    sink(x, y, dx, dy, size, r, g, b, opacity * (1 - smooth(HORIZON - 10, HORIZON, y)), key, z);
  };

  const base = direction(clean, 'Gust');
  const painter = tide(clean, () => ({
    ...base,
    draw(t, controls, put) {
      base.draw(t, controls, put);
      sink = put;
      drawClouds(elapsed, wind, controls.stroke ?? 1, 0, behind, live, mode);
    },
  }));

  function frame(seconds, look = 'Oil', { clouds = 'air', ...controls } = {}) {
    const time = Number.isFinite(seconds) ? seconds : 0;
    const motion = clamp(Number.isFinite(controls.motion) ? controls.motion : 1, 0, 1.6);
    elapsed = Math.max(0, time) * motion;
    wind = clamp(Number.isFinite(controls.wind) ? controls.wind : 1, 0, 1.6);
    live = Math.min(1, motion);
    mode = clouds;
    // tide holds a full picture at 12 s, so the wheat's loop is wrapped here
    return painter.frame(((time % LOOP) + LOOP) % LOOP, look, controls);
  }

  return { frame, ground: painter.ground, dotsGround: painter.dotsGround };
}
