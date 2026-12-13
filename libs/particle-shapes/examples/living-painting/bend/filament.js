// Filament: each stroke of a frame becomes a short, soft, vibrating thread. It goes between a
// 3-place stroke frame (tide.js) and strokePainter:
//   makeFilament() -> (frame, seconds, strength = 1) -> a 7-place frame
// Ends, count, keys and `now` (colour, size, opacity, z) are the source's own; only the way between
// the ends moves, as a standing wave pinned at both. A pure function of each stroke and the time.
// The source is not written. The returned arrays are reused from one call to the next. At strength 0
// the source frame itself is returned.
// makeFilament({ period }) (seconds) closes the loop: time is taken mod period and each thread's beat
// is rounded to the nearest whole number of cycles in it (at least one), so its second mode is whole
// too. The beats are therefore only near the unrounded ones (within .5 / period Hz when period >= 5).
// A source that names its head as gestureAnchor 2 keeps it: the pinned end, place 6.
const PLACES = 7, TAU = Math.PI * 2;
const PIXEL = 2.4 / 960; // page units to one art pixel
const SHARE = 0.09, CAP = 1.55 * PIXEL; // the most a thread moves: of its length, and at all

// per place: the weights of the start, middle and end of a quadratic through all three, and the modes
const SHAPE = Array.from({ length: PLACES }, (_, k) => {
  const s = k / (PLACES - 1), end = k === 0 || k === PLACES - 1;
  return {
    a: (1 - s) * (1 - 2 * s), b: 4 * s * (1 - s), c: s * (2 * s - 1),
    first: end ? 0 : 0.8 * Math.sin(Math.PI * s),
    second: end ? 0 : 0.2 * Math.sin(TAU * s),
  };
});

const fract = (v) => v - Math.floor(v);

export function makeFilament({ period } = {}) {
  const loop = Number.isFinite(period) && period > 0 ? period : 0;
  let path = new Float32Array(0), long = new Float32Array(0);
  const out = { n: 0, now: null, places: PLACES, path, long, keys: null };

  return (frame, seconds, strength = 1) => {
    if (!(strength > 0) || frame.places !== 3) return frame;
    const { n, now, keys } = frame, from = frame.path;
    if (long.length < n) {
      long = new Float32Array(frame.long.length);
      path = new Float32Array(long.length * PLACES * 2);
    }
    let time = Number.isFinite(seconds) ? seconds : 0;
    if (loop) time = ((time % loop) + loop) % loop;

    for (let i = 0; i < n; i++) {
      const p = i * 6, q = i * PLACES * 2;
      const x0 = from[p], y0 = from[p + 1], xm = from[p + 2], ym = from[p + 3], x1 = from[p + 4], y1 = from[p + 5];
      const hx = x1 - x0, hy = y1 - y0, chord = Math.sqrt(hx * hx + hy * hy);
      let nx = 0, ny = 0, one = 0, two = 0;
      if (chord > 1e-9) {
        const key = keys[i];
        // some threads are quieter than others
        const reach = Math.min(SHARE * frame.long[i], CAP) * strength * (0.45 + 0.55 * fract(key * 613.7));
        // each thread has its own beat, 0.20..0.48 Hz, from its key alone: nothing that animates
        // (size, length) may set it, or the phase would jump
        let beat = 0.2 + 0.28 * fract(key * 281.3);
        if (loop) beat = Math.max(1, Math.round(beat * loop)) / loop;
        const turn = TAU * beat * time;
        nx = -hy / chord;
        ny = hx / chord;
        one = reach * Math.cos(fract(key * 7919.13) * TAU + turn);
        two = reach * Math.cos(fract(key * 3571.77) * TAU + 2 * turn);
      }
      let length = 0;
      for (let k = 0; k < PLACES; k++) {
        const { a, b, c, first, second } = SHAPE[k], at = q + k * 2, move = first * one + second * two;
        path[at] = a * x0 + b * xm + c * x1 + nx * move;
        path[at + 1] = a * y0 + b * ym + c * y1 + ny * move;
        if (k) {
          const dx = path[at] - path[at - 2], dy = path[at + 1] - path[at - 1];
          length += Math.sqrt(dx * dx + dy * dy);
        }
      }
      long[i] = length;
    }
    out.n = n;
    out.now = now;
    out.keys = keys;
    out.path = path;
    out.long = long;
    if (frame.gestureAnchor === 2) out.gestureAnchor = PLACES - 1;
    else delete out.gestureAnchor;
    return out;
  };
}
