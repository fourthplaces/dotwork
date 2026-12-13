/* ============================================================
   THE SNOWY BOUGHS: the painted branches bow under the passing breeze and spring back,
   and a few powder dabs shake loose, drift down and quietly reappear.

   Pure: no DOM, no randomness, no memory between frames. Everything is a function of
   (t, gain, drawn wind). Design space 960 x 720 page px, y down. Only setup allocates.

   spec:   [[rootX, rootY, tipX, tipY, radius], ...]
   breeze: passingBreeze() (.since, .period)
   rows:   { HX, HY, CL, KEY, CR, CG, CB, SZ, LN }, one entry per dab
   ============================================================ */

const TAU = Math.PI * 2;
const ONSET = 1.2; // the bough starts to answer this long before the crest (s)
const LOAD = 1.5; // time to the deepest bow (s)
const MAX_LOOSE = 45;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const mod = (v, m) => ((v % m) + m) % m;
const hash = v => {
  let h = Math.imul((v | 0) ^ 0x5bd1e995, 0x27d4eb2d);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
};

// Bow down, then a lightly damped lift past rest and back (zero slope at both joins).
function spring(tau, period) {
  if (tau < LOAD) return smooth(0, LOAD, tau);
  const s = tau - LOAD;
  return Math.exp(-1.1 * s) * (Math.cos(2.2 * s) + 0.5 * Math.sin(2.2 * s)) * (1 - smooth(period - 1, period, tau));
}

export function boughs(spec, breeze, rows, count) {
  const { HX, HY, CL, KEY, CR, CG, CB, SZ, LN } = rows;
  const period = breeze.period;
  const branches = spec.map(([rx, ry, tx, ty, radius], b) => {
    const dx = tx - rx, dy = ty - ry, len = Math.hypot(dx, dy) || 1;
    // the normal that points down the page
    let nx = -dy / len, ny = dx / len;
    if (ny < 0) { nx = -nx; ny = -ny; }
    const side = dx < 0 ? -1 : 1;
    return {
      rx, ry, tx, ty, radius, dx, dy, len, nx, ny,
      lag: 0.1 * side + 0.12 * hash(b),
      amp: 5.2 + 0.8 * hash(b + 101),
      phase: side * 1.3 + TAU * hash(b + 211),
    };
  });
  const B = branches.length;

  const bound = new Uint8Array(count);
  const owner = new Int16Array(count);
  const weight = new Float32Array(count); // flex at this dab, 0 (root) .. 1 (tip)
  const slope = new Float32Array(count); // radians of turn per px of tip travel
  const loose = new Uint8Array(count);
  const candidates = branches.map(() => []);

  for (let i = 0; i < count; i++) {
    const role = CL[i];
    if (!(role >= 0 && role <= 4)) continue;
    let best = 0, at = 0, along = 0;
    for (let b = 0; b < B; b++) {
      const r = branches[b];
      const s = clamp(((HX[i] - r.rx) * r.dx + (HY[i] - r.ry) * r.dy) / (r.len * r.len), 0, 1);
      const dist = Math.hypot(HX[i] - r.rx - r.dx * s, HY[i] - r.ry - r.dy * s);
      const w = (1 - smooth(0.5 * r.radius, r.radius, dist)) * Math.pow(clamp((s - 0.08) / 0.92, 0, 1), 1.5);
      if (w > best) { best = w; at = b; along = s; }
    }
    if (best < 0.01) continue;
    bound[i] = 1;
    owner[i] = at;
    weight[i] = best;
    slope[i] = (best * 1.5) / (Math.max(along, 0.2) * branches[at].len);

    const unit = Math.max(CR[i], CG[i], CB[i]) > 1.5 ? 255 : 1; // colours may be 0..1 or 0..255
    const red = CR[i] / unit, green = CG[i] / unit, blue = CB[i] / unit;
    const white = Math.min(red, green, blue) > 0.68 && blue >= red - 0.01;
    if (white && SZ[i] < 2.3 && along > 0.65) {
      // short dabs first, then a stable shuffle
      candidates[at].push({ i, score: (LN[i] < 7 ? 0 : 1) + hash(Math.floor(KEY[i] * 65536) + i) });
    }
  }

  // one per branch in turn (long boughs may give three), up to the cap
  for (const list of candidates) list.sort((a, b) => a.score - b.score);
  for (let round = 0, n = 0; round < 3; round++) {
    for (let b = 0; b < B && n < MAX_LOOSE; b++) {
      const quota = branches[b].len > 90 ? 3 : branches[b].len > 45 ? 2 : 1;
      if (round < quota && round < candidates[b].length) { loose[candidates[b][round].i] = 1; n++; }
    }
  }

  const moveX = new Float64Array(B), moveY = new Float64Array(B), clock = new Float64Array(B);
  let wind = 0;

  function begin(t, gain, drawnAt) {
    wind = clamp(Number(gain) || 0, 0, 1);
    for (let b = 0; b < B; b++) {
      const r = branches[b];
      const tau = mod(breeze.since(r.tx, r.ty, t) + ONSET - r.lag, period);
      const drawn = clamp((drawnAt && Number(drawnAt(r.tx, r.ty))) || 0, -1, 1);
      const gust = wind * spring(tau, period);
      const ambient = 0.9 * Math.sin(t * TAU * 0.23 + r.phase);
      const down = r.amp * gust + ambient + 1.5 * Math.abs(drawn);
      clock[b] = tau;
      moveX[b] = r.nx * down + 0.8 * gust + 2.5 * drawn;
      moveY[b] = r.ny * down;
    }
  }

  function pose(i, out) {
    out.x = HX[i];
    out.y = HY[i];
    out.turn = 0;
    out.opacity = 1;
    if (!bound[i]) return out;
    const b = owner[i], r = branches[b], w = weight[i];
    let held = 1;
    if (loose[i] && wind > 0) {
      const h = hash(i + 7919);
      const start = LOAD - 0.2 + 0.7 * h;
      const length = Math.max(0.5, Math.min(3.6 + 1.2 * hash(i + 31), period - start - 1.2));
      const since = clock[b] - start;
      if (since > 0 && since < length) {
        const p = since / length;
        const fall = (35 + 50 * hash(i + 523)) * wind;
        held = 1 - smooth(0, 0.3, p);
        out.x += (8 + 18 * h) * wind * p + 3 * p * Math.sin(TAU * (1.3 * p + h));
        out.y += fall * p * (0.45 + 0.55 * p);
        out.turn = (h - 0.5) * 2.4 * p;
        out.opacity = 1 - smooth(0.6, 1, p);
      } else if (since >= length) {
        // back at rest while unseen, then softly in again
        out.opacity = smooth(0.15, 1.1, since - length);
      }
    }
    out.x += moveX[b] * w * held;
    out.y += moveY[b] * w * held;
    out.turn += ((r.dx * moveY[b] - r.dy * moveX[b]) / r.len) * slope[i] * held;
    return out;
  }

  begin(0, 0);
  return { bound, begin, pose };
}
