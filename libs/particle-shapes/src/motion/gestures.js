/* ============================================================
   THE LIVING PAINTING'S FINGER-DRAWN CURRENTS: a stroke drawn over the painting moves its own oil.

   gestureField(P, hw, hh, strokes[, options]) -> apply(out, seconds)
   apply() mutates a freshly painted interpret() frame in place (rows j < P.length only: the row's
   K = out.places (3 if unsaid) points from out.path[2Kj], and now.seen while a mark is recycled) and
   returns out. Nothing
   is drawn on top: the painting's own marks are carried. now.z and out.long are never changed (every
   move is rigid: a shift and a turn, so a mark's length is kept).
   ANCHOR. A mark is sampled at, shifted with and turned about one place: the middle one (path sample
   floor((K - 1) / 2)) by default, or the sample a frame names in out.gestureAnchor (0 .. K - 1; the
   galaxy says its head, K - 1). Displacement and fades are functions of that place alone; the tail's direction only leans
   the brush about it.

   strokes: [{ points: [[x, y], ...], loop, start }], x and y 0..1 from the top-left; the LAST is the
   latest and wins where strokes overlap. `start` is optional session seconds: the stroke then runs
   from its own beginning and eases in (no jump when drawn over moving paint). P: the interpreter's rest marks (kind, part, flex are read once).

   OPEN STROKE. The line is smoothed with the engine's drawnLine (as painted.js does), resampled
   evenly and indexed in a coarse grid of its segments. Each frame a mark is projected from where it
   is NOW (so a cloud drifting across the stroke is steered) onto the line: its along-length and its
   offset in the line's own frame. It is carried forward (the drawing direction) up to `travel`, keeping
   its offset, so it rides the curve; the turn of the curve turns it, and it is drawn toward the
   tangent. Speed is strongest on the line and falls off over soft banks (CORE .. OUTER), so masses
   shear rather than tear. Past the end a mark eases to a stop (bounded). Each mark has its own phase:
   it travels once per pass (60 / OPEN_CYCLES s) and is faded out and in again, unseen, back at its
   painted place: a one-way conveyor, never a yoyo, never a visible pop.
   LOOP. The finger path's signed winding sets the orbit's sense; its centroid and mean radius the
   disc. Inside, the paint turns as a turntable in whole turns per pass (1 at the rim, 2 inside half
   the radius, 3 at the heart: a galaxy, fastest in the middle), coherent and seamless with no fade;
   in the soft bank outside the rim a mark only slides a short arc. Only where a turn is not whole
   (narrow rings, the bank) is a mark recycled with a fade, with staggered phases.
   Kept still by default: the house (mid marks without foliage flex, window lights), the tree's
   trunk and crown, the figure's legs; the body moves little, the cloak more. A rest mark may say
   its own `gesture` (0..1) to override.
   Everything is a function of (t mod 60): deterministic, seekable, seamless. The hot loop allocates
   nothing; per mark it costs a box test per stroke, and for marks near an open stroke a handful of
   segment projections from one grid cell.
   ============================================================ */
import { drawnLine, whereOn } from '../drawn-line.js';

export const GESTURE = Object.freeze({
  period: 60,
  openCycles: 24, // one open-stroke pass every 2.5 s
  loopCycles: 6, // one rim turn every 10 s
  ref: 960, // the px below are for a frame this many px wide
  core: 16, outer: 58, // open stroke: full speed within core, none past outer (px from the line)
  travel: [40, 130], // how far a mark on the line is carried in one pass (px), by line length
  ease: 30, // past the line's end a mark eases to a stop within this (px)
  seg: 8, // resampled segment length (px)
  minLength: 4, // shorter strokes are ignored (px)
  minRadius: 8, // smaller loops are ignored (px)
  bank: 40, // a loop's soft bank outside its rim (px, at least .35 radius)
  bankArc: 56, // how far a bank mark slides round the loop in one pass (px)
  align: 0.85, // how far a carried mark is turned toward the current
  maxStrokes: 8, maxPoints: 1024,
});

