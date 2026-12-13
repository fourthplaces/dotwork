// Very slow rolling waves shared by the living painting (cape, meadow, canopy, clouds).
// Pure, deterministic, allocation-free while sampling. Inputs are centred page coords
// (y down) with px = hw / 480; every term runs at an integer harmonic of `period`
// (12 s → 6 s → 4 s …), so motion loops exactly with continuous velocity.
// Each method overwrites out[0], out[1] (page-unit deltas, or radians for meadow) and
// returns out. Wind strength is the caller's concern.

const TAU = Math.PI * 2;
const sat = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
const smooth = (a, b, v) => { const k = sat((v - a) / (b - a)); return k * k * (3 - 2 * k); };

export function waves(hw, period = 12) {
  const px = hw / 480, w = TAU / period;
  const CAPE_LEN = 165;             // neck → hem, px
  const CAPE_K = (w * 4) / CAPE_LEN; // crest runs neck → hem in ~4 s
  const CLUMP = TAU / 70;           // ~35 px clumps (half-wavelength), per px

  // broad diagonal bands, crests travelling right → left; [-1, 1]
  const swell = (x, y, t, lag = 0) => {
    const xr = x / hw, yr = y / hw;
    const a = w * t - lag + TAU * (xr + 0.45 * yr) + 0.5 * Math.sin(TAU * 0.8 * yr + w * t);
    const b = 2 * w * t - lag + TAU * (1.6 * xr - 0.3 * yr) + 1.1;
    return (Math.sin(a) + 0.35 * Math.sin(b)) / 1.35;
  };

  return {
    swell,

    // Slow travelling billow; collar pinned, soft taper at the torso seam, the free edge
    // (side of the seam away from the neck) rolls widest. Mirrors when seam > neckX.
    cape(x, y, t, neckX, neckY, seam, out) {
      const dir = seam < neckX ? -1 : 1;
      const dx = (x - neckX) / px, dy = (y - neckY) / px;
      const d = Math.sqrt(dx * dx + dy * dy);
      const pin = smooth(0.03, 1, d / CAPE_LEN);
      const o = ((x - seam) * dir) / px;            // px outward from the seam
      const att = 0.2 + 0.8 * smooth(-40, 20, o);   // soft attachment near the torso
      const edge = smooth(0, 100, o);
      const p1 = w * t - CAPE_K * d, p2 = 2 * w * t - 1.6 * CAPE_K * d + 0.7;
      const mH = pin * att * (0.35 + 0.65 * edge), mV = pin * att * (0.3 + 0.7 * edge);
      out[0] = dir * 10 * px * mH * (Math.cos(p1) + 0.35 * Math.cos(p2));
      out[1] = -14.5 * px * mV * (Math.sin(p1) + 0.35 * Math.sin(p2));
      return out;
    },

    // [baseAngle, tipExtraAngle] radians; sign follows swell, tip lags slightly (whip).
    meadow(x, y, t, out) {
      out[0] = 0.3 * swell(x, y, t);
      out[1] = 0.19 * swell(x, y, t, 0.6);
      return out;
    },

    // Shared slow roll plus smooth independent ~35 px clump jiggle. reach 0 → ~2.5 px,
    // reach 1 → ~5.5 px. `group` shifts clump phases (golden angle).
    canopy(x, y, t, group, reach, out) {
      const X = x / px, Y = y / px, g = group * 2.39996;
      const amp = (2.5 + 3 * sat(reach)) * px;
      const r = w * t + TAU * 0.8 * (x / hw) + 0.6 * (y / hw);
      const cx = CLUMP * X, cy = CLUMP * Y;
      const jx = Math.sin(0.9 * cx + 0.4 * cy + 3 * w * t + g) * Math.cos(0.7 * cy - 0.3 * cx + 2 * w * t + 1.3 * g);
      const jy = Math.sin(0.8 * cy - 0.5 * cx + 2 * w * t + 0.7 * g) * Math.cos(0.6 * cx + 0.2 * cy + 3 * w * t + 2.1 * g);
      out[0] = amp * (0.55 * Math.sin(r) + 0.4 * jx);
      out[1] = amp * (0.3 * Math.sin(r + 1.2) + 0.25 * jy);
      return out;
    },

    // Broad orbital curl, 12–18 px horizontal, 5–9 px vertical, phase varies over the sky.
    cloud(x, y, t, out) {
      const xr = x / hw, yr = y / hw;
      const s = Math.sin(2.2 * xr + 0.7), c = Math.cos(3.1 * yr - 1.1 * xr);
      const ph = w * t + 1.7 * s + 1.3 * c;
      out[0] = (15 + 3 * s) * px * Math.cos(ph);
      out[1] = (7 + 2 * c) * px * Math.sin(ph);
      return out;
    },
  };
}
