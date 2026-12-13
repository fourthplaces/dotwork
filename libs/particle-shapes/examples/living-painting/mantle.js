// The Red Cape: the cloak moves as one painted mass pinned at the neck, and the chimney smoke
// climbs its painted plume. Pure functions of absolute seconds, in page px (960 x 720).
// pose() writes where a mark is NOW from where it was painted (x, y); nothing is integrated.

export const CLOAK = 20, SMOKE = 21, FIGURE = 22;

const TAU = Math.PI * 2;
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const frac = v => v - Math.floor(v);
// stable 0..1 phase of a painted rest position
const hash = (x, y) => {
  let h = Math.imul(Math.round(x * 8) | 0, 0x27d4eb2d) ^ Math.imul(Math.round(y * 8) | 0, 0x165667b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const inside = (poly, x, y) => {
  let c = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if ((yi > y) !== (yk > y) && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) c = !c;
  }
  return c;
};
const edgeDistance = (poly, x, y) => {
  let best = Infinity;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [ax, ay] = poly[k], dx = poly[i][0] - ax, dy = poly[i][1] - ay;
    const u = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1), 0, 1);
    best = Math.min(best, Math.hypot(x - ax - u * dx, y - ay - u * dy));
  }
  return best;
};

// the cloth's slow wave
const PERIOD = 7;     // seconds
const CARRY = 0.85;   // cycles of delay from the neck to the free edge
const LIFT = 13.5;    // px each side at the hem, in a Gentle gust
const QUIET = 0.4;    // share of that the cloak keeps with no gust
const EASE = 0.8;     // seconds for a change of gust or breeze to settle in
const SEAM = 14;      // px: cloth this close to the figure stays with it
const LEFT = 7;       // the leftmost the painting goes
// the plume, chimney to wisp, as offsets from the chimney
const PLUME = [[0, 0], [13, -38], [-11, -64], [11, -92], [34, -105], [37, -148]];

