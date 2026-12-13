/* ============================================================
   RAINBOW: the dabs that paint the arc become a slow mist of droplets.

   Pure: no DOM, no new rows, nothing allocated per mark. The colour order comes from the primary
   bow of a spherical drop (Snell's law, one internal reflection); the artist's yellow guide says
   where it sits, the artist's width how wide it is (the angles are stretched to fit the painting).
   Every motion is a closed function of t, so any seek gives the same picture.
   ============================================================ */

const TAU = Math.PI * 2;
const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const smooth = (lo, hi, v) => {
  const t = clamp((v - lo) / (hi - lo), 0, 1);
  return t * t * (3 - 2 * t);
};

/** radius (radians, from the antisolar point) of the primary bow for refractive index n */
export function rainbowAngle(n) {
  const i = Math.acos(Math.sqrt((n * n - 1) / 3));
  return 4 * Math.asin(Math.sin(i) / n) - 2 * i;
}

// water from red to blue: refractive index, and a gouache pigment (0..1) rather than a pure spectrum
const BANDS = [
  [1.3311, 0.80, 0.29, 0.23], // red
  [1.3322, 0.91, 0.52, 0.23], // orange
  [1.3334, 0.95, 0.80, 0.36], // yellow
  [1.3352, 0.52, 0.71, 0.45], // green
  [1.3371, 0.28, 0.67, 0.73], // cyan
  [1.3395, 0.27, 0.46, 0.71], // blue
];
const YELLOW = rainbowAngle(1.3334);
const SPREAD = rainbowAngle(BANDS[0][0]) - rainbowAngle(BANDS[5][0]);

// colour across the bow, tabled once. s = px above the yellow guide, in units of width
const LUT_LO = -1, LUT_HI = 0.8, LUT_N = 361;
const LUT = new Float32Array(LUT_N * 3);
for (let k = 0; k < LUT_N; k++) {
  const s = LUT_LO + (LUT_HI - LUT_LO) * k / (LUT_N - 1);
  let sum = 0;
  for (const [n, r, g, b] of BANDS) {
    // 0.75 of the width lies between the red and blue stationary angles
    const at = (rainbowAngle(n) - YELLOW) / SPREAD * 0.75;
    const w = Math.exp(-(((s - at) / 0.085) ** 2)) + 1e-12;
    sum += w;
    LUT[3 * k] += w * r;
    LUT[3 * k + 1] += w * g;
    LUT[3 * k + 2] += w * b;
  }
  for (let c = 0; c < 3; c++) LUT[3 * k + c] /= sum;
}

/** y of an increasing-x polyline, held level past its ends */
function along(line, x) {
  let i = 1;
  while (i < line.length - 1 && line[i][0] < x) i++;
  const [ax, ay] = line[i - 1], [bx, by] = line[i];
  return ay + (by - ay) * clamp((x - ax) / (bx - ax), 0, 1);
}

/** signed distance to the guide (positive above it) and the guide's unit tangent there */
function nearest(line, x, y, out) {
  let best = Infinity;
  for (let i = 1; i < line.length; i++) {
    const [ax, ay] = line[i - 1], dx = line[i][0] - ax, dy = line[i][1] - ay;
    const len = Math.hypot(dx, dy) || 1;
    const u = clamp(((x - ax) * dx + (y - ay) * dy) / (len * len), 0, 1);
    const px = x - ax - dx * u, py = y - ay - dy * u, d = Math.hypot(px, py);
    if (d < best) {
      best = d;
      out.d = dx * py - dy * px <= 0 ? d : -d;
      out.tx = dx / len;
      out.ty = dy / len;
    }
  }
  return out;
}

// smooth value noise on a lattice, 0..1
function hash(i, j) {
  let n = Math.imul(i, 374761393) ^ Math.imul(j, 668265263);
  n = Math.imul(n ^ (n >>> 13), 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
}
function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y);
  const u = smooth(0, 1, x - i), v = smooth(0, 1, y - j);
  const a = hash(i, j), b = hash(i + 1, j), c = hash(i, j + 1), d = hash(i + 1, j + 1);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}