const TAU = Math.PI * 2;
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const frac = v => v - Math.floor(v);
const hash = j => {
  let h = Math.imul(j | 0, 0x27d4eb2d) ^ 0x165667b1;
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
// the angle from a to b, folded into (-pi/2, pi/2]: a mark is a line, either end may lead
const turnTo = (ax, ay, bx, by) => {
  let a = Math.atan2(ax * by - ay * bx, ax * bx + ay * by);
  if (a > Math.PI / 2) a -= Math.PI;
  else if (a <= -Math.PI / 2) a += Math.PI;
  return a;
};

// how much a rest mark may be carried (0 = kept still)
function holdOf(m) {
  if (!m || typeof m !== 'object') return 1;
  if (typeof m.gesture === 'number' && Number.isFinite(m.gesture)) return clamp(m.gesture, 0, 1);
  switch (m.kind) {
    case 'light': return 0; // windows
    case 'mid': return m.flex > 0 ? Math.min(1, m.flex) : 0; // stone, roof: still; foliage by its flex
    case 'tree': return m.part === 'trunk' || m.part === 'crown' ? 0 : 1; // wood still
    case 'character': return m.part === 'cloak' ? 0.8 : m.part === 'legs' ? 0 : 0.3;
    default: return 1;
  }
}

// a stroke's points in page units (y down), checked, thinned, without repeats
function pointsOf(stroke, hw, hh, px) {
  const raw = Array.isArray(stroke?.points) ? stroke.points : null;
  if (!raw || raw.length < 2) return null;
  const step = Math.max(1, Math.ceil(raw.length / GESTURE.maxPoints)), pts = [];
  // (every step-th point, and always the last)
  for (let i = 0, end = raw.length - 1; i <= end; i = i === end ? end + 1 : Math.min(end, i + step)) {
    const p = raw[i];
    const nx = Number(Array.isArray(p) ? p[0] : p?.x), ny = Number(Array.isArray(p) ? p[1] : p?.y);
    if (!Number.isFinite(nx) || !Number.isFinite(ny)) continue;
    const x = (clamp(nx, -0.5, 1.5) - 0.5) * 2 * hw, y = (clamp(ny, -0.5, 1.5) - 0.5) * 2 * hh;
    const last = pts[pts.length - 1];
    if (last && Math.hypot(x - last[0], y - last[1]) < 0.5 * px) continue;
    pts.push([x, y]);
  }
  return pts.length >= 2 ? pts : null;
}

// ---- an open stroke: resampled evenly, its segments indexed in a coarse grid ------------------
function openStroke(pts, px) {
  let rough = 0;
  for (let i = 1; i < pts.length; i++) rough += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
  if (!(rough >= GESTURE.minLength * px)) return null;
  const line = drawnLine(pts), len = line.length;
  if (!(len >= GESTURE.minLength * px)) return null;
  const K = clamp(Math.ceil(len / (GESTURE.seg * px)), 2, 400), h = len / K;
  const X = new Float64Array(K + 1), Y = new Float64Array(K + 1), TX = new Float64Array(K + 1), TY = new Float64Array(K + 1);
  const w = [0, 0, 0, 0];
  for (let i = 0; i <= K; i++) {
    whereOn(line.made, i / K, w);
    X[i] = w[0]; Y[i] = w[1]; TX[i] = w[3]; TY[i] = -w[2]; // side is (-ty, tx)
  }
  const outer = GESTURE.outer * px;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i <= K; i++) { x0 = Math.min(x0, X[i]); x1 = Math.max(x1, X[i]); y0 = Math.min(y0, Y[i]); y1 = Math.max(y1, Y[i]); }
  x0 -= outer; y0 -= outer; x1 += outer; y1 += outer;
  let cell = outer;
  while (Math.ceil((x1 - x0) / cell) * Math.ceil((y1 - y0) / cell) > 4096) cell *= 1.5;
  const cols = Math.max(1, Math.ceil((x1 - x0) / cell)), rows = Math.max(1, Math.ceil((y1 - y0) / cell));
  const counts = new Int32Array(cols * rows + 1);
  const each = fn => {
    for (let i = 0; i < K; i++) {
      const c0 = clamp(Math.floor((Math.min(X[i], X[i + 1]) - outer - x0) / cell), 0, cols - 1);
      const c1 = clamp(Math.floor((Math.max(X[i], X[i + 1]) + outer - x0) / cell), 0, cols - 1);
      const r0 = clamp(Math.floor((Math.min(Y[i], Y[i + 1]) - outer - y0) / cell), 0, rows - 1);
      const r1 = clamp(Math.floor((Math.max(Y[i], Y[i + 1]) + outer - y0) / cell), 0, rows - 1);
      for (let r = r0; r <= r1; r++) for (let c = c0; c <= c1; c++) fn(r * cols + c, i);
    }
  };
  each(k => counts[k + 1]++);
  for (let k = 0; k < cols * rows; k++) counts[k + 1] += counts[k];
  const items = new Int32Array(counts[cols * rows]), fill = counts.slice(0, cols * rows);
  each((k, i) => { items[fill[k]++] = i; });
  const travel = clamp(len, GESTURE.travel[0] * px, GESTURE.travel[1] * px);
  return { loop: false, len, K, h, X, Y, TX, TY, x0, y0, x1, y1, cell, cols, rows, start: counts, items, travel };
}

