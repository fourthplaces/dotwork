// Floating orb motion: seeded eddies, fluid drag, soft repulsion and slack tension between route neighbours.
// makeMotion(X0, Y0, Z0, RW, route, settings) -> { move(th, ox, oy, oz) }
// th in radians, 0..2pi over one 144 s loop; seekable and seamless.
import { TAU, rngOf, makeInside } from './common.js';

const LOOP = 144, HZ = 12, NF = LOOP * HZ, SUB = 3, WARM = 2;

export function makeMotion(X0, Y0, Z0, RW, route, settings) {
  const { seed, tension = 1, repulsion = 1 } = settings;
  const N = X0.length, N3 = N * 3;
  const reseed = (seed >>> 0) - 0xca4e5; // 0 for the default seed
  route = Array.from(route || []).filter((o) => o >= 0 && o < N);

  // ================= orb motion =================
  const d3 = (a, b) => Math.hypot(X0[a] - X0[b], Y0[a] - Y0[b], Z0[a] - Z0[b]);
  // thread coupling: route neighbours only (long hops included), slack up to an allowance
  const ek = new Set(), EA = [], EB = [], EL = [];
  for (let i = 0; i + 1 < route.length; i++) {
    const a = route[i], b = route[i + 1];
    if (a === b) continue;
    const k = a < b ? a * N + b : b * N + a;
    if (ek.has(k)) continue;
    ek.add(k); EA.push(a); EB.push(b); EL.push(d3(a, b) * 1.025 + 2.5);
  }
  const SA = [], SB = [], SM = [];
  for (let a = 0; a < N; a++) for (let b = a + 1; b < N; b++) {
    const d = d3(a, b), sr = (RW[a] + RW[b]) * 1.06;
    if (d < sr * 2.2) { SA.push(a); SB.push(b); SM.push(Math.min(sr, d * 0.98)); }
  }
  const NE = EA.length, NP = SA.length;
  const eA = Int32Array.from(EA), eB = Int32Array.from(EB), eAl = Float64Array.from(EL);
  const sA = Int32Array.from(SA), sB = Int32Array.from(SB), sM = Float64Array.from(SM);

  // per-orb eddies (independent seeds; integer cycles per loop so the drive is exactly periodic)
  const NC = 3, NZ = 2;
  const Cn = new Float64Array(N * NC), Ca = new Float64Array(N * NC), Ce = new Float64Array(N * NC), Cp = new Float64Array(N * NC);
  const Cs = new Float64Array(N * NC), Cm = new Float64Array(N * NC);
  const Zn = new Float64Array(N * NZ), Zb = new Float64Array(N * NZ), Zp = new Float64Array(N * NZ);
  const pick = (r, arr) => arr[(r() * arr.length) | 0];
  for (let o = 0; o < N; o++) {
    const r = rngOf(0x0e44d1 + o * 7919 + reseed), s = r() < 0.5 ? 1 : -1, j = o * NC, z = o * NZ;
    const n1 = pick(r, [2, 3]), n2 = pick(r, [3, 4, 5].filter((n) => n !== n1)), n3 = pick(r, [6, 7, 8, 9, 11]);
    const ns = [n1, n2, n3], as = [6 + 4 * r(), 3 + 3 * r(), 1 + 1.2 * r()];
    for (let c = 0; c < NC; c++) {
      const sc = c === 1 && r() < 0.2 ? -s : s; // mostly one circulation sense: a net loop, never a pendulum
      Cn[j + c] = ns[c]; Ca[j + c] = as[c]; Ce[j + c] = sc * (0.35 + 0.5 * r()); Cp[j + c] = r() * TAU;
      Cs[j + c] = r() * TAU; Cm[j + c] = c === 2 ? 0 : pick(r, [-1, 0, 0, 1]); // slowly turning ellipse axes
    }
    const nz2 = pick(r, [2, 3, 4, 5].filter((n) => n !== n1));
    Zn[z] = n1; Zb[z] = 5 + 4 * r(); Zp[z] = Cp[j] + (r() < 0.5 ? 1 : -1) * (0.9 + 0.9 * r()); // helical with the main eddy
    Zn[z + 1] = nz2; Zb[z + 1] = 2 + 3 * r(); Zp[z + 1] = r() * TAU;
  }

  const KA = 0.08, KD = 0.5, KC = 0.5, CAPXY = 16, CAPZ = 14, KS = 3 * repulsion, KT = 0.15 * tension, CT = 0.2 * tension, h = 1 / (HZ * SUB), WTH = TAU / LOOP;
  const px = Float64Array.from(X0), py = Float64Array.from(Y0), pz = Float64Array.from(Z0);
  const vx = new Float64Array(N), vy = new Float64Array(N), vz = new Float64Array(N);
  const fx = new Float64Array(N), fy = new Float64Array(N), fz = new Float64Array(N);
  const step = (t) => {
    const th = WTH * t;
    for (let o = 0; o < N; o++) {
      let gx = 0, gy = 0, gz = 0, ux = 0, uy = 0, uz = 0;
      for (let c = 0, j = o * NC; c < NC; c++, j++) {
        const q = Cn[j] * th + Cp[j], ps = Cs[j] + Cm[j] * th, cs = Math.cos(ps), sn = Math.sin(ps), ct = Math.cos(q), st = Math.sin(q);
        const lx = Ca[j] * ct, ly = Ce[j] * Ca[j] * st, dlx = -Ca[j] * Cn[j] * st, dly = Ce[j] * Ca[j] * Cn[j] * ct;
        const x = cs * lx - sn * ly, y = sn * lx + cs * ly;
        gx += x; gy += y; ux += cs * dlx - sn * dly - Cm[j] * y; uy += sn * dlx + cs * dly + Cm[j] * x;
      }
      for (let c = 0, j = o * NZ; c < NZ; c++, j++) { const q = Zn[j] * th + Zp[j]; gz += Zb[j] * Math.sin(q); uz += Zb[j] * Zn[j] * Math.cos(q); }
      const dx = px[o] - X0[o], dy = py[o] - Y0[o], dz = pz[o] - Z0[o];
      fx[o] = KA * (gx - dx) + KD * (ux * WTH - vx[o]);
      fy[o] = KA * (gy - dy) + KD * (uy * WTH - vy[o]);
      fz[o] = KA * (gz - dz) + KD * (uz * WTH - vz[o]);
      const rr = Math.hypot(dx, dy);
      if (rr > CAPXY) { const k = (KC * (rr - CAPXY)) / rr; fx[o] -= k * dx; fy[o] -= k * dy; }
      if (Math.abs(dz) > CAPZ) fz[o] -= KC * (dz - Math.sign(dz) * CAPZ);
    }
    for (let e = 0; e < NE; e++) { // slack thread: pulls only when stretched beyond its allowance, soft onset; never pushes
      const a = eA[e], b = eB[e], dx = px[b] - px[a], dy = py[b] - py[a], dz = pz[b] - pz[a];
      const l = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1e-6, x = l - eAl[e];
      if (x <= 0) continue;
      const ux = dx / l, uy = dy / l, uz = dz / l;
      const rv = (vx[b] - vx[a]) * ux + (vy[b] - vy[a]) * uy + (vz[b] - vz[a]) * uz;
      // net tension clamped >= 0: on rapid contraction the damping term must not turn the thread into a pushing rod
      const f = Math.max(0, (KT * x * x) / (x + 5) + CT * rv * Math.min(1, x / 3));
      fx[a] += f * ux; fy[a] += f * uy; fz[a] += f * uz; fx[b] -= f * ux; fy[b] -= f * uy; fz[b] -= f * uz;
    }
    for (let p = 0; p < NP; p++) {
      const a = sA[p], b = sB[p], dx = px[b] - px[a], dy = py[b] - py[a], dz = pz[b] - pz[a];
      const l = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1e-6, m = sM[p];
      if (l >= m) continue;
      const f = (KS * (m - l)) / l;
      fx[a] -= f * dx; fy[a] -= f * dy; fz[a] -= f * dz; fx[b] += f * dx; fy[b] += f * dy; fz[b] += f * dz;
    }
    for (let o = 0; o < N; o++) {
      vx[o] += fx[o] * h; vy[o] += fy[o] * h; vz[o] += fz[o] * h;
      px[o] += vx[o] * h; py[o] += vy[o] * h; pz[o] += vz[o] * h;
    }
  };
  const TB = new Float32Array(NF * N3);
  for (let fr = 0, total = (WARM + 1) * NF; fr <= total; fr++) {
    const rf = fr - WARM * NF;
    if (rf >= 0 && rf < NF) {
      for (let o = 0; o < N; o++) { const i = rf * N3 + o * 3; TB[i] = px[o] - X0[o]; TB[i + 1] = py[o] - Y0[o]; TB[i + 2] = pz[o] - Z0[o]; }
    } else if (rf === NF) { // seam: spread the (tiny) residual so frame NF == frame 0 exactly
      for (let o = 0; o < N; o++) {
        const D = [px[o] - X0[o] - TB[o * 3], py[o] - Y0[o] - TB[o * 3 + 1], pz[o] - Z0[o] - TB[o * 3 + 2]];
        for (let f = 1; f < NF; f++) for (let c = 0; c < 3; c++) TB[f * N3 + o * 3 + c] -= (D[c] * f) / NF;
      }
      break;
    }
    for (let s = 0; s < SUB; s++) step((fr * SUB + s) * h);
  }
  // centre each orb on its rest position; clamp only outlier excursions into xy 8..18, z 8..16; keep inside the frame
  const inside = makeInside(settings);
  for (let o = 0; o < N; o++) {
    let pxy = 0, pzz = 0;
    for (let c = 0; c < 3; c++) {
      let m = 0;
      for (let f = 0; f < NF; f++) m += TB[f * N3 + o * 3 + c];
      m /= NF;
      for (let f = 0; f < NF; f++) TB[f * N3 + o * 3 + c] -= m;
    }
    for (let f = 0; f < NF; f++) {
      const i = f * N3 + o * 3;
      pxy = Math.max(pxy, Math.hypot(TB[i], TB[i + 1])); pzz = Math.max(pzz, Math.abs(TB[i + 2]));
    }
    let gxy = Math.min(18, Math.max(8, pxy)) / Math.max(pxy, 1e-6), gz = Math.min(16, Math.max(8, pzz)) / Math.max(pzz, 1e-6);
    if (inside(X0[o], Y0[o], Z0[o])) {
      for (let tries = 0; tries < 5; tries++) {
        let ok = true;
        for (let f = 0; f < NF && ok; f += 4) {
          const i = f * N3 + o * 3;
          ok = inside(X0[o] + TB[i] * gxy, Y0[o] + TB[i + 1] * gxy, Z0[o] + TB[i + 2] * gz);
        }
        if (ok) break;
        gxy *= 0.8;
      }
    }
    for (let f = 0; f < NF; f++) { const i = f * N3 + o * 3; TB[i] *= gxy; TB[i + 1] *= gxy; TB[i + 2] *= gz; }
  }

  const move = (th, ox, oy, oz) => {
    let u = (+th || 0) / TAU;
    u -= Math.floor(u);
    const q = u * NF, i1 = Math.floor(q) % NF, s = q - Math.floor(q), s2 = s * s, s3 = s2 * s;
    const b0 = ((i1 + NF - 1) % NF) * N3, b1 = i1 * N3, b2 = ((i1 + 1) % NF) * N3, b3 = ((i1 + 2) % NF) * N3;
    const w0 = (-s + 2 * s2 - s3) / 2, w1 = (2 - 5 * s2 + 3 * s3) / 2, w2 = (s + 4 * s2 - 3 * s3) / 2, w3 = (s3 - s2) / 2;
    for (let o = 0, j = 0; o < N; o++, j += 3) {
      ox[o] = X0[o] + w0 * TB[b0 + j] + w1 * TB[b1 + j] + w2 * TB[b2 + j] + w3 * TB[b3 + j];
      oy[o] = Y0[o] + w0 * TB[b0 + j + 1] + w1 * TB[b1 + j + 1] + w2 * TB[b2 + j + 1] + w3 * TB[b3 + j + 1];
      oz[o] = Z0[o] + w0 * TB[b0 + j + 2] + w1 * TB[b1 + j + 2] + w2 * TB[b2 + j + 2] + w3 * TB[b3 + j + 2];
    }
  };

  return { move };
}