export function mantle(config) {
  const { cloak, figure, smoke, pin, hem, chimney } = config;
  const [px, py] = pin;

  // fold guides: angle and length from the pin to each hem point
  const guides = hem.map(([x, y]) => ({ a: Math.atan2(y - py, x - px), r: Math.hypot(x - px, y - py) }))
    .sort((a, b) => a.a - b.a);
  const first = guides[0], last = guides[guides.length - 1];
  const lengthAt = a => {
    if (a <= first.a) return first.r;
    for (let i = 1; i < guides.length; i++) {
      const p = guides[i - 1], q = guides[i];
      if (a <= q.a) return p.r + (q.r - p.r) * (a - p.a) / (q.a - p.a || 1);
    }
    return last.r;
  };

  // the plume as a smooth curve (Catmull-Rom), s 0 at the chimney and 1 at the top
  const spine = PLUME.map(([x, y]) => [chimney[0] + x, chimney[1] + y]);
  const N = spine.length - 1;
  const along = (s, axis) => {
    const u = clamp(s, 0, 1) * N, i = Math.min(N - 1, Math.floor(u)), f = u - i;
    const a = spine[Math.max(0, i - 1)][axis], b = spine[i][axis], c = spine[i + 1][axis], d = spine[Math.min(N, i + 2)][axis];
    return b + 0.5 * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
  };
  const nearest = (x, y) => {
    let best = Infinity, at = 0;
    for (let i = 0; i <= 100; i++) {
      const d = Math.hypot(x - along(i / 100, 0), y - along(i / 100, 1));
      if (d < best) { best = d; at = i / 100; }
    }
    return at;
  };
  // each smoke mark's place in the plume, found once
  const places = new Map();
  const placeOf = (x, y) => {
    const key = x + ',' + y;
    let p = places.get(key);
    if (!p) {
      const s = nearest(x, y);
      p = { s, dx: x - along(s, 0), dy: y - along(s, 1), phase: hash(x, y) };
      places.set(key, p);
    }
    return p;
  };

  let time = null, gust = 1, air = 0, drawn = null;

  // how hard the breeze blows at the neck, 0..1
  const windAt = (breeze, t) => {
    const v = typeof breeze?.sample === 'function' ? breeze.sample(px, py, t) : breeze;
    const w = typeof v === 'number' ? v : v?.strength ?? v?.gust ?? Math.hypot(v?.x ?? 0, v?.y ?? 0);
    return clamp(Number.isFinite(w) ? Math.abs(w) : 0, 0, 1);
  };

  return {
    role(x, y) {
      if (inside(figure, x, y)) return FIGURE;
      if (inside(cloak, x, y)) return CLOAK;
      if (inside(smoke, x, y)) return SMOKE;
      return 0;
    },

    // once a frame. The wave's clock never changes speed (so any second can be sought);
    // the passing gust (gain) and the wind only open the folds. Between neighbouring frames
    // they ease in; a seek takes them as they are.
    begin(t, breeze, gain = 1, drawnAt) {
      const dt = time === null ? -1 : t - time;
      const k = dt >= 0 && dt < 0.5 ? 1 - Math.exp(-dt / EASE) : 1;
      gust += (clamp(gain, 0, 1.5) - gust) * k;
      air += (windAt(breeze, t) - air) * k;
      time = t;
      drawn = typeof drawnAt === 'function' ? drawnAt : null;
    },

    pose(part, x, y, out) {
      out.x = x; out.y = y; out.turn = 0; out.opacity = 1;

      if (part === CLOAK) {
        const rx = x - px, ry = y - py, r = Math.hypot(rx, ry);
        let a = Math.atan2(ry, rx);
        if (a < -Math.PI / 2) a += TAU; // above the pin, left side: continue past pi
        const u = clamp(r / lengthAt(a), 0, 1);
        // neck and the seam against the figure are locked
        const lock = smooth(0.06, 0.95, u) * smooth(0, SEAM * 2, edgeDistance(figure, x, y));
        if (lock === 0) return out;
        // which fold: 0 the lowest guide, 1 the outermost
        const fan = clamp((a - first.a) / (last.a - first.a || 1), 0, 1);
        const phase = TAU * (time / PERIOD - CARRY * u - 0.16 * fan);
        // the main swell plus a smaller, later one in the outer half: soft follow through
        // (an odd harmonic, so it lifts as far as it falls)
        const wave = Math.sin(phase) + 0.12 * smooth(0.35, 1, u) * Math.sin(3 * phase - 1.3);
        const strength = (QUIET + (1 - QUIET) * gust) * (1 + 0.08 * air * Math.min(gust, 1))
          * (1 + 0.1 * (drawn ? clamp(drawn(x, y) || 0, -1, 1) : 0));
        const lift = LIFT * lock * strength * wave;                                    // px, up and down
        const fanning = 2.2 * lock * strength * Math.sin(TAU * time / (PERIOD * 2) - 2.4 * u) * (fan - 0.5);
        const sway = 3.4 * lock * strength * Math.sin(phase - 1.5);
        out.x = Math.max(Math.min(x, LEFT), x + sway - fanning * Math.sin(a));
        out.y = y + lift + fanning * Math.cos(a);
        // the mark tips with the slope of the passing fold
        out.turn = -0.09 * lock * strength * Math.cos(phase);
        return out;
      }

      if (part === SMOKE) {
        const p = placeOf(x, y);
        // every mark climbs the whole curve on its own clock, starting from where it was painted
        const run = frac(p.s + time / 14 + (p.phase - 0.5) * 0.04 * Math.sin(TAU * time / 14));
        const spread = 0.55 + 0.9 * run, home = 0.55 + 0.9 * p.s;
        const curl = Math.sin(TAU * (time / 7 + p.phase)) * 3.5 * run;
        const drift = 9 * smooth(0.6, 1, run) * (0.6 + 0.4 * air * Math.min(gust, 1));
        out.x = along(run, 0) + p.dx * spread / home + curl + drift;
        out.y = along(run, 1) + p.dy * spread / home;
        out.turn = 0.3 * Math.sin(TAU * (run + p.phase));
        // born faint at the chimney, gone before it wraps
        out.opacity = smooth(0, 0.1, run) * (1 - smooth(0.68, 0.97, run));
        return out;
      }

      return out; // the figure and everything else hold still
    },
  };
}
