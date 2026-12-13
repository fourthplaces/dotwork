/* ============================================================
   THE GALAXY: the Gull story's painted pinwheel, alone on an ink night ground (#080e1a).

   galaxy(arrows, { moving = true, seed = 71 }) -> { duration: 24, n, frame(seconds) }
   arrows: the two arrows of the-gull.json entities.galaxy.forms.galaxy_galaxy (centred, isotropic
   path units, inner radius ~.05 to outer .325; speed < 0 travels inward; run, reach).
   frame(t) -> { n, now: { here, seen, size, z, r, g, b }, places: 3, path, long, gestureAnchor: 2 }
   as interpret.js: path rows are tail, mid, head; page 2.4 x 1.8 centred, y down (one 960-px design
   pixel = .0025). The head (sample 2) is the physical particle: gestureAnchor tells gestureField to
   sample, carry and turn each mark about it, so finger currents never depend on trail length.
   painter size = raw px diameter / 3.08. Arrays are made once and reused.

   Each arm is the real drawn line (drawnLine) through its own points, carried smoothly on into the
   nucleus. Paint travels inward along it in finite staggered runs (life 24/k s, integer k), fading
   in and out so a recirculation never pops: everything is a function of t mod 24, an exact loop.
   Families (row order, far first within each): stars, the far sister, inter-arm dust, inky lane
   deposits, drifting fragments, broken arm ribbons / dabs / flecks, the orbital amber heart.
   moving = false locks the camera (the paint still flows); otherwise the disc gently rocks in
   inclination and trucks, and the projected positions reveal its depth.
   galaxy(arrows, { tilt }) (degrees, finite, clamped to [0, 80]) keeps every mark, colour and
   timing but lays the main disc flat on a fixed plane inclined by tilt (roll -0.22 rad, centre
   486,336) with mild perspective: depth d = -Y*sin(tilt) (lower half nearer), x and y about the
   centre and the main rows' sizes scale by 1/(1 + .34 d). The camera is then locked unless
   moving: true. Stars and the sister are unchanged.
   galaxy(arrows, { trailScale }) (finite, clamped to [.05, 6], default 1) changes only the spatial
   length of the arm and orbital trails: heads, timing, colours, visibility, camera, densities and the
   RNG stream are untouched. Arm tails (m.tl, along the real drawn line) scale by it; core arcs (dth)
   scale by it but stay <= .52 rad. Above 1, a stable 40% of marks (id % 5 < 2) take .32x it instead,
   so distinct short particles stay among the long strokes.
   galaxy(arrows, { gravity: true }) (default false) is a gravity-guided look, not a simulation. No
   extra RNG; stars, the sister, colours, orbital heart rates and tail lengths are as above.
   - Thickness: with tilt, the main disc's m.h is rotated with the plane (same sense: lower half
     nearer), so it shows in position, depth and perspective.
   - Current: the main arm runs move at v(r) ~ (r^2 + .05^2)^(-1/4), 1 at r = .16, clamped to
     [.7, 1.5] (path units). One 256-step time-of-flight table per arm; each run is timed from its own
     start along the drawn line and takes the same phase of the same 24 s loop, so only the distance
     covered changes. Approximations: r is the arm centreline's (not the mark's side offset or
     height), the table is piecewise linear, and past either end of the line the end speed holds.
   - Frames carry keys (Float32Array, [0, 1], from the mark id) for makeFilament.
   ============================================================ */
import { drawnLine } from '../../src/drawn-line.js';

