/* ============================================================
   THE GUIDED RIVER: a waterway told by its two banks, not guessed from its colour.

   Pure. `banks` is [[y, leftX, rightX], ...] in 960 x 720 units, y increasing. The banks are
   smoothed without overshoot, and streamlines holding a fixed fraction of the width are measured
   by arc length, so a mark can travel round every bend at an even pace. Everything is tabled at
   the making: asking allocates nothing.
   ============================================================ */

// (what a guide can say a dab is, beyond the picture field's own kinds)
export const GUIDED = Object.freeze({ TREE: 10, TRUNK: 11, RIVER: 12 });

const LANES = 49, DS = 4;
const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);

const lattice = (i, j, k) => {
  let h = Math.imul(i, 0x27d4eb2d) ^ Math.imul(j, 0x165667b1) ^ Math.imul(k, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  return ((h ^ (h >>> 13)) >>> 0) / 0x100000000;
};
const lerp = (a, b, u) => a + (b - a) * u;

// (smooth patchy noise in [0, 1): neighbours agree, nothing repeats as a wave does)
export const flowNoise = (x, y, z) => {
  const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z),
    a = x - i, b = y - j, c = z - k,
    u = a * a * (3 - 2 * a), v = b * b * (3 - 2 * b), w = c * c * (3 - 2 * c);
  return lerp(
    lerp(lerp(lattice(i, j, k), lattice(i + 1, j, k), u), lattice(i, j + 1, k) * (1 - u) + lattice(i + 1, j + 1, k) * u, v),
    lerp(lerp(lattice(i, j, k + 1), lattice(i + 1, j, k + 1), u),
      lerp(lattice(i, j + 1, k + 1), lattice(i + 1, j + 1, k + 1), u), v),
    w
  );
};

// (how many seconds of its own travel a patch is ahead of or behind the steady current: at most half
// a second either way, and never changing faster than 0.41 s per s, so nothing ever runs upstream)
export const flowSurge = (arc, f, t) => flowNoise(arc / 130, f * 3.5, t / 3.7) - 0.5;

// (monotone cubic through the rows, sampled every unit of y: it never bulges past its points)
const smoothBank = (rows, col, table, y0) => {
  const n = rows.length, sec = [], slope = [];
  for (let k = 0; k < n - 1; k++) sec[k] = (rows[k + 1][col] - rows[k][col]) / (rows[k + 1][0] - rows[k][0]);
  slope[0] = sec[0];
  slope[n - 1] = sec[n - 2];
  for (let k = 1; k < n - 1; k++) {
    const h0 = rows[k][0] - rows[k - 1][0], h1 = rows[k + 1][0] - rows[k][0],
      w0 = 2 * h1 + h0, w1 = h1 + 2 * h0;
    slope[k] = sec[k - 1] * sec[k] <= 0 ? 0 : (w0 + w1) / (w0 / sec[k - 1] + w1 / sec[k]);
  }
  for (let j = 0, k = 0; j < table.length; j++) {
    const y = Math.min(y0 + j, rows[n - 1][0]);
    while (k < n - 2 && y > rows[k + 1][0]) k++;
    const h = rows[k + 1][0] - rows[k][0], u = (y - rows[k][0]) / h, u2 = u * u, u3 = u2 * u;
    table[j] = (2 * u3 - 3 * u2 + 1) * rows[k][col] + (u3 - 2 * u2 + u) * h * slope[k] +
      (3 * u2 - 2 * u3) * rows[k + 1][col] + (u3 - u2) * h * slope[k + 1];
  }
};

const read = (table, at) => {
  const p = clamp(at, 0, table.length - 1), i = Math.min(p | 0, table.length - 2);
  return table[i] + (table[i + 1] - table[i]) * (p - i);
};

