/* ============================================================
   CURRENTS: the living painting's swirling oil currents (the default artwork motion).

   currents(P, hw, hh) -> apply(out, seconds)

   P     interpret.js's per-mark plan (read only, never mutated): x, y (rest, page units, centred,
         y down), ux, uy, half, kind, part, seed, lit, seen, size.
   out   interpret's frame { n, now, path, long, places: 3 }, freshly filled each frame. apply()
         only rewrites rows 0 .. P.length - 1, and only the rows it owns (below); depth (now.z)
         is never touched. Recomputes `long` for every row it moves.
   seconds  0 .. 60, one seamless loop: every motion turns a whole number of times per 60 s.

   Design pixels: a 960 x 720 composition, px = hw / 480 page units.

   What moves (everything else is left exactly as interpret painted it):
     clouds      every mark drifts RIGHT together (one wrap domain a little wider than the frame,
                 crossed once per 60 s; each mark wraps offscreen on its own), churning on 4-7 px
                 curling orbits phased around its cotton clump's centre; curved, angled strokes.
     sky_base    three art-directed spiral eddies (left sky, upper right, right edge): rings of
                 marks circulate (galaxy: inner turns 3x, middle 2x, outer 1x per loop) as curved
                 strokes laid along their circle; trailing spiral arms of lighter turquoise value
                 (the marks brighten as they pass through them). Each eddy's ring radius is clipped
                 to where the sky paint is solid and inside the frame, so no void ever rotates in.
                 The rest of the sky travels one way in calm currents (bending tangent around the
                 eddies), each mark recycling unseen on its own phase.
     tree        leaves (not trunk/crown): small 3-8 px orbits about shared cluster centres, added
                 on top of the tree's own choreography; a detaching leaf's eddy relaxes as it goes.
     far/near/foreground  water-like orbits under two travelling waves moving right (a few px),
                 added on top of the grass pose.
     cloak       paint circulating in two disjoint eddies placed from the cloak's own bounds: rings
                 whose whole circle lies on the cloth circulate as curved tangent dabs, except a
                 fixed ~30% that stay put; the rest churn on 0.8-1.6 px orbits. Gold spiral
                 highlights trace the arms.
   Pure and deterministic: every coefficient is precomputed; apply() allocates nothing.
   ============================================================ */