const T = 24, TAU = Math.PI * 2, PX = 0.0025, DIAM = 3.08;
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const k = clamp((x - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
const frac = (v) => v - Math.floor(v);
const hash = (a, b) => {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul(b | 0, 0x165667b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b); h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const rng = (seed) => { let s = seed >>> 0 || 1; return () => { s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; };
const hex = (s) => { const n = parseInt(s.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };
const C = {
  blue: hex('#2f5fd0'), deep: hex('#1d3a8c'), cyan: hex('#5ccfe0'), ice: hex('#a4e4e6'),
  gold: hex('#d2a44a'), antique: hex('#a9823c'), cream: hex('#f1e3bf'), amber: hex('#e59c44'),
  ivory: hex('#fbe8c8'), lane: hex('#060b16'), dust: hex('#1b3156'), teal: hex('#3f8c8e'), mgold: hex('#9c8a5a'),
};
const mix = (a, b, k, o) => { o[0] = a[0] + (b[0] - a[0]) * k; o[1] = a[1] + (b[1] - a[1]) * k; o[2] = a[2] + (b[2] - a[2]) * k; return o; };

// carry an arm's first points smoothly on into the nucleus (same turning, shrinking radius)
function intoHeart(path) {
  const [x0, y0] = path[0], [x1, y1] = path[1], r0 = Math.hypot(x0, y0), a0 = Math.atan2(y0, x0);
  let da = a0 - Math.atan2(y1, x1); da = Math.atan2(Math.sin(da), Math.cos(da));
  const pre = [];
  for (let k = 6; k >= 1; k--) { const r = r0 * 0.8 ** k, a = a0 + da * 0.95 * k; pre.push([r * Math.cos(a), r * Math.sin(a)]); }
  return pre.concat(path.map((p) => [p[0], p[1]]));
}

// gravity: the softened central potential's flow rate at radius r (path units), 1 at r = .16
const SOFT2 = 0.05 ** 2, REF2 = 0.16 ** 2 + SOFT2, STEPS = 256;
const speedAt = (r) => clamp((REF2 / (r * r + SOFT2)) ** 0.25, 0.7, 1.5);

// time of flight along one arm: tau[i] is the time (in path shares at speed 1) to reach u = i / STEPS
function flightOf(line) {
  const w = [0, 0, 0, 0], tau = new Float64Array(STEPS + 1);
  const v = (u) => { line.where(u, w); return speedAt(Math.hypot(w[0], w[1])); };
  for (let i = 1; i <= STEPS; i++) tau[i] = tau[i - 1] + 1 / STEPS / v((i - 0.5) / STEPS);
  const v0 = v(0), v1 = v(1), end = tau[STEPS];
  return {
    timeAt(u) {
      if (u <= 0) return u / v0;
      if (u >= 1) return end + (u - 1) / v1;
      const f = u * STEPS, i = Math.floor(f);
      return tau[i] + (tau[i + 1] - tau[i]) * (f - i);
    },
    shareAt(time) {
      if (time <= 0) return time * v0;
      if (time >= end) return 1 + (time - end) * v1;
      let lo = 0, hi = STEPS;
      while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (tau[mid] <= time) lo = mid; else hi = mid; }
      return (lo + (time - tau[lo]) / (tau[hi] - tau[lo])) / STEPS;
    },
  };
}

// a disc placed on the page: centre (design px), scale, in-plane turn, inclination, screen slope
const disc = (X, Y, S, phi, incl, beta) => ({ cx: (X - 480) * PX, cy: (Y - 360) * PX, S, cp: Math.cos(phi), sp: Math.sin(phi), i0: incl, ci: 0, si: 0, cb: Math.cos(beta), sb: Math.sin(beta) });

export function galaxy(arrows, { moving, seed = 71, tilt, trailScale, flecks = false, gravity = false } = {}) {
  if (!Array.isArray(arrows) || arrows.length < 1) throw new Error('galaxy: needs the arm arrows');
  const R = rng(seed), gauss = () => (R() + R() + R() + R() - 2) * 1.22, pick = (a) => a[Math.floor(R() * a.length)];
  // tilt (degrees, finite, clamped to [0, 80]): the same disc on a fixed inclined plane, flat, with
  // mild perspective (lower half nearer); camera locked unless moving is set. Otherwise the original.
  const TS = typeof trailScale === 'number' && Number.isFinite(trailScale) ? clamp(trailScale, 0.05, 6) : 1;
  const tsOf = flecks === true // stable: by mark id, no RNG
    ? (mid) => (mid % 10 < 6 ? 0.16 : mid % 10 < 8 ? 0.8 : TS) // flecks: 60% dots, 20% short, 20% long
    : (mid) => (TS > 1 && mid % 5 < 2 ? TS * 0.32 : TS);
  const tilted = typeof tilt === 'number' && Number.isFinite(tilt);
  const pull = gravity === true;
  const move = moving === undefined ? !tilted : !!moving;
  const MAIN = tilted ? disc(486, 336, 3.15, 0.66, (clamp(tilt, 0, 80) * Math.PI) / 180, -0.22) : disc(508, 368, 3.15, 0.66, Math.acos(0.69), -0.12);
  const SIS = disc(110, 100, 0.3, 2.2, 1.05, 0.45);
  const W = [0, 0, 0, 0], P = [0, 0, 0, 1], Q = [0, 0, 0, 1], col = [0, 0, 0];
  let truck = 0;
  const proj = (tf, x, y, h, o) => {
    const X0 = (x * tf.cp - y * tf.sp) * tf.S, Y0 = (x * tf.sp + y * tf.cp) * tf.S;
    if (tilted && tf === MAIN) { // flat plane; positive d is farther, the lower half comes nearer
      // (gravity: the disc has thickness, turned with the plane; otherwise height 0)
      const Zt = pull ? h * tf.S : 0;
      const d = -Y0 * tf.si - Zt * tf.ci, s = 1 / Math.max(0.2, 1 + 0.34 * d), X = (X0 + truck * d) * s, Ys = (Y0 * tf.ci - Zt * tf.si) * s;
      o[0] = tf.cx + X * tf.cb - Ys * tf.sb; o[1] = tf.cy + X * tf.sb + Ys * tf.cb; o[2] = d; o[3] = s; return o;
    }
    const Z0 = h * tf.S;
    const Ys = Y0 * tf.ci - Z0 * tf.si, d = Y0 * tf.si + Z0 * tf.ci, X = X0 + truck * d;
    o[0] = tf.cx + X * tf.cb - Ys * tf.sb; o[1] = tf.cy + X * tf.sb + Ys * tf.cb; o[2] = d; o[3] = 1; return o;
  };
  const camera = (t) => {
    const dI = move ? 0.075 * Math.sin((TAU * t) / T) : 0;
    truck = move ?0.06 * Math.sin((TAU * t) / T + 1.1) : 0;
    for (const tf of [MAIN, SIS]) { tf.ci = Math.cos(tf.i0 + dI); tf.si = Math.sin(tf.i0 + dI); }
  };
  camera(0);

  const arms = arrows.map((ar, a) => {
    const line = drawnLine(intoHeart(ar.path)), dir = Number(ar.speed) > 0 ? 1 : -1;
    line.where(0.6, W); // which side is the inner edge
    const inner = W[0] * W[2] + W[1] * W[3] > 0 ? -1 : 1;
    return { a, line, dir, inner, flight: pull ? flightOf(line) : null, rate: Math.abs(Number(ar.speed) || 0.0217) / line.length, run: Number(ar.run) || 0.33, reach: Number(ar.reach) || 0.075 };
  });

  const marks = [];
  let id = 0;
  // a mark travelling along an arm: off / eddy in path units, sizes and tails in design px
  const flow = (tf, arm, layer, fam, o) => {
    const k = pick([2, 3, 3, 4]), u0 = 0.05 + R() * (arm.dir < 0 ? 1 : 0.85);
    const du = Math.min(arm.run, arm.rate * (T / k) * (0.7 + 0.6 * R()) * (1.35 - 0.5 * u0));
    const m = { kind: 0, id: id++, tf, arm, layer, fam, k, u0, du, ph: R(), off: 0, eA: 0, eM: 1 + Math.floor(R() * 3), eP: R() * TAU, h: gauss() * 0.012, gph: R() * TAU, gate: false, r1: R(), col: null, ...o };
    m.tl = ((m.tlPx * PX) / (tf.S * arm.line.length)) * tsOf(m.id); m.size = m.px / DIAM;
    marks.push(m); return m;
  };
  for (const arm of arms) {
    const Rc = arm.reach, rib = Array.from({ length: 7 }, () => ({ o: (R() - 0.5) * 1.7, g: R() * TAU }));
    for (let i = 0; i < 3360; i++) { const f = rib[i % 7]; flow(MAIN, arm, 5, 0, { off: (f.o + gauss() * 0.05) * Rc, gph: f.g, gate: true, px: 1.4 + 1.2 * R(), tlPx: 3 + 4 * R(), seen: 0.55 + 0.35 * R() }); }
    for (let i = 0; i < 1500; i++) flow(MAIN, arm, 5, 0, { off: gauss() * 0.55 * Rc, gate: true, px: 3 + 4 * R(), tlPx: 6 + 8 * R(), seen: 0.4 + 0.3 * R() });
    for (let i = 0; i < 1000; i++) flow(MAIN, arm, 5, 0, { off: gauss() * 0.8 * Rc, px: 1 + 0.8 * R(), tlPx: 1 + 2 * R(), seen: 0.5 + 0.5 * R() });
    for (let i = 0; i < 2700; i++) flow(MAIN, arm, 2, 1, { off: (R() * 2 - 1) * 2.6 * Rc, eA: 0.22 * Rc * R(), h: gauss() * 0.02, px: 1 + 2 * R(), tlPx: 2 + 4 * R(), seen: 0.12 + 0.18 * R(), col: pick([C.dust, C.dust, C.deep, C.teal, C.antique]) });
    for (let i = 0; i < 700; i++) flow(MAIN, arm, 3, 2, { off: arm.inner * (0.55 + gauss() * 0.12) * Rc, px: 5 + 6 * R(), tlPx: 8 + 8 * R(), seen: 0.45 + 0.25 * R(), col: C.lane });
    for (let i = 0; i < 450; i++) flow(MAIN, arm, 4, 0, { off: (R() < 0.5 ? -1 : 1) * (1.3 + 1.7 * R()) * Rc, eA: 0.25 * Rc, px: 2.5 + 3.5 * R(), tlPx: 4 + 8 * R(), seen: 0.25 + 0.25 * R() });
    for (let i = 0; i < 320; i++) flow(SIS, arm, 1, 3, { off: gauss() * 0.6 * Rc, px: 1 + 1.2 * R(), tlPx: 1 + 1.5 * R(), seen: 0.12 + 0.18 * R(), col: pick([C.ice, C.cream, C.cyan, C.gold]) });
  }
  const rot = -arms[0].dir; // the heart turns the way the arms carry paint in
  const core = (tf, layer, n, rMax, seen0) => {
    for (let i = 0; i < n; i++) {
      const r = 0.004 + rMax * R() ** 1.3, halo = R() < 0.1;
      marks.push({ kind: 1, id: id++, tf, layer, r, th: R() * TAU, m: r < 0.25 * rMax ? 3 : r < 0.55 * rMax ? 2 : 1, h: gauss() * 0.01 * (1 - r / (rMax + 0.004)),
        dth: 0.1 + 0.2 * R(), size: (halo ? 5 + 4 * R() : 1.2 + 1.8 * R()) / DIAM, r1: R(),
        seen: seen0 * (halo ? 0.22 : 0.45 + 0.4 * smooth(rMax, 0.15 * rMax, r)) * (tf === MAIN ? 0.72 * (1 - smooth(0.4 * rMax, 1.06 * rMax, r)) : 1) });
      const c = marks[marks.length - 1]; c.dthS = Math.min(0.52, c.dth * tsOf(c.id)); // trail arc only
    }
  };
  core(MAIN, 6, 2400, 0.07, 1); core(SIS, 1, 80, 0.07, 0.3);
  for (let i = 0; i < 1540; i++) {
    const bright = i < 40;
    marks.push({ kind: 2, id: id++, layer: 0, x: (R() * 2 - 1) * 1.2, y: (R() * 2 - 1) * 0.9, par: 0.05 + 0.15 * R(),
      size: (bright ? 3.5 + 2.5 * R() : 0.9 + 0.9 * R()) / DIAM, seen: bright ? 0.6 + 0.3 * R() : 0.12 + 0.33 * R(),
      tw: bright ? 0.35 : 0.15 * R(), twk: 1 + Math.floor(R() * 4), twp: R() * TAU, col: bright ? pick([C.ivory, C.ice, C.gold]) : pick([C.teal, C.teal, C.mgold, C.ice]) });
  }
  // static order: layer, then far first (depth at rest)
  for (const m of marks) m.zs = m.kind === 2 ? 1 : m.kind === 1 ? proj(m.tf, m.r * Math.cos(m.th), m.r * Math.sin(m.th), m.h, P)[2] : (place(m, m.u0, 0), P[2]);
  marks.sort((a, b) => a.layer - b.layer || b.zs - a.zs || a.id - b.id);

  const n = marks.length, places = 3;
  const now = {}; for (const k of ['here', 'seen', 'size', 'z', 'r', 'g', 'b']) now[k] = new Float32Array(n);
  // gestureAnchor: the physical particle is the HEAD (path sample 2); tails are styling behind it
  const path = new Float32Array(n * places * 2), long = new Float32Array(n), out = { n, now, places, path, long, gestureAnchor: 2 };
  now.here.fill(1);
  for (let j = 0; j < n; j++) now.size[j] = marks[j].size;
  if (pull) out.keys = Float32Array.from(marks, (m) => hash(m.id, 0x5f1a)); // stable per mark, no RNG

  // where a flowing mark is at share u of its arm (into P); returns the arm point's radius
  function place(m, u, off) {
    m.arm.line.where(u, W);
    const r = Math.hypot(W[0], W[1]), w = 0.3 + 0.7 * smooth(0.02, 0.2, r), s = (m.off + off) * w;
    proj(m.tf, W[0] + W[2] * s, W[1] + W[3] * s, m.h, P); return r;
  }
  const put = (j, k, x, y) => { path[(j * 3 + k) * 2] = x; path[(j * 3 + k) * 2 + 1] = y; };
  const cluster = (a, u, o) => Math.sin(u * 11 + a * 2.4 + o * 0.8) * 0.65 + Math.sin(u * 27 - a * 1.3 + o * 1.9 + 1.1) * 0.35;

  function frame(seconds) {
    const t = ((Number(seconds) || 0) % T + T) % T;
    camera(t);
    const { r: nr, g: ng, b: nb, seen: ns, z: nz, size: nsz } = now;
    for (let j = 0; j < n; j++) {
      const m = marks[j];
      let seen = m.seen, c = m.col;
      if (m.kind === 2) {
        const x = m.x - truck * m.par, y = m.y;
        for (let k = 0; k < 3; k++) put(j, k, x, y);
        long[j] = 0; nz[j] = 1;
        seen *= 1 + m.tw * Math.sin((TAU * m.twk * t) / T + m.twp);
      } else if (m.kind === 1) {
        const th = m.th + (rot * TAU * m.m * t) / T;
        for (let k = 0; k < 3; k++) { const a = th - rot * m.dthS * (1 - k / 2); proj(m.tf, m.r * Math.cos(a), m.r * Math.sin(a), m.h, Q); put(j, k, Q[0], Q[1]); }
        const o = j * 6; long[j] = Math.hypot(path[o + 2] - path[o], path[o + 3] - path[o + 1]) + Math.hypot(path[o + 4] - path[o + 2], path[o + 5] - path[o + 3]); nz[j] = 0.5 + 0.25 * Q[2];
        c = mix(C.ivory, C.amber, smooth(0.004, 0.045, m.r), col);
        if (m.r > 0.045) mix(c, m.r1 < 0.5 ? C.gold : C.antique, smooth(0.045, 0.074, m.r), c);
      } else {
        const v = (t * m.k) / T + m.ph, p = frac(v), cyc = ((Math.floor(v) % m.k) + m.k) % m.k;
        const dir = m.arm.dir, from = m.u0 + (hash(m.id, cyc) - 0.5) * 0.12, flight = m.tf === MAIN ? m.arm.flight : null;
        const u = flight ? flight.shareAt(flight.timeAt(from) + dir * m.du * p) : from + dir * m.du * p;
        const eddy = m.eA * Math.sin((TAU * m.eM * t) / T + m.eP);
        let len = 0, r = 0;
        for (let k = 2; k >= 0; k--) {
          const rk = place(m, u - dir * m.tl * (1 - k / 2), eddy);
          if (k === 2) r = rk; else len += Math.hypot(P[0] - path[(j * 3 + k + 1) * 2], P[1] - path[(j * 3 + k + 1) * 2 + 1]);
          put(j, k, P[0], P[1]); if (k === 2) { Q[2] = P[2]; Q[3] = P[3]; }
        }
        long[j] = len; nz[j] = 0.5 + 0.25 * Q[2];
        seen *= smooth(0, 0.18, p) * (1 - smooth(0.72, 1, p)) * smooth(0, 0.03, u) * (1 - smooth(0.97, 1.02, u)) * smooth(0.008, 0.04, r);
        if (m.gate) seen *= 0.15 + 0.85 * smooth(-0.6, 0.2, Math.sin(u * 23 + m.gph) + 0.6 * Math.sin(u * 51 + m.arm.a * 1.9 + m.gph * 0.7));
        if (m.fam === 0) {
          const cl = cluster(m.arm.a, u, m.off / m.arm.reach);
          c = mix(C.cream, m.r1 < 0.55 ? C.gold : C.antique, smooth(0.08, 0.6, cl), col);
          mix(c, m.r1 < 0.45 ? C.blue : m.r1 < 0.8 ? C.cyan : C.ice, smooth(0.08, 0.6, -cl), c);
          const heart = 1 - smooth(0.03, 0.12, r);
          mix(c, m.r1 < 0.5 ? C.amber : C.ivory, heart * 0.85, c);
          seen *= 1 - 0.35 * heart;
        }
        if (m.tf === MAIN) { const dn = clamp(Q[2] / (MAIN.S * 0.3), -1, 1); seen *= 1 - 0.2 * dn; }
      }
      if (tilted && m.tf === MAIN) nsz[j] = m.size * Q[3]; // the head's perspective scale
      const dn = m.kind === 2 ? 0 : clamp(nz[j] - 0.5, -0.3, 0.3); // depth tint: far cooler
      nr[j] = c[0] * (1 - 0.3 * dn); ng[j] = c[1]; nb[j] = Math.min(255, c[2] * (1 + 0.3 * dn));
      ns[j] = clamp(seen, 0, 1);
    }
    return out;
  }
  return { duration: T, n, frame };
}
