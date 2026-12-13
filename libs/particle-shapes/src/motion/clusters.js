// Gathering clusters: small groups drift into contact, send out ripples that nudge neighbours, then release.
// makeClusters(X0, Y0, Z0, RW, move, settings) -> { move, waves, events, ripples, period }
// move(th, ox, oy, oz, gather = 1) wraps the base move; analytic in time, so seekable and seamless.
import { TAU, rngOf } from './common.js';

const P = 144, PRE = 10, MAXHOP = 4, MAXE = 96, SMIN = 5, SMAX = 7;
const cl = (v, a, b) => (v < a ? a : v > b ? b : v);
const ss = (e0, e1, x) => { const t = cl((x - e0) / (e1 - e0), 0, 1); return t * t * (3 - 2 * t); };
const s5 = (x) => { const t = cl(x, 0, 1); return t * t * t * (t * (6 * t - 15) + 10); };
const cyc = (t) => ((t % P) + P) % P;
// cyclic interval [a, b) overlaps [s, e)? (both shorter than P)
const ovl = (a, b, s, e) => cyc(s - a) < b - a || cyc(a - s) < e - s;

export function makeClusters(X0, Y0, Z0, RW, move, settings) {
  const { cx: CX, cy: CY, focal: F, width, height, clusterSeed } = settings;
  const N = X0.length, rnd = rngOf(clusterSeed), R = (a, b) => a + (b - a) * rnd();
  const thOf = (t) => (cyc(t) / P) * TAU;
  const bx = new Float64Array(N), by = new Float64Array(N), bz = new Float64Array(N);
  const SX = new Float64Array(N), SY = new Float64Array(N);
  for (let o = 0; o < N; o++) { const s = F / (F + Z0[o]); SX[o] = CX + X0[o] * s; SY[o] = CY + Y0[o] * s; }
  const sd = (a, b) => Math.hypot(SX[a] - SX[b], SY[a] - SY[b]);
  const okPair = (a, b) => { const d = sd(a, b); return d >= 25 && d <= 55 && Math.abs(Z0[a] - Z0[b]) <= 45; };

  // ---- candidate local groups (pairs + triples), each with its contact formation (world xy offsets from centroid)
  const groups = [];
  const mk = (m) => {
    const n = m.length;
    let cx = 0, cy = 0, cz = 0, rb = 0;
    for (const o of m) { cx += X0[o] / n; cy += Y0[o] / n; cz += Z0[o] / n; rb += RW[o] / n; }
    const sep = R(1.25, 1.6) * rb, off = [];
    if (n === 2) {
      const dx = X0[m[1]] - X0[m[0]], dy = Y0[m[1]] - Y0[m[0]], l = Math.hypot(dx, dy) || 1;
      off.push([(-dx / l) * sep / 2, (-dy / l) * sep / 2], [(dx / l) * sep / 2, (dy / l) * sep / 2]);
    } else {
      const ang = m.map((o) => Math.atan2(Y0[o] - cy, X0[o] - cx)), ord = [0, 1, 2].sort((p, q) => ang[p] - ang[q]);
      let sx = 0, sy = 0;
      ord.forEach((p, j) => { sx += Math.sin(ang[p] - (TAU * j) / 3); sy += Math.cos(ang[p] - (TAU * j) / 3); });
      const rho = Math.atan2(sx, sy), rr = sep / Math.sqrt(3);
      const tmp = [];
      ord.forEach((p, j) => { const a = rho + (TAU * j) / 3 + R(-0.14, 0.14), r = rr * R(0.94, 1.06); tmp[p] = [Math.cos(a) * r, Math.sin(a) * r]; });
      off.push(...tmp);
    }
    for (let j = 0; j < n; j++) if (Math.hypot(cx + off[j][0] - X0[m[j]], cy + off[j][1] - Y0[m[j]]) > 17) return;
    // reject if a third orb at similar depth sits inside the gathering footprint
    const scx = m.reduce((a, o) => a + SX[o], 0) / n, scy = m.reduce((a, o) => a + SY[o], 0) / n;
    for (let q = 0; q < N; q++) if (!m.includes(q) && Math.abs(Z0[q] - cz) < 60 && Math.hypot(SX[q] - scx, SY[q] - scy) < 20) return;
    groups.push({ m, cx, cy, cz, off, zk: R(0.18, 0.3) });
  };
  const pairs = [];
  for (let a = 0; a < N; a++) for (let b = a + 1; b < N; b++) if (okPair(a, b)) pairs.push([a, b]);
  for (const [a, b] of pairs) mk([a, b]);
  for (const [a, b] of pairs) for (let c = b + 1; c < N; c++) if (okPair(a, c) && okPair(b, c)) mk([a, b, c]);

  // ---- timeline
  const events = [], ripples = [], busy = Array.from({ length: N }, () => []), slotIv = [];
  const span = (e) => [e.tc - e.form, e.tc + e.hold + e.rel];
  // first free wave slot for [a, b); a new slot is opened when all are taken (no unassigned waves)
  const slotFor = (a, b) => {
    for (let q = 0; ; q++) {
      if (q === slotIv.length) slotIv.push([]);
      if (slotIv[q].every(([s, e]) => !ovl(s, e, a - 0.2, b + 0.2))) { slotIv[q].push([a, b]); return q; }
    }
  };
  // wave sources (events with a ripple still running) at time t
  const srcAt = (t) => { let c = 0; for (const ev of events) if (cyc(t - ev.rs) < ev.re - ev.rs) c++; return c; };
  const addRipple = (ev, t0, dur, rmax, str, x, y, z, excl, shared) => {
    const rp = { ev: ev.index, k: ev.rip.length, t0, dur, rmax, str, x, y, z, slot: slotFor(t0, t0 + dur), shared };
    // orbs this ripple will nudge: direction, distance, tangential sense
    const ol = [], od = [], ux = [], uy = [], sg = [];
    for (let o = 0; o < N; o++) {
      if (excl.includes(o)) continue;
      const dx = X0[o] - x, dy = Y0[o] - y, d = Math.hypot(dx, dy);
      if (d > rmax * 1.05 || d < 1) continue;
      ol.push(o); od.push(d); ux.push(dx / d); uy.push(dy / d); sg.push(rnd() < 0.5 ? -1 : 1);
    }
    Object.assign(rp, { ol: Int32Array.from(ol), od: Float64Array.from(od), ux: Float64Array.from(ux), uy: Float64Array.from(uy), sg: Float64Array.from(sg) });
    ev.rip.push(rp); ripples.push(rp);
    if (t0 + dur > ev.re) ev.re = t0 + dur;
  };
  const tryEvent = (gi, tStart, parent, hop, lean) => {
    if (events.length >= MAXE) return null;
    const g = groups[gi], form = R(4, 6), hold = R(8, 14), rel = R(5, 7), tc = tStart + form;
    const s = tStart - 0.6, e = tc + hold + rel + 1.5;
    for (const o of g.m) for (const [a, b] of busy[o]) if (ovl(a, b, s, e)) return null;
    for (const q of [1, 6, 11]) if (srcAt(tc + q) >= SMAX) return null; // never one crowded moment
    let conc = 0;
    for (const ev of events) {
      const [a, b] = span(ev);
      if (!ovl(a, b, tStart, tc + hold + rel)) continue;
      conc++;
      if (Math.hypot(ev.g.cx - g.cx, ev.g.cy - g.cy) < 42) return null;
    }
    if (conc >= 12) return null;
    move(thOf(tc), bx, by, bz);
    let mx = 0, my = 0, mz = 0;
    for (const o of g.m) { mx += bx[o] / g.m.length; my += by[o] / g.m.length; mz += bz[o] / g.m.length; }
    // common drift (a few px, leaning inward away from the edges), soft orbit, per-member wobble
    let da = rnd() * TAU, vx = Math.cos(da), vy = Math.sin(da);
    const rc = Math.hypot(g.cx, g.cy) || 1, inw = cl((rc - 200) / 150, 0, 1) * 0.9;
    vx -= (inw * g.cx) / rc; vy -= (inw * g.cy) / rc;
    let vm = R(2.5, 5);
    if (lean) { // nested: this group leans toward its kin (a cluster of clusters)
      const lx = lean.g.cx - g.cx, ly = lean.g.cy - g.cy, ll = Math.hypot(lx, ly) || 1;
      vx = vx * 0.35 + lx / ll; vy = vy * 0.35 + ly / ll; vm = R(4.5, 7);
    }
    const vl = Math.hypot(vx, vy) || 1;
    const ev = {
      index: events.length, g, members: g.m.slice(), tc, form, hold, rel, parent, hop, mx, my, mz, rs: tc, re: tc, nest: -1,
      vx: (vx / vl) * vm, vy: (vy / vl) * vm, spin: (rnd() < 0.5 ? -1 : 1) * R(0.15, 0.4),
      wob: g.m.map(() => [rnd() * TAU, rnd() * TAU, R(5.5, 8.5), R(0.8, 1.6)]), rip: [],
    };
    const nr = rnd() < (parent < 0 ? 0.7 : 0.45) ? 4 : 3, rmax0 = R(70, 115), sp = form + hold + rel;
    let t0 = tc + R(0.1, 0.5);
    for (let k = 0; k < nr; k++) {
      if (k) t0 += R(1.4, 2.4);
      const pr = (t0 - tc + form) / sp;
      addRipple(ev, t0, R(8, 13), Math.max(56, rmax0 * (1 - 0.08 * k)), [1, 0.76, 0.58, 0.44][k], mx + ev.vx * pr, my + ev.vy * pr, mz, g.m, false);
    }
    for (const o of g.m) busy[o].push([s, e]);
    events.push(ev);
    return ev;
  };
  // nest: 1-2 nearby groups gather with the seed, leaning toward it; once all touch, a broader gentle shared ripple
  // (two soft rings) leaves their combined centroid while each group's own local ripples keep running
  const nest = (ev, tStart) => {
    const kin = [ev], want = rnd() < 0.35 ? 2 : 1, cands = [];
    groups.forEach((g, gi) => {
      const d = Math.hypot(g.cx - ev.g.cx, g.cy - ev.g.cy);
      if (d < 50 || d > 115 || Math.abs(g.cz - ev.g.cz) > 90 || g.m.some((o) => ev.members.includes(o))) return;
      cands.push([d + R(0, 30), gi]);
    });
    cands.sort((a, b) => a[0] - b[0]);
    for (const [, gi] of cands) {
      const ne = tryEvent(gi, tStart + R(0.6, 2.6), -1, 0, ev);
      if (ne) { kin.push(ne); if (kin.length > want) break; }
    }
    if (kin.length < 2) return kin;
    let x = 0, y = 0, z = 0, t0 = -1e9;
    const excl = [];
    for (const e of kin) { x += e.mx / kin.length; y += e.my / kin.length; z += e.mz / kin.length; if (e.tc > t0) t0 = e.tc; excl.push(...e.members); e.nest = ev.index; }
    t0 += R(0.8, 1.8);
    const rmax = R(135, 185), dur = R(14, 18);
    addRipple(ev, t0, dur, rmax, 0.5, x, y, z, excl, true);
    addRipple(ev, t0 + R(3, 4.5), dur * 0.92, rmax * 0.9, 0.34, x, y, z, excl, true);
    return kin;
  };
  const cascade = (seeds) => {
    const q = seeds.slice();
    while (q.length && events.length < MAXE) {
      q.sort((a, b) => a.tc - b.tc);
      const ev = q.shift();
      if (ev.hop >= MAXHOP) continue;
      const p = rnd(), want = p < 0.15 ? 0 : p < 0.72 ? 1 : 2;
      let got = 0;
      for (const rp of ev.rip) {
        if (got >= want || rp.slot < 0) break;
        const cands = [];
        groups.forEach((g, gi) => {
          if (g.m.some((o) => ev.members.includes(o))) return;
          const d = Math.hypot(g.cx - rp.x, g.cy - rp.y);
          if (d < 38 || d > rp.rmax * 0.85 || Math.abs(g.cz - rp.z) > 140) return;
          const tr = rp.t0 + rp.dur * (1 - Math.sqrt(1 - d / rp.rmax)); // wavefront arrival (ease-out radius)
          cands.push([tr + R(0, 2.5), tr, gi]);
        });
        cands.sort((a, b) => a[0] - b[0]);
        for (const [, tr, gi] of cands) {
          const ne = tryEvent(gi, tr + R(0.3, 1.2), ev.index, ev.hop + 1);
          if (ne) { q.push(ne); if (++got >= want) break; }
        }
      }
    }
  };
  const seed = (tStart) => {
    for (let k = 0; k < 60; k++) {
      const ev = tryEvent((rnd() * groups.length) | 0, tStart, -1, 0);
      if (ev) { cascade(rnd() < 0.65 ? nest(ev, tStart) : [ev]); return true; }
    }
    return false;
  };
  if (groups.length) {
    seed(-8.5); // contact ~4 s before t=0: holding + rippling at the start
    seed(-1.2); // gathering at t=0
    // fill the quietest moments until at least SMIN separate sources ripple everywhere in the loop (capped at SMAX)
    const pen = new Float64Array(P);
    for (let tries = 0; tries < 260 && events.length < MAXE; tries++) {
      let best = 0, bc = 1e9, mn = 1e9;
      for (let t = 0; t < P; t++) {
        const c0 = srcAt(t), c = c0 + 0.5 * srcAt(t + 3) + pen[t] + rnd() * 0.5;
        if (c0 < mn) mn = c0;
        if (c < bc) { bc = c; best = t; }
      }
      if (mn >= SMIN || srcAt(best) >= SMIN) break;
      if (!seed(best - 6.5)) pen[best] += 1.5; // contact just before the quiet moment
    }
  }

  // ---- per-frame
  const waves = Array.from({ length: slotIv.length }, () => ({ x: 0, y: 0, z: 0, radius: 0, alpha: 0 }));
  const exx = new Float64Array(N), exy = new Float64Array(N), exz = new Float64Array(N), mem = new Float64Array(N);
  const nx = new Float64Array(N), ny = new Float64Array(N);
  const clusterMove = (th, ox, oy, oz, gather = 1) => {
    move(th, ox, oy, oz);
    const gk = cl(gather == null || !Number.isFinite(+gather) ? 1 : +gather, 0, 1.1); // cluster pull (1 = designed)
    const T = cyc(((+th || 0) / TAU) * P);
    exx.fill(0); exy.fill(0); exz.fill(0); mem.fill(0); nx.fill(0); ny.fill(0);
    for (const w of waves) { w.x = 0; w.y = 0; w.z = 0; w.radius = 0; w.alpha = 0; } // idle slots keep no history
    // gatherings: ease into the contact formation around the members' live centroid, co-drift, soft orbit, release
    for (const ev of events) {
      const dt = cyc(T - ev.tc + PRE) - PRE, sp = ev.form + ev.hold + ev.rel;
      if (dt <= -ev.form || dt >= ev.hold + ev.rel) continue;
      const g = dt < 0 ? s5((dt + ev.form) / ev.form) : dt < ev.hold ? 1 : 1 - s5((dt - ev.hold) / ev.rel);
      const m = ev.members, n = m.length, pr = (dt + ev.form) / sp;
      let cx = 0, cy = 0, cz = 0;
      for (const o of m) { cx += ox[o] / n; cy += oy[o] / n; cz += oz[o] / n; }
      const phi = ev.spin * (pr - ev.form / sp), c = Math.cos(phi), s = Math.sin(phi);
      for (let j = 0; j < n; j++) {
        const o = m[j], [ax, ay] = ev.g.off[j], wb = ev.wob[j], wa = (TAU * dt) / wb[2];
        const tx = cx + ev.vx * pr + ax * c - ay * s + wb[3] * Math.sin(wa + wb[0]);
        const ty = cy + ev.vy * pr + ax * s + ay * c + wb[3] * Math.cos(0.83 * wa + wb[1]);
        const tz = cz + (1 - ev.g.zk) * (oz[o] - cz);
        exx[o] += g * (tx - ox[o]); exy[o] += g * (ty - oy[o]); exz[o] += g * (tz - oz[o]);
        if (g > mem[o]) mem[o] = g;
      }
    }
    // ripples: outward-only fronts; the passing front nudges neighbours out (+ a little tangential), then they relax
    for (const rp of ripples) {
      const dt = cyc(T - rp.t0 + 1) - 1, x = dt / rp.dur;
      if (x <= 0 || x >= 1) continue;
      const r = rp.rmax * (1 - (1 - x) * (1 - x));
      if (rp.slot >= 0) {
        const w = waves[rp.slot];
        w.x = rp.x; w.y = rp.y; w.z = rp.z; w.radius = r; w.alpha = rp.str * ss(0, 0.06, x) * Math.pow(1 - x, 1.3);
      }
      const amp = 3.8 * rp.str * ss(0, 0.05, x) * (1 - ss(0.7, 1, x));
      for (let i = 0; i < rp.ol.length; i++) {
        const u = (r - rp.od[i]) / 14;
        if (u < -1) continue;
        const f = amp * ss(-1, 0.5, u) * Math.exp(-0.12 * Math.max(0, u - 0.5)) * (1 - (0.55 * rp.od[i]) / rp.rmax);
        const t = 0.45 * rp.sg[i] * f * ss(-0.5, 1.5, u);
        const o = rp.ol[i];
        nx[o] += rp.ux[i] * f - rp.uy[i] * t; ny[o] += rp.uy[i] * f + rp.ux[i] * t;
      }
    }
    for (let o = 0; o < N; o++) {
      let ddx = exx[o] * gk, ddy = exy[o] * gk;
      const nm = Math.hypot(nx[o], ny[o]);
      // many soft fronts may overlap: their summed nudge saturates gently (never pushes hard)
      if (nm > 1e-9) { const k = ((6 * Math.tanh(nm / 6)) / nm) * (1 - 0.7 * mem[o] * Math.min(1, gk)); ddx += nx[o] * k; ddy += ny[o] * k; }
      const zf = oz[o] + exz[o] * gk, s = F / Math.max(F * 0.25, F + zf), rp = RW[o] * s;
      let xf = ox[o] + ddx, yf = oy[o] + ddy;
      // safe area: extra displacement may never carry an orb past the margin (continuous clamp)
      const sbx = CX + ox[o] * s, sby = CY + oy[o] * s;
      const x0 = Math.min(22 + rp, sbx), x1 = Math.max(width - 22 - rp, sbx), y0 = Math.min(22 + rp, sby), y1 = Math.max(height - 22 - rp, sby);
      xf = cl(CX + xf * s, x0, x1); yf = cl(CY + yf * s, y0, y1);
      ox[o] = (xf - CX) / s; oy[o] = (yf - CY) / s; oz[o] = zf;
    }
  };

  const evOut = events.map((e) => ({
    index: e.index, members: e.members.slice(), t: cyc(e.tc), start: cyc(e.tc - e.form), form: e.form, hold: e.hold, release: e.rel,
    parent: e.parent, hop: e.hop, nest: e.nest, x: e.g.cx, y: e.g.cy, z: e.g.cz,
    ripples: e.rip.map((r) => ({ t: cyc(r.t0), dur: r.dur, rmax: r.rmax, slot: r.slot, shared: !!r.shared, x: r.x, y: r.y, z: r.z })),
  }));
  return { move: clusterMove, waves, events: evOut, ripples: evOut.flatMap((e) => e.ripples), period: P };
}