export const LOOP = 60;
const TAU = Math.PI * 2;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const lerp = (a, b, t) => a + (b - a) * t;
const hash = (a, b, c = 0) => {
  let h = Math.imul(a | 0, 0x3c6ef372) ^ Math.imul(b | 0, 0x165667b1) ^ Math.imul(c | 0, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const wrap = (v, L) => v - Math.floor(v / L) * L;
const turnsPerLoop = period => TAU * Math.round(LOOP / period) / LOOP; // rad/s, whole turns per loop

// row modes
const NONE = 0, CLOUD = 1, SKY_RING = 2, SKY_CALM = 3, LEAF = 4, HILL = 5, CLOAK_RING = 6, CLOAK_LOCAL = 7;
const K = 8; // params per row

const TURQ = [122, 214, 216];
const GOLD = [255, 216, 120];

/** The art-directed sky eddies, in design px (960 x 720). s: +1 clockwise on screen (y down). */
export const SKY_EDDIES = Object.freeze([
  { X: 84, Y: 225, R: 95, s: -1, arms: 2 },
  { X: 824, Y: 106, R: 115, s: 1, arms: 3 },
  { X: 920, Y: 245, R: 58, s: -1, arms: 2 },
]);

export function currents(P, hw, hh) {
  const n = (P?.length || 0) | 0;
  const px = hw / 480;
  const dX = X => (X - 480) * px, dY = Y => (Y - 360) * px;
  const mode = new Uint8Array(n);
  const Q = new Float64Array(Math.max(1, n) * K);
  const EI = new Int8Array(n).fill(-1); // the eddy whose arms colour this row
  const RX = new Float64Array(n), RY = new Float64Array(n);
  for (let j = 0; j < n; j++) { RX[j] = P[j].x; RY[j] = P[j].y; }

  // ---- spiral arms: e = { x, y, R, s, arms, wind, om } ------------------------------------
  let LANE = 0;
  const arm = (e, x, y, T) => {
    const dx = x - e.x, dy = y - e.y, r = Math.sqrt(dx * dx + dy * dy) + 1e-9, R = e.R;
    const env = smooth(0.08 * R, 0.32 * R, r) * (1 - smooth(0.95 * R, 1.6 * R, r));
    if (env <= 0) { LANE = 0; return 0; }
    // trailing arms: phi = const + om T - wind ln(r / R) (outer parts lag the rotation)
    const phi = e.s * Math.atan2(dy, dx) - e.om * T + e.wind * Math.log(r / R);
    const c = 0.5 + 0.5 * Math.cos(e.arms * phi);
    LANE = env * (1 - c) * (1 - c);
    return env * c * c * c;
  };

  // ---- the sky --------------------------------------------------------------------------------
  const sky = SKY_EDDIES.map(e => ({
    x: dX(e.X), y: dY(e.Y), R: e.R * px, s: e.s, arms: e.arms, wind: 1.6, om: TAU / LOOP, reff: 0,
  }));
  const skyRows = [];
  for (let j = 0; j < n; j++) if (P[j].kind === 'sky_base') skyRows.push(j);
  if (skyRows.length) {
    // occupancy of the sky paint on a coarse grid, to clip each eddy's rotating disc to solid paint
    const CS = 14 * px, occ = new Set();
    const key = (ix, iy) => (ix + 2048) * 4096 + (iy + 2048);
    for (const j of skyRows) occ.add(key(Math.floor(RX[j] / CS), Math.floor(RY[j] / CS)));
    for (const e of sky) {
      const edge = Math.min(e.x + hw, hw - e.x, e.y + hh, hh - e.y) - 2 * px;
      const BAND = 10 * px, bands = Math.ceil(e.R / BAND);
      const tot = new Float64Array(bands), hit = new Float64Array(bands);
      const i0 = Math.floor((e.x - e.R) / CS), i1 = Math.floor((e.x + e.R) / CS);
      const k0 = Math.floor((e.y - e.R) / CS), k1 = Math.floor((e.y + e.R) / CS);
      for (let ix = i0; ix <= i1; ix++) for (let iy = k0; iy <= k1; iy++) {
        const d = Math.hypot((ix + 0.5) * CS - e.x, (iy + 0.5) * CS - e.y), b = Math.floor(d / BAND);
        if (b >= bands) continue;
        tot[b]++; if (occ.has(key(ix, iy))) hit[b]++;
      }
      let reff = 0;
      for (let b = 0; b < bands; b++) { if (tot[b] && hit[b] / tot[b] < 0.8) break; reff = Math.min(e.R, (b + 1) * BAND); }
      e.reff = Math.max(0, Math.min(reff, edge));
      if (e.reff < 18 * px) e.reff = 0;
    }
    for (const j of skyRows) {
      const m = P[j], o = j * K, x = RX[j], y = RY[j], h1 = hash(j, 11, 1), h2 = hash(j, 11, 2);
      // the eddy this mark belongs to (smallest normalised distance)
      let best = -1, bn = Infinity;
      for (let e = 0; e < sky.length; e++) {
        const d = Math.hypot(x - sky[e].x, y - sky[e].y) / sky[e].R;
        if (d < bn) { bn = d; best = e; }
      }
      const E = sky[best], r = Math.hypot(x - E.x, y - E.y);
      if (bn < 1.6) EI[j] = best;
      if (E.reff && r < E.reff) {
        // a ring of the galaxy: inner turns 3x per loop (20 s), middle 2x (30 s), outer once
        const rr = r / E.reff + (h1 - 0.5) * 0.1;
        const k = rr < 0.38 ? 3 : rr < 0.7 ? 2 : 1;
        mode[j] = SKY_RING;
        Q[o] = E.x; Q[o + 1] = E.y; Q[o + 2] = Math.max(r, 2 * px); Q[o + 3] = Math.atan2(y - E.y, x - E.x);
        Q[o + 4] = (E.s * TAU * k) / LOOP; Q[o + 5] = m.half * (1.55 + 0.3 * h2);
        continue;
      }
      // a calm current: rightward, bending tangent around a nearby eddy
      let ux = m.ux, uy = m.uy;
      if (ux < 0) { ux = -ux; uy = -uy; }
      let dx = 0.55 + 0.45 * ux, dy = 0.55 * 0.18 * Math.sin((TAU * (y / px)) / 300 + 0.7) + 0.45 * uy;
      let l = Math.hypot(dx, dy) || 1; dx /= l; dy /= l;
      const w = bn < 1.7 ? 1 - smooth(0.9, 1.7, bn) : 0;
      if (w > 0 && r > 1e-9) {
        const tx = (-E.s * (y - E.y)) / r, ty = (E.s * (x - E.x)) / r;
        dx = lerp(dx, tx, w); dy = lerp(dy, ty, w);
        l = Math.hypot(dx, dy) || 1; dx /= l; dy /= l;
      }
      const edgeK = smooth(0, 30 * px, Math.min(x + hw, hw - x)) * smooth(0, 30 * px, Math.min(y + hh, hh - y));
      mode[j] = SKY_CALM;
      Q[o] = x; Q[o + 1] = y; Q[o + 2] = dx; Q[o + 3] = dy; Q[o + 4] = m.half * (1.1 + 0.4 * w);
      Q[o + 5] = (24 + 16 * w) * px * edgeK; Q[o + 6] = h1; Q[o + 7] = (h2 - 0.5) * 0.3;
    }
  }

  // ---- clouds: one rightward drift, churning clumps ------------------------------------------
  let cloudMargin = 30 * px;
  {
    const CELL = 70 * px, clumps = new Map();
    const rows = [];
    for (let j = 0; j < n; j++) {
      const m = P[j];
      if (m.kind !== 'clouds') continue;
      rows.push(j);
      cloudMargin = Math.max(cloudMargin, m.half * 1.3 + 8 * px + (m.size || 0) / 130 + 6 * px);
      const k = `${Math.floor(RX[j] / CELL)},${Math.floor(RY[j] / CELL)}`;
      let c = clumps.get(k);
      if (!c) clumps.set(k, (c = { x: 0, y: 0, n: 0, id: clumps.size }));
      c.x += RX[j]; c.y += RY[j]; c.n++;
    }
    for (const j of rows) {
      const m = P[j], o = j * K, c = clumps.get(`${Math.floor(RX[j] / CELL)},${Math.floor(RY[j] / CELL)}`);
      const cx = c.x / c.n, cy = c.y / c.n, hc = hash(c.id, 21, 1), hj = hash(j, 21, 2);
      let ux = m.ux, uy = m.uy;
      if (ux < 0) { ux = -ux; uy = -uy; }
      const th = Math.hypot(RX[j] - cx, RY[j] - cy) > 1e-9 ? Math.atan2(RY[j] - cy, RX[j] - cx) : hj * TAU;
      const sc = hc < 0.5 ? -1 : 1;
      mode[j] = CLOUD;
      Q[o] = RX[j]; Q[o + 1] = RY[j]; Q[o + 2] = ux; Q[o + 3] = uy; Q[o + 4] = m.half * 1.15;
      Q[o + 5] = (4 + 3 * hj) * px; Q[o + 6] = sc * turnsPerLoop([10, 12, 15, 20][(hc * 4) | 0]);
      Q[o + 7] = th + hc * TAU;
    }
  }
  const cxMin = -hw - cloudMargin, cL = 2 * hw + 2 * cloudMargin, cV = cL / LOOP;

  // ---- tree leaves: small cluster eddies --------------------------------------------------------
  {
    const CELL = 24 * px, cl = new Map(), rows = [];
    const keyOf = j => `${P[j].part}|${Math.floor(RX[j] / CELL)},${Math.floor(RY[j] / CELL)}`;
    for (let j = 0; j < n; j++) {
      const m = P[j];
      if (m.kind !== 'tree' || m.part === 'trunk' || m.part === 'crown') continue;
      rows.push(j);
      const k = keyOf(j);
      let c = cl.get(k);
      if (!c) cl.set(k, (c = { x: 0, y: 0, n: 0, id: cl.size }));
      c.x += RX[j]; c.y += RY[j]; c.n++;
    }
    for (const j of rows) {
      const m = P[j], o = j * K, c = cl.get(keyOf(j));
      const cx = c.x / c.n, cy = c.y / c.n, d = Math.hypot(RX[j] - cx, RY[j] - cy);
      const hc = hash(c.id, 31, 1), hj = hash(j, 31, 2);
      const th = d > 1e-9 ? Math.atan2(RY[j] - cy, RX[j] - cx) : hj * TAU;
      mode[j] = LEAF;
      Q[o] = Math.min(8, 3 + 4 * clamp(d / (14 * px), 0, 1) + hj) * px; // 3-8 px orbit
      Q[o + 1] = (hc < 0.5 ? -1 : 1) * turnsPerLoop([10, 12, 15, 20][(hc * 4) | 0]);
      Q[o + 2] = th + hc * TAU;
      Q[o + 3] = m.lit && m.seed > 0.55 ? 1 : 0; // could be the group's detaching leaf
    }
  }

  // ---- hills: water-like orbits under two waves travelling right ------------------------------
  const HILL_AMP = { far: 2.2, near: 3, foreground: 3.4 };
  const k1x = TAU / (320 * px), k1y = TAU / (900 * px), k2x = TAU / (190 * px), k2y = TAU / (600 * px);
  const w1 = turnsPerLoop(10), w2 = turnsPerLoop(15);
  for (let j = 0; j < n; j++) {
    const a = HILL_AMP[P[j].kind];
    if (!a) continue;
    const o = j * K, X = RX[j] / px, Y = RY[j] / px;
    mode[j] = HILL;
    Q[o] = a * px * (0.65 + 0.35 * Math.sin(TAU * (X / 410 + Y / 230) + 1.3)); // the current varies
    Q[o + 1] = P[j].kind === 'far' ? 0.1 : 0; // far strokes tilt with their orbit
    Q[o + 2] = k1x * RX[j] + k1y * RY[j];
    Q[o + 3] = k2x * RX[j] - k2y * RY[j] + 1.9;
  }

  // ---- the cloak: paint circulating within its own shape ---------------------------------------
  const cloakE = [];
  {
    const rows = [];
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let j = 0; j < n; j++) {
      if (P[j].kind !== 'character' || P[j].part !== 'cloak') continue;
      rows.push(j);
      x0 = Math.min(x0, RX[j]); x1 = Math.max(x1, RX[j]); y0 = Math.min(y0, RY[j]); y1 = Math.max(y1, RY[j]);
    }
    if (rows.length >= 8) {
      const bw = Math.max(1e-6, x1 - x0), bh = Math.max(1e-6, y1 - y0);
      // reference cloak x 128..215, y 456..573: eddies at ~(178, 519) and ~(204, 493). Two
      // independent, disjoint discs with a safety gap (radii scaled down together by the actual
      // centre distance), so no ring ever sweeps through the other's paint and the cloth stays whole.
      const c1x = x0 + 0.57 * bw, c1y = y0 + 0.535 * bh, c2x = x0 + 0.878 * bw, c2y = y0 + 0.32 * bh;
      let R1 = 0.26 * bw, R2 = 0.13 * bw;
      const cd = Math.hypot(c2x - c1x, c2y - c1y), room = Math.max(0, cd - 4 * px);
      if (R1 + R2 > room) { const k = room / (R1 + R2); R1 *= k; R2 *= k; }
      cloakE.push({ x: c1x, y: c1y, R: R1, s: 1, arms: 2, wind: 1.2, om: (2 * TAU) / LOOP });
      cloakE.push({ x: c2x, y: c2y, R: R2, s: -1, arms: 2, wind: 1.2, om: (2 * TAU) / LOOP });
      const CS = clamp(1.5 * Math.sqrt((bw * bh) / rows.length), 2.5 * px, 7 * px);
      const occ = new Set(), key = (ix, iy) => (ix + 2048) * 4096 + (iy + 2048);
      for (const j of rows) occ.add(key(Math.floor(RX[j] / CS), Math.floor(RY[j] / CS)));
      const onCloth = (x, y) => {
        const ix = Math.floor(x / CS), iy = Math.floor(y / CS);
        for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) if (occ.has(key(ix + a, iy + b))) return true;
        return false;
      };
      const circleOn = (cx, cy, r) => {
        for (let q = 0; q < 24; q++) if (!onCloth(cx + r * Math.cos((q / 24) * TAU), cy + r * Math.sin((q / 24) * TAU))) return false;
        return true;
      };
      const CELL = 14 * px, cl = new Map();
      const cellOf = j => `${Math.floor(RX[j] / CELL)},${Math.floor(RY[j] / CELL)}`;
      for (const j of rows) {
        const k = cellOf(j);
        let c = cl.get(k);
        if (!c) cl.set(k, (c = { x: 0, y: 0, n: 0, id: cl.size }));
        c.x += RX[j]; c.y += RY[j]; c.n++;
      }
      for (const j of rows) {
        const m = P[j], o = j * K, x = RX[j], y = RY[j], hj = hash(j, 41, 1);
        let best = 0, bn = Infinity;
        for (let e = 0; e < cloakE.length; e++) {
          const d = Math.hypot(x - cloakE[e].x, y - cloakE[e].y) / cloakE[e].R;
          if (d < bn) { bn = d; best = e; }
        }
        EI[j] = best;
        const E = cloakE[best], r = Math.hypot(x - E.x, y - E.y);
        // ~30% of every disc's marks stay on local churn (deterministic) to hold the fabric together
        const anchor = hash(j, 43, 1) < 0.3;
        if (!anchor && bn < 1 && r > 2 * px && circleOn(E.x, E.y, r)) {
          const rr = bn + (hj - 0.5) * 0.1, k = rr < 0.4 ? 6 : rr < 0.75 ? 5 : 4;
          mode[j] = CLOAK_RING;
          Q[o] = E.x; Q[o + 1] = E.y; Q[o + 2] = r; Q[o + 3] = Math.atan2(y - E.y, x - E.x);
          Q[o + 4] = (E.s * TAU * k) / LOOP; Q[o + 5] = m.half * 1.5;
          continue;
        }
        const c = cl.get(cellOf(j)), cx = c.x / c.n, cy = c.y / c.n, hc = hash(c.id, 41, 2);
        const th = Math.hypot(x - cx, y - cy) > 1e-9 ? Math.atan2(y - cy, x - cx) : hj * TAU;
        mode[j] = CLOAK_LOCAL;
        Q[o] = (0.8 + 0.8 * hj) * px; // 0.8-1.6 px
        Q[o + 1] = (hc < 0.5 ? -1 : 1) * turnsPerLoop([10, 12, 15][(hc * 3) | 0]);
        Q[o + 2] = th + hc * TAU;
        Q[o + 3] = 0.3;
      }
    }
  }

  // ---- per frame ---------------------------------------------------------------------------------
  function apply(out, seconds) {
    if (!out || !n) return out;
    const T = wrap(Number(seconds) || 0, LOOP);
    const { path, long, now } = out;
    const R = now.r, G = now.g, B = now.b;
    const rows = Math.min(n, out.n | 0);
    for (let j = 0; j < rows; j++) {
      const md = mode[j];
      if (md === NONE) continue;
      const o = j * K, p = j * 6;
      switch (md) {
        case CLOUD: {
          const psi = Q[o + 6] * T + Q[o + 7], rho = Q[o + 5], cs = Math.cos(psi), sn = Math.sin(psi);
          const x = cxMin + wrap(Q[o] - cxMin + cV * T, cL) + rho * cs, y = Q[o + 1] + 0.8 * rho * sn;
          const al = 0.28 * Math.sin(psi + 0.9), ca = Math.cos(al), sa = Math.sin(al);
          const dx = Q[o + 2] * ca - Q[o + 3] * sa, dy = Q[o + 2] * sa + Q[o + 3] * ca;
          const h = Q[o + 4], bend = 0.22 * h * cs * (Q[o + 6] < 0 ? -1 : 1);
          stroke(path, p, x, y, dx, dy, h, bend);
          break;
        }
        case SKY_RING: {
          const cx = Q[o], cy = Q[o + 1], r = Q[o + 2], th = Q[o + 3] + Q[o + 4] * T;
          const mx = cx + r * Math.cos(th), my = cy + r * Math.sin(th);
          const e = sky[EI[j]] || null, a = e ? arm(e, mx, my, T) : 0, lane = e ? LANE : 0;
          const D = Math.min(0.8, (Q[o + 5] * (1 + 0.6 * a)) / r) * (Q[o + 4] < 0 ? -1 : 1);
          path[p] = cx + r * Math.cos(th - D); path[p + 1] = cy + r * Math.sin(th - D);
          path[p + 2] = mx; path[p + 3] = my;
          path[p + 4] = cx + r * Math.cos(th + D); path[p + 5] = cy + r * Math.sin(th + D);
          tint(R, G, B, j, TURQ, 0.75 * a, 0.14 * lane, 1.18);
          break;
        }
        case SKY_CALM: {
          const u = wrap(T / 15 + Q[o + 6], 1), s = (u - 0.5) * Q[o + 5];
          const x = Q[o] + Q[o + 2] * s, y = Q[o + 1] + Q[o + 3] * s;
          stroke(path, p, x, y, Q[o + 2], Q[o + 3], Q[o + 4], Q[o + 7] * Q[o + 4]);
          now.seen[j] *= smooth(0, 0.1, u) * (1 - smooth(0.9, 1, u));
          if (EI[j] >= 0) {
            const a = arm(sky[EI[j]], x, y, T);
            tint(R, G, B, j, TURQ, 0.6 * a, 0.1 * LANE, 1.15);
          }
          break;
        }
        case LEAF: {
          const psi = Q[o + 2] + Q[o + 1] * T, p0 = Q[o + 2], rho = Q[o];
          let k = 1;
          if (Q[o + 3]) { const s0 = P[j].seen; if (s0 > 0) k = clamp(now.seen[j] / s0, 0, 1); }
          shift(path, p, k * rho * (Math.cos(psi) - Math.cos(p0)), k * rho * (Math.sin(psi) - Math.sin(p0)), k * 0.22 * (Math.sin(psi) - Math.sin(p0)));
          break;
        }
        case HILL: {
          const f1 = Q[o + 2] - w1 * T, f2 = Q[o + 3] - w2 * T, A = Q[o];
          const s1 = Math.sin(f1), c1 = Math.cos(f1), s2 = Math.sin(f2), c2 = Math.cos(f2);
          // y down: the top of each orbit moves forward (right), like water under a passing wave
          shift(path, p, A * (c1 + 0.6 * c2), -0.55 * A * (s1 + 0.6 * s2), Q[o + 1] * s1);
          break;
        }
        case CLOAK_RING: {
          // carried by whatever the figure does (its lean), circulating within the cloth
          const ox = path[p + 2] - RX[j], oy = path[p + 3] - RY[j];
          const cx = Q[o] + ox, cy = Q[o + 1] + oy, r = Q[o + 2], th = Q[o + 3] + Q[o + 4] * T;
          const mx = cx + r * Math.cos(th), my = cy + r * Math.sin(th);
          const e = cloakE[EI[j]], a = arm(e, mx - ox, my - oy, T), lane = LANE;
          const D = Math.min(0.9, (Q[o + 5] * (1 + 0.4 * a)) / r) * (Q[o + 4] < 0 ? -1 : 1);
          path[p] = cx + r * Math.cos(th - D); path[p + 1] = cy + r * Math.sin(th - D);
          path[p + 2] = mx; path[p + 3] = my;
          path[p + 4] = cx + r * Math.cos(th + D); path[p + 5] = cy + r * Math.sin(th + D);
          tint(R, G, B, j, GOLD, 0.8 * a, 0.16 * lane, 1.1);
          break;
        }
        case CLOAK_LOCAL: {
          const psi = Q[o + 2] + Q[o + 1] * T, p0 = Q[o + 2], rho = Q[o];
          shift(path, p, rho * (Math.cos(psi) - Math.cos(p0)), rho * (Math.sin(psi) - Math.sin(p0)), Q[o + 3] * (Math.sin(psi) - Math.sin(p0)));
          const e = cloakE[EI[j]];
          if (e) { const a = arm(e, RX[j], RY[j], T); tint(R, G, B, j, GOLD, 0.7 * a, 0.14 * LANE, 1.1); }
          break;
        }
        default:
          continue;
      }
      long[j] = Math.hypot(path[p + 2] - path[p], path[p + 3] - path[p + 1]) + Math.hypot(path[p + 4] - path[p + 2], path[p + 5] - path[p + 3]);
    }
    return out;
  }
  // for tests and tooling: what each row does (read only by convention)
  apply.modes = mode;
  apply.eddies = { sky, cloak: cloakE };
  apply.cloud = { min: cxMin, width: cL, speed: cV };
  return apply;
}

