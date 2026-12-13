/* The quiet air: existing painted dabs, bound once and posed by time. Page px 960 x 720, y down.
   Eddies turn every mark of one streamline by the same angle, so density holds and nothing shears;
   their soft edge is a thinning share of marks that join the turn, not a slower turn. */
const PAINT = 44000, FINE_FROM = 13000, CLOUD = 13, SKYBED = 14, GLOW = 6;
const EDGE = 1.15, CORE = 0.7, SAMPLES = 32, CELL = 24, GW = 41, GH = 31, FINE_CELL = 8, FW = 120, FH = 90;
const EDDY = 1, AIR = 2, RAY = 3, MIST = 4, HELD = 5;
const TAU = Math.PI * 2;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const smooth = (a, b, v) => {
  const u = clamp((v - a) / (b - a), 0, 1);
  return u * u * (3 - 2 * u);
};
const fract = v => v - Math.floor(v);
const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};
const lineAt = (line, x) => {
  let j = 1;
  while (j < line.length - 1 && x > line[j][0]) j++;
  const [x0, y0] = line[j - 1], [x1, y1] = line[j] ?? line[j - 1];
  return x1 > x0 ? y0 + (y1 - y0) * clamp((x - x0) / (x1 - x0), 0, 1) : y0;
};

export function atmosphere(config, rows, count) {
  const { HX, HY, CL, CR, CG, CB, KEY } = rows,
    { ridge = [], eddies = [], mist, sun, protect = [], night = false, skybedOnly = false } = config,
    drift = config.drift ?? 3,
    bound = new Uint8Array(count), kind = new Uint8Array(count), eddy = new Uint16Array(count),
    end = Math.min(count, PAINT);

  const covered = (x, y) => protect.some(p => inPolygon(p, x, y));
  const inSky = (x, y) => ridge.length > 1 && y < lineAt(ridge, x);
  const rho = (e, x, y) => Math.hypot((x - e[0]) / e[2], (y - e[1]) / e[3]);
  const lumOf = i => CR[i] * 0.3 + CG[i] * 0.59 + CB[i] * 0.11;
  const sunDistance = (x, y) => (sun ? Math.hypot(x - sun[0], y - sun[1]) / sun[2] : Infinity);

  // (does the whole streamline through this mark stay in open sky?)
  const clear = (j, r) => {
    const [cx, cy, rx, ry] = eddies[j];
    for (let s = 0; s < SAMPLES; s++) {
      const a = (s / SAMPLES) * TAU, x = cx + rx * r * Math.cos(a), y = cy + ry * r * Math.sin(a);
      if (x < 0 || x > 960 || y < 0 || y > 720 || !inSky(x, y + 2) || covered(x, y) || sunDistance(x, y) < 2.2)
        return false;
      for (let k = 0; k < j; k++) if (rho(eddies[k], x, y) < EDGE) return false;
    }
    return true;
  };

  // (how light the picture is, coarsely: mist may only travel over light pigment)
  let light = null;
  if (mist) {
    const sum = new Float32Array(FW * FH), n = new Uint16Array(FW * FH);
    for (let i = 0; i < end; i++) {
      const c = clamp((HY[i] / FINE_CELL) | 0, 0, FH - 1) * FW + clamp((HX[i] / FINE_CELL) | 0, 0, FW - 1);
      sum[c] += lumOf(i);
      n[c]++;
    }
    light = sum.map((v, c) => (n[c] ? v / n[c] : 0));
  }
  const height = mist?.height ?? 120, speed = mist?.speed ?? 5, floor = mist?.floor,
    x0 = floor?.[0][0], x1 = floor?.[floor.length - 1][0];
  const TRAVEL = 56;
  const mistPath = (x, y) => {
    for (let dx = -TRAVEL / 2; dx <= TRAVEL / 2; dx += FINE_CELL) {
      const X = x + dx, Y = y + lineAt(floor, X) - lineAt(floor, x);
      if (X < x0 || X > x1 || X < 0 || X >= 960 || Y < 0 || Y >= 720 || covered(X, Y) || inSky(X, Y) ||
        light[((Y / FINE_CELL) | 0) * FW + ((X / FINE_CELL) | 0)] < 140) return false;
    }
    return true;
  };

  // (the sky's own colour from place to place, so a turning mark keeps the painting's gradient)
  const grid = new Float32Array(GW * GH * 3), weight = new Uint16Array(GW * GH);

  for (let i = 0; i < end; i++) {
    const c = CL[i], x = HX[i], y = HY[i];
    if (c === CLOUD || (c >= 10 && c <= 12) || c >= 15 || (skybedOnly && c !== SKYBED)) continue;
    if (covered(x, y) || (night && (c === GLOW || lumOf(i) > 170))) continue;
    const d = sunDistance(x, y);
    if (!night && d <= 1) kind[i] = HELD;
    else if (!night && d < 2.2 && CR[i] > 170 && CG[i] > 120 && CR[i] - CB[i] > 40) kind[i] = RAY;
    else if (inSky(x, y)) {
      kind[i] = AIR;
      let best = -1, r = EDGE;
      for (let j = 0; j < eddies.length; j++) {
        const q = rho(eddies[j], x, y);
        if (q < r) { r = q; best = j; }
      }
      if (best >= 0 && fract(KEY[i] * 61.803) < 1 - smooth(CORE, EDGE, r) && clear(best, r)) {
        kind[i] = EDDY;
        eddy[i] = best;
      }
      const g = clamp(Math.round(y / CELL), 0, GH - 1) * GW + clamp(Math.round(x / CELL), 0, GW - 1);
      grid[g * 3] += CR[i];
      grid[g * 3 + 1] += CG[i];
      grid[g * 3 + 2] += CB[i];
      weight[g]++;
    } else if (mist && x >= x0 && x <= x1 && y <= lineAt(floor, x) + 12) {
      const f = lineAt(floor, x);
      kind[i] = i >= FINE_FROM && y >= f - height && lumOf(i) > 150 && fract(KEY[i] * 37.17) < 0.35 &&
        mistPath(x, y) ? MIST : HELD;
    } else continue;
    bound[i] = 1;
  }
  for (let g = 0; g < GW * GH; g++)
    if (weight[g]) for (let k = 0; k < 3; k++) grid[g * 3 + k] /= weight[g];

  // (bilinear over the filled cells only, left in pr, pg, pb; false where there is no sky at all)
  let pr = 0, pg = 0, pb = 0;
  const skyColour = (x, y) => {
    const px = clamp(x / CELL, 0, GW - 1.001), py = clamp(y / CELL, 0, GH - 1.001),
      i = px | 0, j = py | 0, u = px - i, v = py - j;
    let total = 0;
    pr = pg = pb = 0;
    for (let q = 0; q < 4; q++) {
      const g = (j + (q >> 1)) * GW + i + (q & 1), w = ((q & 1) ? u : 1 - u) * ((q >> 1) ? v : 1 - v);
      if (!weight[g]) continue;
      pr += grid[g * 3] * w;
      pg += grid[g * 3 + 1] * w;
      pb += grid[g * 3 + 2] * w;
      total += w;
    }
    if (!total) return false;
    pr /= total;
    pg /= total;
    pb /= total;
    return true;
  };

  let now = 0, last = null, clock = 0, gain = 1, drawnAt = null, boat = null;
  // (the clock gathers gain, so a change of breeze never jumps anything; time run back starts again)
  function begin(t, env = {}) {
    gain = env.gain ?? 1;
    drawnAt = env.drawnAt ?? null;
    boat = env.boat ?? null;
    clock = last === null || t < last ? t * gain : clock + (t - last) * gain;
    now = last = t;
  }

  function pose(i, out) {
    if (!bound[i]) return;
    const x = HX[i], y = HY[i], k = kind[i];
    out.bend = 0;
    out.calm = 0.1;
    if (k === HELD) {
      out.calm = 0.05;
      return;
    }
    if (k === EDDY) {
      const e = eddies[eddy[i]], cx = e[0], cy = e[1], rx = e[2], ry = e[3], a = e[4] * clock,
        co = Math.cos(a), si = Math.sin(a), u = (x - cx) / rx, v = (y - cy) / ry,
        X = cx + rx * (u * co - v * si), Y = cy + ry * (u * si + v * co);
      // (the stroke turns with its streamline and keeps its length)
      const du = out.dx / rx, dv = out.dy / ry, tx = rx * (du * co - dv * si), ty = ry * (du * si + dv * co),
        scale = Math.hypot(out.dx, out.dy) / (Math.hypot(tx, ty) || 1);
      out.dx = tx * scale;
      out.dy = ty * scale;
      out.x = X;
      out.y = Y;
      if (skyColour(x, y)) {
        const r0 = pr, g0 = pg, b0 = pb;
        if (skyColour(X, Y)) {
          out.r += 0.7 * (pr - r0);
          out.g += 0.7 * (pg - g0);
          out.b += 0.7 * (pb - b0);
        }
      }
    } else if (k === AIR) {
      // (neighbours share a phase: a slow breath of air, never a shimmer)
      const a = 0.35 * clock + x * 0.011 + y * 0.013, much = drift * 0.35 * Math.min(1, gain);
      out.x = x + much * Math.cos(a);
      out.y = y + much * 0.5 * Math.sin(a);
    } else if (k === RAY) {
      const dx = x - sun[0], dy = y - sun[1], d = Math.hypot(dx, dy) || 1,
        wave = Math.sin(TAU * ((d - sun[2]) / 42 - clock / 4.5) + 0.8 * Math.sin(3 * Math.atan2(dy, dx))),
        much = Math.min(1, gain), push = 2.8 * wave * much, long = 1 + 0.35 * wave * much,
        lit = 7 * Math.max(0, wave) * much;
      out.x = x + (dx / d) * push;
      out.y = y + (dy / d) * push;
      out.dx *= long;
      out.dy *= long;
      out.r += lit;
      out.g += lit;
    } else {
      const p = fract((clock * speed) / TRAVEL + KEY[i] * 7.31), X = x + (p - 0.5) * TRAVEL,
        f = lineAt(floor, x), high = clamp((f - y) / height, 0, 1), here = Math.sin(Math.PI * p);
      out.x = X;
      out.y = y + lineAt(floor, X) - f + 1.5 * high * p;
      // (low air stays condensed; higher up it forms and evaporates. Every wisp is born and dies unseen)
      out.opacity *= smooth(0, 0.25, here) * (1 - 0.6 * high * (1 - here));
      out.size *= 1 + 0.2 * (1 - high) * here;
    }
    if (drawnAt && k === AIR) out.x += 1.5 * gain * drawnAt(x, y);
    if (boat) out.y += boat.swell(x, y);
  }

  return { bound, begin, pose };
}