export function riverGuide(banks) {
  const y0 = banks[0][0], y1 = banks[banks.length - 1][0], rows = Math.max(2, Math.floor(y1 - y0) + 1),
    L = new Float32Array(rows), R = new Float32Array(rows);
  smoothBank(banks, 1, L, y0);
  smoothBank(banks, 2, R, y0);
  const left = y => read(L, y - y0),
    right = y => read(R, y - y0),
    xAt = (f, y) => {
      const a = left(y);
      return a + f * (right(y) - a);
    };

  // (each lane: arc length from the far end by y, and y again by even steps of arc)
  const arcs = [], ys = [], total = new Float32Array(LANES);
  for (let l = 0; l < LANES; l++) {
    const f = l / (LANES - 1), arc = new Float32Array(rows);
    for (let j = 1; j < rows; j++) arc[j] = arc[j - 1] + Math.hypot(1, xAt(f, y0 + j) - xAt(f, y0 + j - 1));
    const len = arc[rows - 1], even = new Float32Array(Math.ceil(len / DS) + 2);
    for (let k = 0, j = 0; k < even.length; k++) {
      const s = Math.min(len, k * DS);
      while (j < rows - 2 && arc[j + 1] < s) j++;
      even[k] = y0 + j + clamp((s - arc[j]) / (arc[j + 1] - arc[j] || 1), 0, 1);
    }
    arcs[l] = arc;
    ys[l] = even;
    total[l] = len;
  }
  const lane = f => Math.round(clamp(f, 0, 1) * (LANES - 1));
  // (how far x goes for each unit of y, on the streamline at fraction f)
  const slope = (f, y) => (xAt(f, y + 3) - xAt(f, y - 3)) / (clamp(y + 3, y0, y1) - clamp(y - 3, y0, y1) || 1);

  // (the lanes fan out a little coming into a turn, and gather again after it: one signed amount
  // for each y, settled here and blurred wide, so no lane ever jerks sideways)
  let fan = new Float32Array(rows);
  for (let j = 0; j < rows; j++) {
    const y = y0 + j, here = slope(0.5, y);
    fan[j] = Math.min(1, Math.abs(slope(0.5, y + 32) - here)) - Math.min(1, Math.abs(here - slope(0.5, y - 32)));
  }
  for (let pass = 0; pass < 2; pass++) {
    const next = new Float32Array(rows);
    for (let j = 0; j < rows; j++)
      for (let k = -10; k <= 10; k++) next[j] += fan[clamp(j + k, 0, rows - 1)] / 21;
    fan = next;
  }

  // WHERE THE CURRENT CARRIES a mark of lane fraction f, at arc s and time t: written into `out`.
  // y only grows with s, and x always stays inside the banks.
  const current = (f, s, t, out) => {
    const l = lane(f),
      y = clamp(read(ys[l], clamp(s, 0, total[l]) / DS), y0 + 0.01, y1 - 0.01),
      a = left(y), w = right(y) - a, rim = Math.min(0.2, 3 / w),
      // (loose eddies carried downstream, changing as they go, dying away toward the banks)
      drift = Math.min(0.02, 5 / w) * 4 * f * (1 - f) *
        (2 * flowNoise((s - 26 * t) / 85, f * 3, t / 8) - 1),
      // (the fan: at most 2 px, toward either bank, and nothing at the banks or in mid-stream.
      // 5.196 brings the peak of the odd cubic to one)
      spread = 2 * read(fan, y - y0) * 5.196 * (2 * f - 1) * f * (1 - f),
      g = clamp(f + drift + spread / w, rim, 1 - rim);
    out.x = a + g * w;
    out.y = y;
    return out;
  };

  return {
    y0,
    y1,
    left,
    right,
    xAt,
    inside: (x, y) => y >= y0 && y <= y1 && x > left(y) && x < right(y),
    lane,
    length: l => total[l],
    arc: (l, y) => read(arcs[l], y - y0),
    yAt: (l, s) => read(ys[l], s / DS),
    slope,
    current
  };
}
