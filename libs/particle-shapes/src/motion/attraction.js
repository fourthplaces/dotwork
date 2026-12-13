// attraction.js — dots that are travelling near each other lean together.
//
// APPROXIMATION (read this): this is not a simulation. Pair forces are baked
// once from the *unperturbed* base trajectories (`change.at`) at a coarse
// spacing of rate/6 ticks, blurred in time, and replayed as a positional
// offset added on top of the base path. Offsets never feed back into the
// forces.
//
// Neighbours: each sample looks at all 9 grid cells around a dot and takes up
// to 14 entries from EVERY cell at deterministic midpoint-stratified indices
// (floor((m + 0.5) * length / count)), weighting each by length / count so a
// thinned cell still counts for its full population. Dense regions are thus
// sampled evenly in every direction rather than favouring the first cells of
// a scan.
//
// Force: weight w = (1 - d2/r2)^2 falls smoothly to zero at the radius. The
// signed gain is soft: s = w * clamp((d2/r2 - NEAR^2) / NEAR^2, -1, 1), so
// attraction fades through zero at NEAR * radius and becomes repulsion closer
// in, with no jump. Sums are divided by (sum of w + 0.12), so a lone
// neighbour's influence also fades smoothly to zero at the radius, and the
// baked vector never exceeds the separation of a single pair.
//
// Replay: the baked vector is turned into an offset with gain 0.22 * pull
// along it and 1.20 * spin perpendicular to it. At the slider maximum
// (pull = 2) each dot of an isolated pair moves at most 0.44 of their
// separation, so the pair neither crosses nor fully collapses. The combined
// length is tanh soft-clamped at ~0.047 page units and only then multiplied
// by a sin^2 envelope that is zero at both ends of a row's travel interval:
// each dot still leaves from and arrives at exactly its base positions, and
// rows that are not 'became' (or have an empty interval) keep their base
// trajectory bit-for-bit.
//
// The bake does not depend on pull/spin: setForces never rebakes, it only
// bumps `retold` (on top of the base change's own `retold`).

const LIMIT = 0.047; // max offset, page units
const NEAR = 0.12; // around this fraction of radius, attraction fades into repulsion
const PER_CELL = 14; // max stratified samples taken from each of the 9 cells
const SOFT = 0.12; // added to the weight sum so lone neighbours fade smoothly
const PULL_GAIN = 0.22;
const SPIN_GAIN = 1.20;
const BLUR_PASSES = 3;