// a slightly bowed stroke centred at (x, y) along unit (dx, dy): tail, centre, dot
function stroke(path, p, x, y, dx, dy, h, bend) {
  const nx = -dy * bend, ny = dx * bend;
  path[p] = x - dx * h + nx; path[p + 1] = y - dy * h + ny;
  path[p + 2] = x; path[p + 3] = y;
  path[p + 4] = x + dx * h + nx; path[p + 5] = y + dy * h + ny;
}

// move a row's three places by (dx, dy), turning the stroke by `al` about its centre
function shift(path, p, dx, dy, al) {
  const mx = path[p + 2], my = path[p + 3];
  if (al) {
    const c = Math.cos(al), s = Math.sin(al);
    for (let k = 0; k <= 4; k += 4) {
      const ax = path[p + k] - mx, ay = path[p + k + 1] - my;
      path[p + k] = mx + ax * c - ay * s; path[p + k + 1] = my + ax * s + ay * c;
    }
  }
  for (let k = 0; k < 6; k += 2) { path[p + k] += dx; path[p + k + 1] += dy; }
}

// lighten toward a hue inside an arm (by a), deepen a little in the lanes between arms
function tint(R, G, B, j, hue, a, lane, lift) {
  if (!(a > 0) && !(lane > 0)) return;
  const d = 1 - lane, r = R[j], g = G[j], b = B[j];
  R[j] = clamp(lerp(r, Math.min(255, lerp(r, hue[0], 0.55) * lift), a) * d, 0, 255);
  G[j] = clamp(lerp(g, Math.min(255, lerp(g, hue[1], 0.55) * lift), a) * d, 0, 255);
  B[j] = clamp(lerp(b, Math.min(255, lerp(b, hue[2], 0.55) * lift), a) * d, 0, 255);
}
