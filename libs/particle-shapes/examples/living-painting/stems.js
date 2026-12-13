/* ============================================================
   GROUPED STALKS: a large wheat head is many small dabs, so the whole cluster is carried together.

   Pure: no DOM, no randomness. A stalk is [rootX, rootY, jointX, jointY, tipX, tipY] in 960 x 720,
   y down. Each mark is bound once; each frame only the stalks' joints and tips are asked anew.
   ============================================================ */

// (px from the axis: wholly held within, not at all beyond)
const HELD = 16, REACH = 42;
// (how late the joint answers the gust, and how much later again the tip)
const LAG = 0.15, AFTER = 0.35;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  };

export function groupedStalks(stems, breeze) {
  const N = stems.length,
    jx = new Float32Array(N), jy = new Float32Array(N), tx = new Float32Array(N), ty = new Float32Array(N);

  /** the stalk that holds (x, y) most: { stem, weight 0..1, along 0 root .. 0.5 joint .. 1 tip }, or null */
  const bind = (x, y) => {
    let best = null;
    for (let s = 0; s < N; s++) {
      const p = stems[s];
      let near = Infinity, along = 0;
      for (let k = 0; k < 2; k++) {
        const ax = p[k * 2], ay = p[k * 2 + 1], bx = p[k * 2 + 2] - ax, by = p[k * 2 + 3] - ay,
          v = clamp(((x - ax) * bx + (y - ay) * by) / (bx * bx + by * by || 1), 0, 1),
          d = Math.hypot(x - ax - bx * v, y - ay - by * v);
        if (d < near) {
          near = d;
          along = (k + v) / 2;
        }
      }
      const weight = (1 - smooth(HELD, REACH, near)) * smooth(0.05, 0.5, along);
      if (weight > (best?.weight ?? 0)) best = { stem: s, weight, along };
    }
    return best;
  };

  /** drawnAt(x, y): the drawn wind's say there, -1 .. 1 */
  const begin = (t, gain, drawnAt) => {
    for (let s = 0; s < N; s++) {
      const [, , ax, ay, bx, by] = stems[s],
        long = clamp(Math.hypot(bx - ax, by - ay) / 80, 0.4, 1),
        // (a tip higher up would be reached sooner by the slanting front: it waits for its joint)
        wait = LAG + AFTER + Math.max(0, breeze.arrival(ax, ay) - breeze.arrival(bx, by)),
        low = gain * breeze.sample(ax, ay, t, LAG),
        high = gain * breeze.sample(bx, by, t, wait),
        ph = ax * 0.013 + ay * 0.007, drawn = drawnAt(bx, by);
      jx[s] = long * (2.8 * low + 0.35 * Math.sin(t * 1.25 + ph) + 0.7 * drawn);
      jy[s] = long * 1.3 * low;
      // (9px at a gentle breeze is the most, drawn wind or no; a strong one in proportion)
      tx[s] = long * Math.min(9 * Math.max(1, gain), 8 * high + Math.sin(t * 1.25 + ph - 0.6) + 2 * drawn);
      ty[s] = long * 4 * high;
    }
  };

  /** how far a mark so bound is carried just now, written into out */
  const shift = (stem, weight, along, out) => {
    const v = clamp(along * 2 - 1, 0, 1);
    out.x = weight * (jx[stem] + (tx[stem] - jx[stem]) * v);
    out.y = weight * (jy[stem] + (ty[stem] - jy[stem]) * v);
    return out;
  };

  return { bind, begin, shift };
}
