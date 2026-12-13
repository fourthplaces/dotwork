/* ============================================================
   NIGHT PICTURES, by kind: paint streaming in along the arms of a tilted disc ('spiral'), real stars
   and a banked lake ('stars'), and a still painting under lanterns ('lights' with spec.lanterns).

   Pure. pictureField asks it what each place is (role), lets it add its own few rows and settle every
   mark once (bind), then asks it to pose the marks it owns. Design space 960 x 720, y down.
   ============================================================ */
const STILL = 0, WATER = 5, SPIRAL = 7, FLECK = 25, STAR = 26;
// (PITCH: |d ln r / d angle| of the spiral paths. BROAD: rows below this are the underpainting)
const EXTEND = 4000, FLECKS = 150, STARS = 700, PITCH = 0.29, BROAD = 13000;
const R2X = 0.7548776662466927, R2Y = 0.5698402909980532;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  fract = v => v - Math.floor(v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453),
  markKey = i => ((Math.imul(i, 0x9e3779b1) + 17357) & 0xffffff) / 0x1000000;

const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};
const shoreDistance = (poly, x, y) => {
  let best = Infinity;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [ax, ay] = poly[k], dx = poly[i][0] - ax, dy = poly[i][1] - ay,
      u = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1), 0, 1);
    best = Math.min(best, Math.hypot(x - ax - u * dx, y - ay - u * dy));
  }
  return best;
};

/** the luminous warm core of a picture, in 960 x 720; the middle if nothing stands out */
export function estimateCore(rgb, SW, SH, blur) {
  const score = new Float32Array(SW * SH);
  let mean = 0;
  for (let i = 0, o = 0; i < score.length; i++, o += 3) {
    score[i] = rgb[o] * 0.3 + rgb[o + 1] * 0.59 + rgb[o + 2] * 0.11 + Math.max(0, rgb[o] - rgb[o + 2]) * 0.8;
    mean += score[i] / score.length;
  }
  const soft = blur(score, 12);
  let top = -Infinity, at = 0;
  for (let y = (SH * 0.1) | 0; y < SH * 0.9; y++)
    for (let x = (SW * 0.1) | 0; x < SW * 0.9; x++)
      if (soft[y * SW + x] > top) top = soft[(at = y * SW + x)];
  if (top - mean < 15) return [480, 360];
  const cx = at % SW, cy = (at / SW) | 0, floor = mean + (top - mean) * 0.6;
  let sx = 0, sy = 0, sw = 0;
  for (let y = Math.max(0, cy - 30); y <= Math.min(SH - 1, cy + 30); y++)
    for (let x = Math.max(0, cx - 30); x <= Math.min(SW - 1, cx + 30); x++) {
      const w = Math.max(0, soft[y * SW + x] - floor);
      sx += x * w;
      sy += y * w;
      sw += w;
    }
  return [((sx / sw) * 960) / SW, ((sy / sw) * 720) / SH];
}