// ---- a loop: centre, mean radius, sense of turning --------------------------------------------
function loopStroke(pts, px) {
  const n = pts.length;
  if (n < 3) return null;
  let a2 = 0, cx = 0, cy = 0;
  for (let i = 0; i < n; i++) {
    const [xa, ya] = pts[i], [xb, yb] = pts[(i + 1) % n], c = xa * yb - xb * ya;
    a2 += c; cx += (xa + xb) * c; cy += (ya + yb) * c;
  }
  if (Math.abs(a2) < 1e-12) return null;
  cx /= 3 * a2; cy /= 3 * a2;
  let wr = 0, wl = 0;
  for (let i = 0; i < n; i++) {
    const [xa, ya] = pts[i], [xb, yb] = pts[(i + 1) % n], l = Math.hypot(xb - xa, yb - ya);
    wr += l * Math.hypot((xa + xb) / 2 - cx, (ya + yb) / 2 - cy); wl += l;
  }
  const R = wl > 0 ? wr / wl : 0;
  // (a scribble that encloses little is not a loop)
  if (!(R >= GESTURE.minRadius * px) || Math.abs(a2) / 2 < 0.15 * Math.PI * R * R) return null;
  const out = R + Math.max(0.35 * R, GESTURE.bank * px);
  // (shoelace > 0 with y down is clockwise on screen, which is the +angle turn in page units)
  return { loop: true, cx, cy, R, out, sense: a2 > 0 ? 1 : -1, x0: cx - out, y0: cy - out, x1: cx + out, y1: cy + out };
}