export function rainbow(config, rows, count) {
  const { arc, ridge } = config, width = config.width ?? 105;
  const { HX, HY, CR, CG, CB, KEY, SZ, TX, TY } = rows;
  const bound = new Uint8Array(count);
  const first = arc[0][0], last = arc[arc.length - 1][0];

  // the rows' own units: channels 0..1 or 0..255
  let scale = 1;
  for (let i = 0; i < count; i++)
    if (CR[i] > 1.5 || CG[i] > 1.5 || CB[i] > 1.5) { scale = 255; break; }

  // per mark, found once: offset across the bow, tangent, how much of the bow it is, its floor
  const S = new Float32Array(count), UX = new Float32Array(count), UY = new Float32Array(count),
    MASK = new Float32Array(count), FLOOR = new Float32Array(count), FINE = new Float32Array(count);
  const near = { d: 0, tx: 1, ty: 0 };

  for (let i = 0; i < count; i++) {
    const x = HX[i], y = HY[i];
    if (x < first || x > last) continue;
    nearest(arc, x, y, near);
    const s = near.d / width;
    if (s <= -0.95 || s >= 0.62) continue;
    const length = Math.hypot(TX[i], TY[i]);
    // the lowest skyline under the whole stroke, so a long one cannot hang over a tree
    const reach = length / 2 + 4;
    let top = Math.min(along(ridge, x - reach), along(ridge, x), along(ridge, x + reach));
    for (const [rx, ry] of ridge) if (Math.abs(rx - x) < reach) top = Math.min(top, ry);
    const floor = top - length / 2 - 3;
    if (y >= floor) continue;

    bound[i] = 1;
    S[i] = s;
    UX[i] = near.tx;
    UY[i] = near.ty;
    FLOOR[i] = floor;
    FINE[i] = 1 - smooth(5, 16, SZ[i]);
    // soft on both edges of the band, at the ends of the arc and toward the land
    MASK[i] = smooth(-0.95, -0.55, s) * (1 - smooth(0.3, 0.62, s))
      * smooth(first, first + 45, x) * (1 - smooth(last - 45, last, x))
      * smooth(0, 22, floor - y);
  }

  let time = 0, wind = 0, strength = 1, drawn = null;
  return {
    bound,
    begin(t, breeze, gain = 1, drawnAt) {
      time = t;
      // bounded, so a gust leans the mist and never carries it off the bow
      wind = clamp((typeof breeze === 'number' ? breeze : breeze?.x ?? breeze?.vx ?? 0) || 0, -1, 1);
      strength = clamp(gain, 0, 1.6);
      drawn = drawnAt ?? null;
    },
    pose(i, out) {
      const x = HX[i], y = HY[i];
      out.x = x;
      out.y = y;
      out.r = CR[i];
      out.g = CG[i];
      out.b = CB[i];
      out.dx = TX[i];
      out.dy = TY[i];
      out.size = 1;
      out.opacity = 1;
      if (!bound[i] || strength === 0) return out;

      const mask = MASK[i], fine = FINE[i], key = KEY[i];
      const hand = drawn ? clamp(drawn(x, y) || 0, -1, 1) : 0;

      // neighbouring drops share a patch phase; each adds a little of its own
      const patch = noise(x / 47, y / 41) * TAU * 1.7;
      const own = hash((key * 100003) | 0, i);
      const fall = time * (0.72 + 0.16 * own) + patch + own * 0.8;
      // sinking: a slow way down and a quicker, small lift back
      const sink = Math.sin(fall + 0.35 * Math.sin(fall));
      const drift = Math.sin(time * 0.43 + patch * 1.3 + own * 1.1);
      const reach = (2.1 + 2.2 * fine) * Math.min(strength, 1.25) * smooth(0, 0.35, mask);
      out.x = x + reach * (0.65 * drift + 0.3 * wind + 0.25 * hand);
      out.y = Math.min(FLOOR[i], y + reach * 0.8 * sink);

      // droplet density: two fields advected down and sideways, read where the drop now is
      const thick = noise((out.x - time * (7 + 5 * wind)) / 58, (out.y - time * 9) / 34);
      const fleck = noise((out.x + time * 4) / 17 + 31, (out.y - time * 13) / 15);
      const dense = smooth(0.2, 0.82, thick);

      // refraction: seen a little off its angle, a drop's colour slides across the bow
      const s = S[i] + 0.05 * (thick - 0.5) * strength + 0.018 * sink * fine;
      const at = clamp((s - LUT_LO) / (LUT_HI - LUT_LO), 0, 1) * (LUT_N - 1);
      const k = Math.min(LUT_N - 2, at | 0), f = at - k;

      // irregular bands of light, and brief small glints on a few fine drops
      const light = 1 + strength * (0.34 * (dense - 0.5) + 0.1 * (fleck - 0.5) + 0.03 * hand);
      const glint = fine * dense * strength * 0.2
        * Math.max(0, Math.sin(time * (1.1 + own) + own * 47 + patch)) ** 12;
      // keeps some of the dab's own colour and value, so the brushwork still reads
      const mix = clamp(mask * (0.48 + 0.3 * dense) * Math.min(1, 0.4 + 0.6 * strength), 0, 0.82);
      const luma = (0.3 * CR[i] + 0.59 * CG[i] + 0.11 * CB[i]) / scale;
      const value = 0.78 + 0.4 * luma;
      const lit = 1 + (light - 1) * mask;

      for (let c = 0; c < 3; c++) {
        const base = (c === 0 ? CR[i] : c === 1 ? CG[i] : CB[i]) / scale;
        const hue = (LUT[3 * k + c] + (LUT[3 * k + 3 + c] - LUT[3 * k + c]) * f) * value;
        let v = (base + (hue - base) * mix) * lit;
        v += (1 - v) * glint * mask;
        // never past the pigment already there, or a soft ceiling short of white
        v = clamp(v, 0, Math.max(base, 0.96)) * scale;
        if (c === 0) out.r = v;
        else if (c === 1) out.g = v;
        else out.b = v;
      }

      // strokes lean toward the arc's run, keeping their own length and direction of travel
      const length = Math.hypot(TX[i], TY[i]);
      const way = TX[i] * UX[i] + TY[i] * UY[i] < 0 ? -1 : 1;
      const lean = 0.45 * mask * Math.min(1, strength);
      let dx = TX[i] + (UX[i] * length * way - TX[i]) * lean;
      let dy = TY[i] + (UY[i] * length * way - TY[i]) * lean;
      const keep = length / (Math.hypot(dx, dy) || 1);
      out.dx = dx * keep;
      out.dy = dy * keep;
      out.size = 1 + mask * strength * (0.09 * (dense - 0.5) + 0.12 * glint);
      // the dab stays solid: opacity barely breathes, so there is no veil
      out.opacity = 1 + mask * strength * 0.07 * (dense - 0.55);
      return out;
    },
  };
}