export function nightMotion(spec, rgb, SW, SH, blur) {
  const spiral = spec.kind === 'spiral', stars = spec.kind === 'stars',
    lanterns = spec.kind === 'lights' && !!spec.lanterns;
  if (!spiral && !stars && !lanterns) return null;

  const PX = 960 / SW,
    pixel = (x, y) => clamp((y / PX) | 0, 0, SH - 1) * SW + clamp((x / PX) | 0, 0, SW - 1),
    lake = stars && spec.lake?.length > 2 ? spec.lake : null,
    disc = spiral ? spec.disc ?? {} : null,
    tilt = disc?.tilt ?? (spec.disc ? -0.52 : -0.5),
    squash = disc?.squash ?? (spec.disc ? 0.48 : 0.49),
    spin = disc?.spin ?? -0.067,
    outer = disc?.outer ?? 590,
    pitch = Math.abs(disc?.pitch ?? PITCH),
    way = Math.sign(spin) || -1,
    CT = Math.cos(tilt), ST = Math.sin(tilt),
    [cx, cy] = spiral ? disc.center ?? estimateCore(rgb, SW, SH, blur) : [480, 360],
    radius = (x, y) => Math.hypot((x - cx) * CT + (y - cy) * ST, ((y - cy) * CT - (x - cx) * ST) / squash);

  // (per-row settlement, made at bind)
  let R, A, OMEGA, PERIOD, PHASE, LENGTH, STAR_OF, AX, AY, SHORE, m0;
  const clusters = [];

  const role = (x, y) => (spiral ? SPIRAL : lake && inPolygon(lake, x, y) ? WATER : STILL);

  const skylineY = x => {
    const line = spec.skyline;
    if (!(line?.length > 1)) return Math.min(spec.line * 720, 720) * 0.6;
    let j = 1;
    while (j < line.length - 1 && x > line[j][0]) j++;
    const [x0, y0] = line[j - 1], [x1, y1] = line[j];
    return y0 + (y1 - y0) * clamp((x - x0) / (x1 - x0 || 1), 0, 1);
  };

  // (real stars: small bright clusters, well above the land, clear of the moon)
  const findStars = () => {
    const n = SW * SH, lum = new Float32Array(n), guided = spec.skyline?.length > 1,
      floor = guided ? 95 : 140, rise = guided ? 18 : 35, moon = spec.moon;
    for (let i = 0, o = 0; i < n; i++, o += 3) lum[i] = rgb[o] * 0.3 + rgb[o + 1] * 0.59 + rgb[o + 2] * 0.11;
    const around = blur(lum, 4), bright = new Uint8Array(n);
    for (let y = 0, i = 0; y < SH; y++)
      for (let x = 0; x < SW; x++, i++) {
        const X = (x + 0.5) * PX, Y = (y + 0.5) * PX;
        bright[i] = lum[i] > floor && lum[i] - around[i] > rise && Y < skylineY(X) - 4 &&
          !(moon && Math.hypot(X - moon[0], Y - moon[1]) < moon[2] * 1.15 + 6) ? 1 : 0;
      }
    for (let start = 0; start < n; start++) {
      if (!bright[start]) continue;
      const stack = [start], cells = [];
      bright[start] = 0;
      let x0 = SW, x1 = 0, y0 = SH, y1 = 0, peak = start;
      while (stack.length) {
        const i = stack.pop(), x = i % SW, y = (i / SW) | 0;
        cells.push(i);
        x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y);
        if (lum[i] > lum[peak]) peak = i;
        for (let dy = -1; dy <= 1; dy++)
          for (let dx = -1; dx <= 1; dx++) {
            const X = x + dx, Y = y + dy, k = Y * SW + X;
            if (X >= 0 && X < SW && Y >= 0 && Y < SH && bright[k]) {
              bright[k] = 0;
              stack.push(k);
            }
          }
      }
      if (cells.length <= 60 && x1 - x0 < 12 && y1 - y0 < 12)
        clusters.push({ cells, peak, contrast: lum[peak] - around[peak] });
    }
    clusters.sort((a, b) => b.contrast - a.contrast);
    clusters.length = Math.min(clusters.length, STARS);
  };

  const bind = (m, rows) => {
    const { HX, HY, TX, TY, LN, SZ, AL, CR, CG, CB, KEY, CL } = rows, CAP = HX.length;
    const add = (x, y, r, g, b, size, len, al, c) => {
      HX[m] = x; HY[m] = y; TX[m] = 1; TY[m] = 0; SZ[m] = size; LN[m] = len; AL[m] = al;
      CR[m] = r; CG[m] = g; CB[m] = b; KEY[m] = markKey(m); CL[m] = c;
      m++;
    };
    m0 = m;
    if (spiral) {
      // (the disc runs past the frame: paint it there too, mirrored, so nothing turns in as a hole)
      for (let j = 0, laid = 0; laid < EXTEND && j < EXTEND * 40 && m < CAP; j++) {
        const x = -200 + fract(0.19 + j * R2X) * 1360, y = -200 + fract(0.43 + j * R2Y) * 1120;
        if ((x >= 0 && x < 960 && y >= 0 && y < 720) || radius(x, y) > outer) continue;
        // (one for about every 45 px2, as the underpainting lies)
        if (hash(j, 107) > 0.55) continue;
        const o = pixel(x < 0 ? -x : x >= 960 ? 1919 - x : x, y < 0 ? -y : y >= 720 ? 1439 - y : y) * 3,
          k2 = hash(m, 17), a = -0.6 + (hash(m, 29) - 0.5) * 1.3;
        add(x, y, rgb[o], rgb[o + 1], rgb[o + 2], 1.9 + 0.65 * k2, 7 + 7 * k2, 0.92, SPIRAL);
        TX[m - 1] = Math.cos(a);
        TY[m - 1] = Math.sin(a);
        laid++;
      }
      const painted = m;
      R = new Float32Array(CAP); A = new Float32Array(CAP); OMEGA = new Float32Array(CAP);
      PERIOD = new Float32Array(CAP); PHASE = new Float32Array(CAP); LENGTH = new Float32Array(CAP);
      for (let i = 0; i < painted; i++) {
        if (CL[i] !== SPIRAL) continue;
        const px = HX[i] - cx, py = HY[i] - cy,
          ex = px * CT + py * ST, ey = (py * CT - px * ST) / squash,
          r = Math.hypot(ex, ey),
          broad = i < BROAD || i >= m0,
          traveller = !broad && LN[i] > 3 && hash(i, 101) < 0.04;
        R[i] = r;
        A[i] = Math.atan2(ey, ex);
        // (angle swept a second: quicker at the core, slower but never stopped far out)
        OMEGA[i] = Math.abs(spin) * 1.15 * clamp((180 / Math.max(r, 1)) ** 0.6, 0.5, 1.9) *
          (1 - 0.75 * smooth(outer * 0.86, outer * 1.2, r)) * (0.88 + 0.24 * hash(i, 131));
        // (short runs for the broad paint, long ones for the few travellers)
        PERIOD[i] = traveller ? 8 + 4 * hash(i, 127) : broad ? 4.6 + 1.4 * hash(i, 127) : 5 + 3 * hash(i, 127);
        // (all start in sight, at home, and none hands off in the first two seconds)
        PHASE[i] = 0.2 + 0.3 * hash(i, 103);
        LENGTH[i] = LN[i] * (traveller ? 1.9 : 1);
      }
      // (far stars: tiny, unturning, in the dark beyond the arms)
      for (let j = 0, laid = 0; laid < FLECKS && j < FLECKS * 40 && m < CAP; j++) {
        const x = fract(0.27 + j * R2X) * 960, y = fract(0.59 + j * R2Y) * 720, o = pixel(x, y) * 3;
        if (radius(x, y) < outer * 0.45 || rgb[o] * 0.3 + rgb[o + 1] * 0.59 + rgb[o + 2] * 0.11 > 90) continue;
        add(x, y, 214, 226, 250, 0.5 + 0.5 * hash(j, 109), 0.8, 0.8, FLECK);
        laid++;
      }
    } else if (stars) {
      findStars();
      const map = new Int16Array(SW * SH);
      clusters.forEach((c, j) => {
        for (const i of c.cells)
          for (let dy = -SW; dy <= SW; dy += SW)
            for (let dx = -1; dx <= 1; dx++) if (i + dy + dx >= 0 && i + dy + dx < map.length) map[i + dy + dx] = j + 1;
      });
      STAR_OF = new Int16Array(CAP); AX = new Float32Array(CAP); AY = new Float32Array(CAP);
      SHORE = new Float32Array(CAP);
      for (let i = 0; i < m; i++) {
        if (CL[i] === STILL) STAR_OF[i] = map[pixel(HX[i], HY[i])];
        if (CL[i] !== WATER) continue;
        const d = shoreDistance(lake, HX[i], HY[i]), ax = Math.min(3.5, d * 0.45), ay = Math.min(1.3, d * 0.3),
          slope = (hash(i, 113) - 0.5) * 0.12, ux = Math.cos(slope), uy = Math.sin(slope);
        let half = LN[i] / 2;
        const fits = () => [-1, 1].every(e => [-ax, ax].every(x => [-ay, ay].every(y =>
          inPolygon(lake, HX[i] + x + e * half * ux, HY[i] + y + e * half * uy))));
        while (half > 0.3 && !fits()) half *= 0.6;
        LN[i] = half > 0.3 ? half * 2 : 0;
        TX[i] = ux; TY[i] = uy; AX[i] = ax; AY[i] = ay; SHORE[i] = d;
      }
      // (one mark on each real star itself, so none is too small to twinkle)
      clusters.forEach((c, j) => {
        if (m >= CAP) return;
        const o = c.peak * 3;
        add(((c.peak % SW) + 0.5) * PX, (((c.peak / SW) | 0) + 0.5) * PX, rgb[o], rgb[o + 1], rgb[o + 2],
          clamp(0.8 + Math.sqrt(c.cells.length) * 0.3, 1, 2.8), 0.8, 0.96, STAR);
        STAR_OF[m - 1] = j + 1;
      });
    }
    return m;
  };

  // (write the pose of one owned mark into out)
  const pose = (i, t, rows, out) => {
    const { HX, HY, TX, TY, LN, SZ, AL, CR, CG, CB, KEY, CL } = rows, c = CL[i], k = KEY[i];
    out.x = HX[i]; out.y = HY[i]; out.dx = TX[i] * LN[i]; out.dy = TY[i] * LN[i];
    out.r = CR[i]; out.g = CG[i]; out.b = CB[i]; out.size = SZ[i]; out.al = AL[i];
    out.calm = lanterns ? 0.18 : 0.15;
    if (c === SPIRAL) {
      // (a short run down a log spiral from and past its home, unseen as it goes back to begin again)
      const ph = fract(PHASE[i] + t / PERIOD[i]), turn = OMEGA[i] * PERIOD[i] * (ph - PHASE[i]),
        r = R[i] * Math.exp(-pitch * turn), a = A[i] + way * turn, co = Math.cos(a), si = Math.sin(a),
        ex = r * co, ey = r * squash * si,
        // (the path's tangent here, pointing the way it goes)
        ux = -pitch * co - way * si, uy = -pitch * si + way * co,
        len = LENGTH[i] / Math.hypot(ux, uy), vx = ux * len, vy = uy * len * squash;
      if (OMEGA[i] > 0) out.al *= smooth(0, 0.18, ph) * smooth(0, 0.18, 1 - ph);
      out.x = cx + ex * CT - ey * ST;
      out.y = cy + ex * ST + ey * CT;
      out.dx = vx * CT - vy * ST;
      out.dy = vx * ST + vy * CT;
      out.calm = 0.12;
    } else if (c === FLECK) {
      out.al *= 0.2 + 0.8 * (0.5 + 0.5 * Math.sin(t * (0.35 + 0.5 * k) + k * 63)) ** 3;
      out.calm = 0;
    } else if (c === WATER) {
      // (ripples along the surface, stilling toward the banks)
      const x = HX[i], y = HY[i], near = smooth(0, 14, SHORE[i]),
        glint = Math.max(0, Math.sin(x * 0.09 + y * 0.31 - t * 2.1 + k * 2)) ** 3 * near,
        light = glint * (CR[i] + CG[i] + CB[i] > 300 ? 34 : 12);
      out.x += AX[i] * Math.sin(x * 0.045 + y * 0.21 - t * 1.35);
      out.y += AY[i] * Math.sin(x * 0.06 + y * 0.13 + t * 1.7 + k);
      out.r += light; out.g += light; out.b += light * 0.8;
      out.size *= 0.75 + 0.25 * near;
      out.calm = 0;
    } else if (STAR_OF?.[i]) {
      const j = STAR_OF[i], p = hash(j, 137) * 6.283, q = hash(j, 139) * 6.283,
        tw = 0.5 + 0.3 * Math.sin(t * (0.7 + 1.6 * hash(j, 149)) + p) +
          0.2 * Math.sin(t * (1.9 + 2.3 * hash(j, 151)) + q),
        light = 70 * (tw - 0.5), warm = (hash(j, 157) - 0.5) * 40 * tw;
      out.r += light + warm; out.g += light; out.b += light - warm;
      out.size *= 0.75 + 0.55 * tw;
      out.al *= 0.65 + 0.35 * tw;
    }
  };

  return {
    rows: spiral ? EXTEND + FLECKS : stars ? STARS : 0,
    owns: spiral ? c => c === SPIRAL || c === FLECK : c => c === STILL || c === WATER || c === STAR,
    role, bind, pose
  };
}