export function attract(change, { rate = 60, radius = 0.082 } = {}) {
  if (!(Number.isFinite(rate) && rate > 0)) {
    throw new RangeError(`attract: rate must be a finite positive number, got ${rate}`);
  }
  if (!(Number.isFinite(radius) && radius > 0)) {
    throw new RangeError(`attract: radius must be a finite positive number, got ${radius}`);
  }

  const n = change.n;
  const made = change.made;
  const tap = made.tap;
  const rests = made.rests || [];

  // Eligible rows: exactly kind 'became' with a non-empty travel interval.
  const rows = [], los = [], his = [];
  for (let i = 0; i < n; i++) {
    if (change.kindOf(i) !== 'became') continue;
    const rest = rests[i] || 0;
    const lo = tap + made.wait[i] + rest;
    const hi = tap + made.wait[i] + made.takes[i] - rest;
    if (!(hi > lo)) continue;
    rows.push(i); los.push(lo); his.push(hi);
  }
  const E = rows.length;

  const step = Math.max(1, Math.round(rate / 6));
  const t0 = Math.round(tap);
  const S = Math.max(1, Math.ceil((made.lasts || 0) / step) + 1); // covers tap+lasts inclusive
  let fxs = null, fys = null; // packed [e * S + k]
  let pull = 1, spin = 1;
  let told = 0; // bumped whenever setForces actually changes a knob

  // Baked once; independent of pull/spin.
  function bake() {
    if (fxs) return;
    fxs = new Float32Array(E * S);
    fys = new Float32Array(E * S);
    if (!E) return;
    const inv = 1 / radius, r2 = radius * radius;
    const n2 = NEAR * NEAR;
    const key = (cx, cy) => (cx + 32768) * 65536 + (cy + 32768);
    for (let k = 0; k < S; k++) {
      const tick = t0 + k * step;
      const { x, y } = change.at(tick);
      const grid = new Map();
      for (let e = 0; e < E; e++) {
        if (!(tick > los[e] && tick < his[e])) continue; // only dots currently travelling
        const i = rows[e];
        const c = key(Math.floor(x[i] * inv), Math.floor(y[i] * inv));
        const cell = grid.get(c);
        if (cell) cell.push(e); else grid.set(c, [e]);
      }
      for (let e = 0; e < E; e++) {
        if (!(tick > los[e] && tick < his[e])) continue;
        const i = rows[e], px = x[i], py = y[i];
        const cx = Math.floor(px * inv), cy = Math.floor(py * inv);
        let sx = 0, sy = 0, sw = 0;
        for (let gy = cy - 1; gy <= cy + 1; gy++) {
          for (let gx = cx - 1; gx <= cx + 1; gx++) {
            const cell = grid.get(key(gx, gy));
            if (!cell) continue;
            const len = cell.length;
            const count = len < PER_CELL ? len : PER_CELL;
            const scale = len / count; // each sample stands in for this many dots
            for (let m = 0; m < count; m++) {
              const o = cell[Math.floor((m + 0.5) * len / count)]; // midpoint stratified
              if (o === e) continue;
              const j = rows[o], dx = x[j] - px, dy = y[j] - py;
              const d2 = dx * dx + dy * dy;
              if (d2 >= r2 || d2 === 0) continue;
              const u2 = d2 / r2, f = 1 - u2;
              const w = f * f * scale; // smooth falloff to zero at radius
              let g = (u2 - n2) / n2; // soft sign: push apart when very close
              if (g < -1) g = -1; else if (g > 1) g = 1;
              const s = w * g;
              sx += dx * s; sy += dy * s; sw += w;
            }
          }
        }
        if (sw > 0) {
          const d = 1 / (sw + SOFT);
          fxs[e * S + k] = sx * d; fys[e * S + k] = sy * d;
        }
      }
    }
    // Smooth each row in time: symmetric 3-point [1 2 1]/4 blur, clamped ends.
    const tmp = new Float32Array(S);
    for (const buf of [fxs, fys]) {
      for (let e = 0; e < E; e++) {
        const b = e * S;
        for (let p = 0; p < BLUR_PASSES; p++) {
          for (let k = 0; k < S; k++) {
            const a = buf[b + (k > 0 ? k - 1 : 0)], c = buf[b + (k < S - 1 ? k + 1 : k)];
            tmp[k] = 0.25 * a + 0.5 * buf[b + k] + 0.25 * c;
          }
          buf.set(tmp, b);
        }
      }
    }
  }

  // Offset for eligible index e at time t, written into ox/oy.
  let ox = 0, oy = 0;
  function offset(e, t) {
    ox = 0; oy = 0;
    const lo = los[e], hi = his[e];
    if (!(t > lo && t < hi)) return;
    const s = (t - t0) / step;
    let k = Math.floor(s);
    if (k < 0) k = 0; else if (k > S - 1) k = S - 1;
    const k1 = k < S - 1 ? k + 1 : k;
    let f = s - k;
    if (f < 0) f = 0; else if (f > 1) f = 1;
    const b = e * S;
    const fx = fxs[b + k] + (fxs[b + k1] - fxs[b + k]) * f;
    const fy = fys[b + k] + (fys[b + k1] - fys[b + k]) * f;
    const gp = PULL_GAIN * pull, gs = SPIN_GAIN * spin;
    const vx = fx * gp - fy * gs;
    const vy = fy * gp + fx * gs;
    const len = Math.hypot(vx, vy);
    if (!(len >= 1e-9)) return;
    const sn = Math.sin(Math.PI * (t - lo) / (hi - lo));
    // Soft cap the combined length at LIMIT, then apply the envelope.
    const g = LIMIT * Math.tanh(len / LIMIT) / len * (sn * sn);
    ox = vx * g; oy = vy * g;
  }

  const off = () => pull === 0 && spin === 0;
  let ax = null, ay = null, wx = null, wy = null;

  function at(tick) {
    if (!off()) bake(); // always before change.at, never after
    const base = change.at(tick);
    if (!ax || ax.length !== base.x.length) {
      ax = new Float32Array(base.x.length); ay = new Float32Array(base.y.length);
    }
    ax.set(base.x); ay.set(base.y);
    if (!off()) {
      for (let e = 0; e < E; e++) {
        offset(e, tick);
        const i = rows[e];
        ax[i] += ox; ay[i] += oy;
      }
    }
    return { ...base, x: ax, y: ay };
  }

  function was(tick, ago) {
    if (!off()) bake();
    const base = change.was(tick, ago);
    if (!wx || wx.length !== base.x.length) {
      wx = new Float32Array(base.x.length); wy = new Float32Array(base.y.length);
    }
    wx.set(base.x); wy.set(base.y);
    if (!off()) {
      for (let e = 0; e < E; e++) {
        const i = rows[e];
        offset(e, tick - ago[i]);
        wx[i] += ox; wy[i] += oy;
      }
    }
    return { ...base, x: wx, y: wy };
  }

  return {
    n: change.n, home: change.home, place: change.place, entity: change.entity, shape: change.shape,
    affected: E,
    at, was,
    setForces(p = 1, s = 1) {
      p = +p; s = +s;
      if (p === pull && s === spin) return; // no change: nothing retold
      pull = p; spin = s;
      told++; // knobs only affect replay; the bake is reused as-is
    },
    get retold() { return (change.retold || 0) + told; },
  };
}
