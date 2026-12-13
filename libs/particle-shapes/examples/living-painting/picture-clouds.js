/* ============================================================
   THE PICTURE'S CLOUDS: one cloud bank that really travels, over a sky painted blue behind it.

   Pure: no DOM. Opt in with spec.clouds = { ridge: [[x, y], ...], speed, blue, z, contrast },
   geometry in 320 x 240 (homes / 3). ridge: the visible skyline, x increasing, held level past its
   ends. blue: clear sky at the top, the middle and the horizon (the ridge's lowest point).
   contrast: B - R at or above which a place is clear sky; at half of it or less, it is cloud.
   roll (1): how strongly the bank billows as it goes. clearance (0, page px): how far above the
   ridge dark or green low-blue pigment is taken for foreground, never for cloud.

   Above the ridge each dab becomes CLOUD (its own illustration colour, carried left to right) or
   SKYBED (blue, spread evenly anew, so no shape of the old cloud is left), and more bed is laid under
   everything, so nothing opens as a cloud leaves.
   ============================================================ */
export const CLOUD = 13, SKYBED = 14;
/** the bank's period is the page plus PAD either side, so a dab only ever wraps out of sight */
export const PAD = 40, PERIOD = 960 + 2 * PAD;
/** the most extra rows: the bed under everything, and the paint that joins the bank's two ends */
export const BED_CAP = 12000, SEAM_CAP = 8000;
export const CLOUD_Z = 0.38, BED_Z = 0.45;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  };

/** rgb: sw x sh samples of the 960 x 720 page. blur(field, radius): the picture's own box blur. */
export function cloudSky(rgb, cfg, sw, sh, blur) {
  const ridge = cfg.ridge, blue = cfg.blue, contrast = cfg.contrast ?? 70, px = 960 / sw;
  // (the skyline, one height a page pixel)
  const sky = new Float32Array(961);
  let horizon = 1, area = 0;
  for (let x = 0, j = 1; x <= 960; x++) {
    const gx = x / 3;
    while (j < ridge.length - 1 && gx > ridge[j][0]) j++;
    const [x0, y0] = ridge[j - 1] ?? ridge[0], [x1, y1] = ridge[j] ?? ridge[0],
      u = x1 > x0 ? clamp((gx - x0) / (x1 - x0), 0, 1) : 0;
    sky[x] = clamp((y0 + (y1 - y0) * u) * 3, 0, 720);
    horizon = Math.max(horizon, sky[x]);
    if (x < 960) area += sky[x];
  }
  const line = x => sky[x <= 0 ? 0 : x >= 960 ? 960 : x | 0];

  // (cloud by its chroma, then only where its neighbours agree: a lone sparkle is not a cloud)
  const own = new Float32Array(sw * sh), mask = new Float32Array(sw * sh);
  // (near the skyline only, if asked: a tree top or a roof standing above it, and its soft edge)
  const clearance = cfg.clearance ?? 0, fore = new Uint8Array(sw * sh);
  if (clearance > 0)
    for (let y = 0, i = 0; y < sh; y++)
      for (let x = 0; x < sw; x++, i++) {
        const edge = line(x * px), r = rgb[i * 3], g = rgb[i * 3 + 1], b = rgb[i * 3 + 2];
        if (y * px >= edge || y * px < edge - clearance || b - r >= contrast) continue;
        if (r * 0.3 + g * 0.59 + b * 0.11 >= 130 && !(g > r && g > b)) continue;
        for (let v = Math.max(0, y - 1); v <= Math.min(sh - 1, y + 1); v++)
          for (let u = Math.max(0, x - 1); u <= Math.min(sw - 1, x + 1); u++) fore[v * sw + u] = 1;
      }
  for (let y = 0, i = 0; y < sh; y++)
    for (let x = 0; x < sw; x++, i++) {
      if (y * px >= line(x * px) || fore[i]) continue;
      mask[i] = 1;
      own[i] = smooth(0, 1, (contrast - (rgb[i * 3 + 2] - rgb[i * 3])) / (contrast * 0.5));
    }
  const near = blur(own, 3), of = blur(mask, 3);

  return {
    line,
    area,
    horizon,
    speed: cfg.speed ?? 8,
    roll: cfg.roll ?? 1,
    /** -1 for foreground at the skyline, 0 for clear sky, else how deep in the cloud (0..1] */
    member(x, y) {
      const i = Math.min(sh - 1, (y / px) | 0) * sw + Math.min(sw - 1, (x / px) | 0),
        s = of[i] > 0 ? near[i] / of[i] : 0;
      if (fore[i]) return -1;
      return s >= 0.55 || (own[i] >= 0.5 && s >= 0.3) ? Math.max(0.01, smooth(0.3, 0.75, s)) : 0;
    },
    /** channel ch of the clear sky at height y */
    blue(y, ch) {
      const u = clamp(y / horizon, 0, 1) * 2, j = u < 1 ? 0 : 1;
      return blue[j][ch] + (blue[j + 1][ch] - blue[j][ch]) * (u - j);
    },
    /** where on the page a bank position shows, -PAD .. 960 + PAD */
    wrap: u => ((((u + PAD) % PERIOD) + PERIOD) % PERIOD) - PAD,
  };
}
