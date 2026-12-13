/* The lighthouse beacon: the painted beam's own dabs, turned about the lamp in perspective.
   Pure. Design space 960 x 720, y down, t in seconds. Rows are borrowed, never added. */
const UNDER = 13000, FINE_END = 44000, WATER = 5, BEAM_CAP = 2600, GLINT_CAP = 320;
// (what each bound row has become)
const SKY = 1, BEAM = 2, LAMP = 3, GLINT = 4;
const FOCAL = 1100, TAU = Math.PI * 2;
const DEFAULTS = {
  lamp: [200, 129], beam: [[200, 122], [520, 0], [760, 0], [760, 80], [204, 138]], horizon: 445, period: 16,
  // (the whole of the painted cone, to be painted out; it starts clear of the tower)
  guide: [[238, 111], [750, 10], [750, 218], [238, 150]]
};
// (how far past the guide's rim is wholly repainted, so no edge of the old cone is left)
const RIM = 9;
// (beyond it the repaint dithers away, 20 to 40 px from the guide)
const MARGIN = 40;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  fract = v => v - Math.floor(v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453),
  allowed = c => c !== 13 && (c < 15 || c > 24);

const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};

// (how far outside the polygon: 0 inside)
const outside = (poly, x, y) =>
  inPolygon(poly, x, y) ? 0 : Math.min(...poly.map(([ax, ay], i) => {
    const [bx, by] = poly[(i + 1) % poly.length], ex = bx - ax, ey = by - ay,
      u = clamp(((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey || 1), 0, 1);
    return Math.hypot(x - ax - ex * u, y - ay - ey * u);
  }));

export function beacon(config, rows, count) {
  const { lamp, beam, guide, horizon, period } = { ...DEFAULTS, ...config },
    { HX, HY, CL, CR, CG, CB, KEY, SZ, LN, TX, TY, AL } = rows,
    [lx, ly] = lamp,
    bound = new Uint8Array(count), depth = new Float32Array(count).fill(-1), kind = new Uint8Array(count),
    // (sky: its settled colour. beam: along, radius, angle)
    A = new Float32Array(count), B = new Float32Array(count), C = new Float32Array(count),
    // (sky: the lie, size and length of its stroke)
    D = new Float32Array(count), E = new Float32Array(count), F = new Float32Array(count),
    // (never left of the guide's own start, where the tower stands)
    left = Math.min(...guide.map(p => p[0])),
    away = (x, y) => (x >= left ? outside(guide, x, y) : Infinity);

  // (the painted beam's own length, lean and spread, read from its outline)
  const cx = beam.reduce((s, p) => s + p[0], 0) / beam.length - lx,
    cy = beam.reduce((s, p) => s + p[1], 0) / beam.length - ly,
    axis = Math.atan2(-cy, Math.abs(cx) || 1),
    reach = Math.max(...beam.map(([x, y]) => Math.hypot(x - lx, y - ly))),
    spread = clamp(Math.max(...beam.map(([x, y]) => {
      const d = Math.hypot(x - lx, y - ly);
      return d > reach * 0.4 ? Math.abs(Math.atan2(ly - y, x - lx) - axis) : 0;
    })), 0.06, 0.3);

  const take = (i, k, z) => {
    bound[i] = 1;
    kind[i] = k;
    depth[i] = z;
  };

  // (real blue paint about the beam: the colours the uncovered sky borrows)
  const found = [];
  for (let i = 0; i < count; i += 3)
    if (allowed(CL[i]) && HY[i] < horizon && CB[i] > CR[i] + 15 && CB[i] < 170 && !inPolygon(beam, HX[i], HY[i]) &&
      Math.hypot(HX[i] - lx - cx, HY[i] - ly - cy) < reach && away(HX[i], HY[i]) > RIM) found.push(i);
  const stride = Math.max(1, found.length / 600),
    near = Array.from({ length: Math.min(600, found.length) }, (_, n) => found[Math.floor(n * stride)]);

  // (the closest of a few taken at random about a loosened place: local, yet never one flat average)
  const donor = i => {
    const x = HX[i] + (hash(i, 223) - 0.5) * 110, y = HY[i] + (hash(i, 227) - 0.5) * 60;
    let best, least = Infinity;
    for (let n = 0; n < 24 && near.length; n++) {
      const j = near[Math.floor(hash(i + n * 977, 229) * near.length)],
        d = (HX[j] - x) ** 2 + 2 * (HY[j] - y) ** 2;
      if (d < least) { least = d; best = j; }
    }
    return best;
  };

  // (one mark of repainted sky; `w` is how wholly it is repainted, 1 within the guide)
  const repaint = (i, w) => {
    take(i, SKY, 0.44);
    const x = HX[i], y = HY[i], j = donor(i), whole = w >= 1,
      high = y / horizon - 0.3,
      grain = (hash(i, 211) - 0.5) * 9 +
        6 * Math.sin(x * 0.031 + y * 0.047) * Math.sin(x * 0.017 - y * 0.029),
      // (swirling bands of deeper blue)
      deep = 0.6 * smooth(0.35, 0.9, Math.sin(y * 0.115 + 2.2 * Math.sin(x * 0.014 + y * 0.012))) *
        (0.5 + hash(i, 231)),
      base = j === undefined ? [30 + high * 8, 55 + high * 14, 86 + high * 14] : [CR[j], CG[j], CB[j]],
      paint = [20, 38, 80].map((c, n) => base[n] + (c - base[n]) * Math.min(0.8, deep) + grain),
      own = [CR[i], CG[i], CB[i]];
    [A[i], B[i], C[i]] = paint.map((c, n) => own[n] + (c - own[n]) * w);
    D[i] = whole ? (j === undefined ? 0 : Math.atan2(TY[j], TX[j])) + (hash(i, 217) - 0.5) * 0.7
      : Math.atan2(TY[i], TX[i]);
    E[i] = whole ? Math.max(SZ[i] * 1.1, i < UNDER ? 4 : 2.4) : SZ[i];
    F[i] = whole ? Math.max(LN[i], i < UNDER ? 12 : 7) : LN[i];
    // (a few small pale gold stars, as the sky about has)
    if (i >= UNDER && hash(i, 233) < 0.015) {
      const glow = hash(i, 239);
      A[i] = 205 + 40 * glow; B[i] = 190 + 40 * glow; C[i] = 135 + 40 * glow;
      E[i] = 1.6 + 1.4 * hash(i, 241);
      F[i] = 2 + 2 * glow;
    }
  };

  let beams = 0;
  for (let i = 0; i < count; i++) {
    if (!allowed(CL[i])) continue;
    const x = HX[i], y = HY[i];
    if (y >= horizon) continue;
    const warm = CR[i] > CB[i] + 5 && CG[i] > CB[i] - 15 && CR[i] * 0.3 + CG[i] * 0.59 + CB[i] * 0.11 > 65;
    if (warm && Math.hypot(x - lx, y - ly) < 15) {
      take(i, LAMP, -1);
      continue;
    }
    // (the guide is repainted whatever its colour; past it, only the warm light)
    const d = away(x, y);
    if (d > RIM && !(warm && inPolygon(beam, x, y))) {
      // (the ragged margin: ever fewer marks, ever more their own colour; warm stars are left)
      if (warm || d > MARGIN) continue;
      const edge = 30 + 6 * Math.sin(x * 0.083 + 2 * Math.sin(y * 0.057)) + 4 * Math.sin(y * 0.131 - x * 0.039),
        w = 1 - smooth(RIM, edge, d);
      if (hash(i, 243) < w) repaint(i, 0.35 + 0.6 * w);
      continue;
    }
    if (warm && i >= UNDER && i < FINE_END && beams < BEAM_CAP) {
      beams++;
      take(i, BEAM, 0.38);
      A[i] = 0.03 + 0.97 * hash(i, 201) ** 0.85;
      // (gathered toward the middle, so the rim is soft)
      B[i] = hash(i, 203) * 0.95;
      C[i] = hash(i, 207) * TAU;
    } else repaint(i, 1);
  }
  // (the water: fine marks beneath the lamp, to catch its light)
  let glints = 0;
  for (let i = UNDER; i < Math.min(count, FINE_END) && glints < GLINT_CAP; i++) {
    if (bound[i] || CL[i] !== WATER || HY[i] < horizon + 4 || Math.abs(HX[i] - lx) > 45 + (HY[i] - horizon) * 0.8 ||
      hash(i, 213) > 0.6) continue;
    take(i, GLINT, -1);
    glints++;
  }

  let time = 0, gain = 1, boat = null, co = 1, si = 0, dirX = 1, dirY = 0, dirZ = 0, n1x = 0, n1z = 1,
    n2x = 0, n2y = 1, n2z = 0;
  const tanSpread = Math.tan(spread);

  function begin(t, env = {}) {
    time = t;
    gain = env.gain ?? 1;
    boat = env.boat ?? null;
    const a = (t / period) * TAU;
    co = Math.cos(a);
    si = Math.sin(a);
    // (it dips as it swings toward us, so it never stands up as a bare upright line)
    const lean = axis * (0.2 + 0.8 * co * co), ce = Math.cos(lean);
    dirX = co * ce; dirY = -Math.sin(lean); dirZ = si * ce;
    n1x = -si; n1z = co;
    // (dir x n1)
    n2x = dirY * n1z; n2y = dirZ * n1x - dirX * n1z; n2z = -dirY * n1x;
  }

  function pose(i, out) {
    const k = kind[i];
    if (!k) return;
    out.bend = 0;
    if (k === SKY) {
      out.x = HX[i]; out.y = HY[i]; out.r = A[i]; out.g = B[i]; out.b = C[i];
      out.size = E[i];
      out.opacity = 1;
      out.dx = Math.cos(D[i]) * F[i]; out.dy = Math.sin(D[i]) * F[i];
      out.calm = 0.05;
    } else if (k === BEAM) {
      const u = A[i], s = u * reach, off = s * tanSpread * B[i], o1 = Math.cos(C[i]) * off,
        o2 = Math.sin(C[i]) * off,
        X = dirX * s + n1x * o1 + n2x * o2, Y = dirY * s + n2y * o2,
        Z = Math.min(FOCAL * 0.55, dirZ * s + n1z * o1 + n2z * o2),
        p = FOCAL / (FOCAL - Z), len = 5 + 9 * KEY[i],
        q = FOCAL / (FOCAL - Math.min(FOCAL * 0.6, Z + dirZ * len));
      out.x = lx + X * p;
      out.y = ly + Y * p;
      out.dx = (X + dirX * len) * q - X * p;
      out.dy = (Y + dirY * len) * q - Y * p;
      const hot = (1 - u) * (1 - B[i]);
      out.r = 238 + 17 * hot; out.g = 205 + 37 * hot; out.b = 140 + 55 * hot;
      out.size = Math.max(1.1, SZ[i]) * clamp(p, 0.75, 1.55);
      // (faint behind, fuller in front, thinned where perspective opens it out over us)
      const facing = 0.5 + 0.5 * si, shimmer = 0.9 + 0.1 * Math.sin(time * 1.7 + KEY[i] * 40 - u * 9);
      out.opacity = (0.2 + 0.42 * facing) * (1 - 0.82 * u) * smooth(0, 0.07, u) * (1 - 0.35 * B[i]) *
        shimmer / Math.max(1, p * 0.85);
      out.calm = 0.04;
    } else if (k === LAMP) {
      const flash = Math.max(0, si) ** 4, lit = 0.45 + 0.45 * flash;
      out.x = HX[i]; out.y = HY[i];
      out.r = CR[i] + (255 - CR[i]) * lit;
      out.g = CG[i] + (241 - CG[i]) * lit;
      out.b = CB[i] + (190 - CB[i]) * lit;
      out.size = SZ[i] * (1.1 + 0.3 * flash);
      out.opacity = Math.min(1, AL[i] + 0.1);
      out.dx = TX[i] * LN[i]; out.dy = TY[i] * LN[i];
      out.calm = 0.02;
    } else {
      const below = HY[i] - horizon, path = lx + co * below * 0.7, d = (HX[i] - path) / (24 + below * 0.2),
        ripple = Math.max(0, Math.sin(time * (1.6 + KEY[i]) + KEY[i] * 50 + HY[i] * 0.2)) ** 3,
        light = Math.exp(-d * d) * ripple * (0.35 + 0.45 * Math.max(0, si)) * clamp(gain, 0.5, 1.3),
        x = HX[i] + 1.2 * gain * Math.sin(time * 1.1 + HY[i] * 0.09);
      out.x = x;
      out.y = HY[i] + (boat?.swell(x, HY[i]) ?? 0);
      out.r = CR[i] + (255 - CR[i]) * light;
      out.g = CG[i] + (220 - CG[i]) * light;
      out.b = CB[i] + (145 - CB[i]) * light;
      out.size = SZ[i] * (1 + 0.15 * light);
      out.opacity = AL[i];
      out.dx = TX[i] * LN[i]; out.dy = TY[i] * LN[i];
      out.calm = 0.08;
    }
  }

  begin(0);
  return { bound, depth, begin, pose };
}
