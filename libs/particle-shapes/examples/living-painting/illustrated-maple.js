// THE ILLUSTRATED MAPLE: the particles of maple-study.mjs (job.maple), unpacked once and painted
// each frame through the river scene's own dab. The root is pinned and the bark is still; the
// leaf flecks flutter slowly, each its own, and go together a couple of px with the wind where
// their cluster hangs. Nothing is allocated while painting.
const STRIDE = 3, CELL = 56, COLS = 16, ROWS = 12, Z = -0.45;
const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const hash = (i, s) => { const v = Math.sin(i * 12.9898 + s * 78.233) * 43758.5453; return v - Math.floor(v); };

export function illustratedMaple(maple) {
  const src = maple.dabs, n = Math.floor(src.length / STRIDE), F = () => new Float32Array(n),
    x = F(), y = F(), dx = F(), dy = F(), r = F(), g = F(), b = F(), s = F(), a = F(), f = F(),
    rate = F(), phase = F(), leaf = new Uint8Array(n),
    ox = new Float32Array(COLS * ROWS), oy = new Float32Array(COLS * ROWS);
  let top = Infinity, root = -Infinity;
  for (let i = 0; i < n; i++) {
    const p = src[i * 3], c = src[i * 3 + 1], m = src[i * 3 + 2];
    x[i] = (p % 2048) / 2;
    y[i] = Math.floor(p / 2048) / 2;
    r[i] = (c >> 16) & 255; g[i] = (c >> 8) & 255; b[i] = c & 255;
    dx[i] = ((m & 63) - 32) / 2;
    dy[i] = (((m >> 6) & 63) - 32) / 2;
    s[i] = ((m >> 12) & 255) / 100;
    leaf[i] = (m >> 20) & 1;
    a[i] = s[i] > 0.88 ? 0.86 : 0.96; // (the foundation a little thinner than the touches over it)
    rate[i] = 0.5 + 0.9 * hash(i, 41);
    phase[i] = hash(i, 42) * 40;
    if (y[i] < top) top = y[i];
    if (y[i] > root) root = y[i];
  }
  // (how freely a fleck gives: least near the root, most at the crown)
  for (let i = 0; i < n; i++) f[i] = 0.35 + 0.65 * clamp((root - y[i]) / (root - top || 1), 0, 1);

  // windAt(x, y) returns one reused { vx, vy, strength }.
  return function paintIllustration(t, dab, windAt) {
    for (let j = 0, c = 0; j < ROWS; j++)
      for (let i = 0; i < COLS; i++, c++) {
        const cx = (i + 0.5) * CELL, cy = (j + 0.5) * CELL, w = windAt(cx, cy);
        ox[c] = clamp(w.vx * 0.07, -6, 6);
        oy[c] = clamp(w.vy * 0.07, -6, 6);
      }
    for (let i = 0; i < n; i++) {
      // (the bark is still, but for the tiny turn every dab makes)
      if (!leaf[i]) {
        dab(x[i], y[i], r[i], g[i], b[i], s[i], a[i], Z, dx[i], dy[i]);
        continue;
      }
      // (the wind's pull, between the four cell centres about the fleck, so no cell edge shows;
      // and one wave travelling through the canopy, its phase by the fleck's own place)
      const px = x[i], py = y[i], w = f[i], ph = t * rate[i] + phase[i],
        gx = clamp(px / CELL - 0.5, 0, COLS - 1.001), gy = clamp(py / CELL - 0.5, 0, ROWS - 1.001),
        ci = gx | 0, cj = gy | 0, u = gx - ci, v = gy - cj, c = cj * COLS + ci,
        k00 = (1 - u) * (1 - v), k10 = u * (1 - v), k01 = (1 - u) * v, k11 = u * v,
        pullX = ox[c] * k00 + ox[c + 1] * k10 + ox[c + COLS] * k01 + ox[c + COLS + 1] * k11,
        pullY = oy[c] * k00 + oy[c + 1] * k10 + oy[c + COLS] * k01 + oy[c + COLS + 1] * k11,
        swayX = 3.6 * Math.sin(t * 0.7 - px * 0.016 - py * 0.009),
        swayY = 2.5 * Math.cos(t * 0.55 - px * 0.012 + py * 0.007);
      dab(px + w * (pullX + swayX + 1.4 * Math.sin(ph)), py + w * (pullY + swayY + 1.0 * Math.cos(ph * 1.3)),
        r[i], g[i], b[i], s[i], a[i], Z, dx[i], dy[i]);
    }
  };
}