export function gestureField(P, hw, hh, strokes, options = {}) {
  const rest = Array.isArray(P) ? P : [];
  hw = Number(hw) > 0 ? Number(hw) : 1.2;
  hh = Number(hh) > 0 ? Number(hh) : 0.9;
  const px = (2 * hw) / GESTURE.ref;
  const period = Number(options?.period) > 0 ? Number(options.period) : GESTURE.period;

  // the strokes, oldest first (latest last), at most maxStrokes of the latest
  const list = [];
  const given = Array.isArray(strokes) ? strokes.slice(-GESTURE.maxStrokes) : [];
  for (const s of given) {
    const pts = pointsOf(s, hw, hh, px);
    if (!pts) continue;
    const made = (s.loop === true && loopStroke(pts, px)) || openStroke(pts, px);
    if (!made) continue;
    // `start` is optional: the session seconds the stroke was drawn at. With it the stroke runs on
    // its own clock from then and eases in once; without it, the shared clock at full strength.
    // (kept as `begun`: an open stroke's `start` is already its grid index)
    made.begun = Number.isFinite(s.start) ? s.start : null;
    list.push(made);
  }
  const apply = (out) => out;
  if (!list.length) return Object.assign(apply, { strokes: 0 });

  const n = rest.length;
  const hold = new Float32Array(n), phase = new Float32Array(n);
  for (let j = 0; j < n; j++) { hold[j] = holdOf(rest[j]); phase[j] = hash(j); }

  const core = GESTURE.core * px, outer = GESTURE.outer * px, outer2 = outer * outer, ease = GESTURE.ease * px;
  const fadeLo = 0.5 * px, fadeHi = 4 * px, arc = GESTURE.bankArc * px, align = GESTURE.align;
  const tOpen = period / GESTURE.openCycles, tLoop = period / GESTURE.loopCycles;
  const F = new Float64Array(4); // a frame on a line: x, y, tangent x, y
  // one stroke's effect on one mark: weight, dx, dy, turn, fade depth, pass (0..1)
  const E = new Float64Array(6);
  const clock = new Float64Array(list.length), gain = new Float64Array(list.length); // per stroke, per frame
  const win = U => smooth(0, 0.08, U) * (1 - smooth(0.88, 1, U));

  function frameAt(S, a) {
    const { K, X, Y, TX, TY } = S;
    if (a <= 0) { F[0] = X[0] + TX[0] * a; F[1] = Y[0] + TY[0] * a; F[2] = TX[0]; F[3] = TY[0]; return; }
    if (a >= S.len) { const e = a - S.len; F[0] = X[K] + TX[K] * e; F[1] = Y[K] + TY[K] * e; F[2] = TX[K]; F[3] = TY[K]; return; }
    const q = a / S.h, i = Math.min(K - 1, q | 0), f = q - i;
    F[0] = X[i] + (X[i + 1] - X[i]) * f; F[1] = Y[i] + (Y[i + 1] - Y[i]) * f;
    const tx = TX[i] + (TX[i + 1] - TX[i]) * f, ty = TY[i] + (TY[i + 1] - TY[i]) * f, l = Math.hypot(tx, ty) || 1;
    F[2] = tx / l; F[3] = ty / l;
  }

  function openAt(S, x, y, vx, vy, k, ph, t) {
    E[0] = 0;
    const c = Math.floor((x - S.x0) / S.cell), r = Math.floor((y - S.y0) / S.cell);
    if (c < 0 || r < 0 || c >= S.cols || r >= S.rows) return;
    const cellK = r * S.cols + c, { X, Y, items } = S;
    let best = outer2, bi = -1, bf = 0;
    for (let q = S.start[cellK], e = S.start[cellK + 1]; q < e; q++) {
      const i = items[q], ax = X[i], ay = Y[i], dx = X[i + 1] - ax, dy = Y[i + 1] - ay;
      const f = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1e-18), 0, 1);
      const ex = ax + dx * f - x, ey = ay + dy * f - y, d2 = ex * ex + ey * ey;
      if (d2 < best) { best = d2; bi = i; bf = f; }
    }
    if (bi < 0) return;
    const b = 1 - smooth(core, outer, Math.sqrt(best));
    if (b <= 0) return;
    const a = (bi + bf) * S.h;
    frameAt(S, a);
    const qx = F[0], qy = F[1], tx = F[2], ty = F[3];
    const rt = (x - qx) * tx + (y - qy) * ty, rn = (x - qx) * -ty + (y - qy) * tx; // in the line's frame
    const U = frac(t / tOpen + ph), go = b * k * S.travel;
    let a2 = a + go * U;
    if (a2 > S.len) a2 = Math.max(a, S.len) + ease * (1 - Math.exp(-(a2 - Math.max(a, S.len)) / ease));
    frameAt(S, a2);
    const nx = F[0] + F[2] * rt - F[3] * rn, ny = F[1] + F[3] * rt + F[2] * rn;
    const bend = Math.atan2(tx * F[3] - ty * F[2], tx * F[2] + ty * F[3]);
    const lean = vx * vx + vy * vy > 1e-24 ? -turnTo(tx, ty, vx, vy) * align * b * k : 0;
    E[0] = b; E[1] = nx - x; E[2] = ny - y; E[3] = bend + lean; E[4] = smooth(fadeLo, fadeHi, go); E[5] = U;
  }

  function loopAt(S, x, y, vx, vy, k, ph, t) {
    E[0] = 0;
    const dx = x - S.cx, dy = y - S.cy, r2 = dx * dx + dy * dy;
    if (r2 >= S.out * S.out) return;
    const r = Math.sqrt(r2), rho = r / S.R;
    const b = 1 - smooth(S.R, S.out, r);
    if (b <= 0) return;
    // whole turns per pass inside (3 at the heart, 2 inside half the rim, 1 to the rim); a short arc in the bank
    const turns = 1 + (1 - smooth(0.45, 0.55, rho)) + (1 - smooth(0.17, 0.23, rho));
    const inBank = smooth(0.94, 1.08, rho);
    const A = (TAU * turns * (1 - inBank) + Math.min(TAU, arc / Math.max(r, px)) * inBank) * b * k;
    const fade = smooth(fadeLo, fadeHi, 2 * r * Math.abs(Math.sin(A / 2)));
    // (whole turns share one phase: the disc turns as one; only recycled marks are staggered)
    const U = frac(t / tLoop + ph * fade), phi = S.sense * A * U, co = Math.cos(phi), si = Math.sin(phi);
    let lean = 0;
    if (r > 1e-9 && vx * vx + vy * vy > 1e-24) lean = -turnTo(-dy * S.sense, dx * S.sense, vx, vy) * align * b * k * smooth(0, 6 * px, r);
    E[0] = b; E[1] = S.cx + dx * co - dy * si - x; E[2] = S.cy + dx * si + dy * co - y; E[3] = phi + lean; E[4] = fade; E[5] = U;
  }

  function applyField(out, seconds) {
    const path = out?.path;
    if (!path) return out;
    const t = frac((Number(seconds) || 0) / period) * period;
    const seen = out.now?.seen;
    const K = out.places ?? 3;
    if (!Number.isInteger(K) || K < 1) return out;
    const span = 2 * K;
    const rows = Math.min(n, Math.floor(path.length / span), Number.isFinite(out.n) ? out.n : n);
    const last = list.length - 1;
    // each stroke's clock and strength: a timed stroke counts from its start and eases in once
    // (by time since the start, not by the wrapped clock: no second ramp when the period wraps)
    for (let s = 0; s <= last; s++) {
      const begun = list[s].begun;
      if (begun === null) { clock[s] = t; gain[s] = 1; continue; }
      const elapsed = Math.max(0, (Number(seconds) || 0) - begun);
      clock[s] = elapsed % period; gain[s] = smooth(0, 1.6, elapsed);
    }
    // the place that IS the mark: the middle one by default; a frame whose physical particle is its
    // head (out.gestureAnchor = K - 1, e.g. the galaxy) is sampled and turned about that, so a mark's
    // motion and fades never depend on how long or curved its painted tail is
    const named = out.gestureAnchor;
    const ao = 2 * (Number.isInteger(named) && named >= 0 && named < K ? named : (K - 1) >> 1);
    for (let j = 0; j < rows; j++) {
      const k = hold[j];
      if (!(k > 0)) continue;
      const o = span * j, x = path[o + ao], y = path[o + ao + 1];
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      // (the styled tangent only leans the brush about its anchor: never where or whether it is seen)
      const vx = path[o + span - 2] - path[o], vy = path[o + span - 1] - path[o + 1];
      let sx = 0, sy = 0, turn = 0, vis = 1, room = 1;
      for (let s = last; s >= 0 && room > 0.01; s--) {
        const S = list[s], g = gain[s];
        if (!(g > 0)) continue;
        if (x < S.x0 || x > S.x1 || y < S.y0 || y > S.y1) continue;
        if (S.loop) loopAt(S, x, y, vx, vy, k, phase[j], clock[s]);
        else openAt(S, x, y, vx, vy, k, phase[j], clock[s]);
        if (!(E[0] > 0)) continue;
        const rg = room * g; // (g is exactly 1 for an untimed stroke)
        sx += rg * E[1]; sy += rg * E[2]; turn += rg * E[3];
        // fade fully on any contributing recycle: diluting by room left visible pops where strokes cross
        vis = Math.min(vis, 1 - E[4] * g * (1 - win(E[5])));
        room *= 1 - E[0] * g;
      }
      if (room === 1) continue;
      const co = Math.cos(turn), si = Math.sin(turn);
      for (let q = 0; q < K; q++) {
        const ox = path[o + 2 * q] - x, oy = path[o + 2 * q + 1] - y;
        path[o + 2 * q] = x + sx + co * ox - si * oy;
        path[o + 2 * q + 1] = y + sy + si * ox + co * oy;
      }
      if (seen && vis < 1) seen[j] *= vis;
    }
    return out;
  }
  return Object.assign(applyField, { strokes: list.length });
}
