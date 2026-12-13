/* ============================================================
   THE PAINTED SAILBOAT: seated in the water, taking the shared passing breeze.

   Pure: no DOM, no canvas, no noise, nothing remembered between frames, so any time may be sought.
   Design space 960 x 720, y down. begin() once a frame, then pose() and swell() per dab: neither
   allocates, and neither asks the breeze again.
   ============================================================ */
export const HULL = 15, CANVAS = 16;

// (sail weights: grid spacing, and the pinned margin, wider than a cell's diagonal so that blending
// between grid nodes can never move a point of the boundary)
const CELL = 4, PIN = 6;
const BELLY = 6, HEEL_MAX = 0.019, CALM = 1.8, CHOP = 2.2;
// (the water under the gust, sampled across the width)
const COLS = 25, COL = 960 / (COLS - 1);
// (no swell this far above the pivot and beyond: the horizon stays still)
const FAR = 110, NEAR = 10;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  };

// (how far from the polygon's boundary, sloping edges and all)
const edgeDistance = (poly, x, y) => {
  let best = Infinity;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [ax, ay] = poly[j], dx = poly[i][0] - ax, dy = poly[i][1] - ay,
      u = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1), 0, 1);
    best = Math.min(best, Math.hypot(x - ax - dx * u, y - ay - dy * u));
  }
  return best;
};
const inside = (poly, x, y) => {
  let odd = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [ax, ay] = poly[j], [bx, by] = poly[i];
    if (ay > y !== by > y && x < ax + ((bx - ax) * (y - ay)) / (by - ay)) odd = !odd;
  }
  return odd;
};
// (the edge itself counts, so that rigid wins where the two meet)
const holds = (poly, x, y) => inside(poly, x, y) || edgeDistance(poly, x, y) < 1e-6;

// (one sail's belly weight, settled once: 0 at and beyond its edges, 1 deep inside)
function sailGrid(poly) {
  const xs = poly.map(p => p[0]), ys = poly.map(p => p[1]),
    x0 = Math.min(...xs), y0 = Math.min(...ys),
    w = Math.ceil((Math.max(...xs) - x0) / CELL) + 2, h = Math.ceil((Math.max(...ys) - y0) / CELL) + 2,
    v = new Float32Array(w * h);
  let deep = 0, sx = 0, sy = 0, sum = 0;
  for (let j = 0, c = 0; j < h; j++)
    for (let i = 0; i < w; i++, c++) {
      const x = x0 + i * CELL, y = y0 + j * CELL;
      if (!inside(poly, x, y)) continue;
      v[c] = edgeDistance(poly, x, y);
      deep = Math.max(deep, v[c]);
    }
  const full = Math.max(PIN + CELL, deep * 0.85);
  for (let j = 0, c = 0; j < h; j++)
    for (let i = 0; i < w; i++, c++) {
      v[c] = smooth(PIN, full, v[c]);
      sx += (x0 + i * CELL) * v[c];
      sy += (y0 + j * CELL) * v[c];
      sum += v[c];
    }
  // (where the sail meets the wind: the middle of its belly)
  return { x0, y0, w, h, v, cx: sum ? sx / sum : x0, cy: sum ? sy / sum : y0 };
}

// (opt-in `rock`: a long rising swell, pixels at rock 1, and the most it may pitch the hull)
const ROLL = 5.5, PITCH_MAX = 0.03;

export function sailing({ pivot: [px, py], rigid = [], cloth = [], rock = 0 }) {
  const roll = ROLL * clamp(rock || 0, 0, 1.5);
  // (bow and stern: where the hull, the first rigid outline, reaches to either side)
  const hull = rigid[0]?.map(p => p[0]) ?? [px - 80, px + 80],
    stern = Math.min(...hull), bow = Math.max(...hull);
  const sails = cloth.map(sailGrid), wind = new Float64Array(sails.length), water = new Float64Array(COLS);
  let time = 0, cos = 1, sin = 0, rise = 0;

  const role = (x, y) => {
    for (let i = 0; i < rigid.length; i++) if (holds(rigid[i], x, y)) return HULL;
    for (let i = 0; i < cloth.length; i++) if (holds(cloth[i], x, y)) return CANVAS;
    return 0;
  };

  // (how far the water, and whatever floats on it, stands below rest at a place: pixels, y down)
  const swell = (x, y) => {
    const env = smooth(py - FAR, py - NEAR, y);
    if (!env) return 0;
    const at = clamp(x / COL, 0, COLS - 1), i = Math.min(COLS - 2, at | 0),
      g = water[i] + (water[i + 1] - water[i]) * (at - i);
    return env * (CALM * Math.sin(x * 0.018 - time * 1.1) + CHOP * g * Math.sin(x * 0.026 - time * 1.7) + long(x));
  };
  const long = x => (roll ? roll * Math.sin(x * 0.0085 - time * 0.9) : 0);

  // (drawn: a gesture's own signed wind, on top of the passing breeze)
  function begin(t, breeze, gain = 1, drawn = 0) {
    const k = clamp(gain || 0, 0, 1.6), extra = clamp(drawn || 0, -1, 1),
      energy = (x, y, lag) => (breeze ? clamp(breeze.sample(x, y, t, lag) || 0, 0, 1) * k : 0);
    time = t;
    for (let i = 0; i < COLS; i++) water[i] = Math.min(1.6, energy(i * COL, py, 0) + 0.5 * Math.abs(extra));
    for (let i = 0; i < sails.length; i++)
      wind[i] = clamp(energy(sails[i].cx, sails[i].cy, 0.15) + extra, -1, 1.15);
    // (the hull is heavy: it heels after the gust, over a little stretch of its past)
    const late = 0.3 * energy(px, py, 0.3) + 0.4 * energy(px, py, 0.8) + 0.3 * energy(px, py, 1.4),
      // (positive leans the mast head to the right, downwind)
      heel = clamp(0.0025 * Math.sin(t * 0.73) + 0.012 * late + 0.005 * extra, -HEEL_MAX, HEEL_MAX);
    // (the long swell lifts bow and stern in turn; y down, so a lower bow turns positive)
    const pitch = clamp((long(bow) - long(stern)) / (bow - stern || 1), -PITCH_MAX, PITCH_MAX),
      angle = heel + pitch;
    cos = Math.cos(angle);
    sin = Math.sin(angle);
    rise = swell(px, py);
  }

  function pose(part, x, y, out) {
    if (part !== HULL && part !== CANVAS) {
      out.x = x;
      out.y = y;
      return out;
    }
    let X = x;
    if (part === CANVAS) {
      // (the belly is added at rest, then heeled with the boat: the edges stay sewn to it)
      let weight = 0, blow = 0;
      for (let s = 0; s < sails.length; s++) {
        const g = sails[s], u = (x - g.x0) / CELL, v = (y - g.y0) / CELL;
        if (u < 0 || v < 0 || u >= g.w - 1 || v >= g.h - 1) continue;
        const i = u | 0, j = v | 0, a = u - i, b = v - j, c = j * g.w + i,
          here = (g.v[c] * (1 - a) + g.v[c + 1] * a) * (1 - b) + (g.v[c + g.w] * (1 - a) + g.v[c + g.w + 1] * a) * b;
        if (here > weight) {
          weight = here;
          blow = wind[s];
        }
      }
      X += weight * (BELLY * blow + 0.7 * Math.sin(time * 0.9 - y * 0.02));
    }
    const rx = X - px, ry = y - py;
    out.x = px + rx * cos - ry * sin;
    out.y = py + rx * sin + ry * cos + rise;
    return out;
  }

  return { role, begin, pose, swell };
}
