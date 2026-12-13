/* ============================================================
   THE PASSING BREEZE: one invisible gust that crosses the painting, left to right, and rests.

   Pure: no DOM, no randomness, no memory. Any (x, y, t) may be asked in any order, and asking
   allocates nothing. Design space 960 x 720, y down.
   ============================================================ */

// (seconds: when the crest is at the upper left, how much later at the foot, how long it lasts)
const LEAD = 1, FALL = 1.7, HALF = 1.5;

const ease = u => (u <= 0 ? 0 : u >= 1 ? 1 : u * u * (3 - 2 * u)),
  mod = (v, m) => ((v % m) + m) % m;

/** config: { crossing: seconds over the width, period: seconds from one gust to the next } */
export function passingBreeze(config = {}) {
  const crossing = config.crossing ?? 6, period = Math.max(config.period ?? 13, HALF * 2);
  // (when the crest reaches a place: a gently scalloped front, leaning back toward the foot)
  const arrival = (x, y) =>
    LEAD + (crossing * x) / 960 + (FALL * y) / 720 + 0.14 * Math.sin(y * 0.021) * Math.cos(x * 0.006);
  /** seconds since the latest crest reached (x, y), 0 .. period */
  const since = (x, y, t) => mod(t - arrival(x, y), period);
  /** 0 calm .. 1 crest; lag: seconds by which this thing answers late */
  const sample = (x, y, t, lag = 0) => {
    const u = mod(t - lag - arrival(x, y) + period / 2, period) - period / 2;
    return ease(1 - Math.abs(u) / HALF);
  };
  return { sample, arrival, since, period };
}
