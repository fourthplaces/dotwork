// The last touches on a frame of strokes before paint, and the light they may be painted under.
//   createStrokeFinish({ seed, gain }) -> (source, seconds, { life, length, size }) -> a frame
//   lightAt(lamp, x, y, z, out) -> attenuation
import { createDabDrift } from './drift.js';
import { copyStrokeValues } from './frames.js';

// The living drift, then stroke size and length (measured from each stroke's last point). The frame given
// is not written. The path, long and size buffers of the frame returned are reused from one call to the
// next, and may be longer than the frame's rows need. `life` 0 leaves the marks still.
export function createStrokeFinish({ seed = 17, gain = 0.8 } = {}) {
  // (by key, so a mark keeps its own motion through depth sorts and a turn's row offsets)
  const drift = createDabDrift({ seed, gain, stableKeys: true });
  // the drift keeps its state by this object: one for every frame, made again only when the rows or places change in number
  const cacheKey = {};
  let path = new Float32Array(0), long = new Float32Array(0), sizes = new Float32Array(0);
  return (source, seconds, { life = 1, length = 1, size = 1 } = {}) => {
    let frame = source;
    if (life > 0) {
      const keyed = { ...source, now: { ...source.now, here: cacheKey } };
      frame = { ...source, path: drift(keyed, seconds, Math.min(1, 0.5 * life)).path };
    }
    const { n, places } = frame, span = places * 2;
    if (path.length < n * span) path = new Float32Array(n * span);
    if (long.length < n) { long = new Float32Array(n); sizes = new Float32Array(n); }
    // (at 1 there is nothing to work out: the numbers are copied, still into buffers of our own)
    if (length === 1) {
      copyStrokeValues(path, frame.path, n * span);
      copyStrokeValues(long, frame.long, n);
    } else {
      for (let i = 0; i < n; i++) {
        const base = i * span, head = base + span - 2;
        const x = frame.path[head], y = frame.path[head + 1];
        for (let k = 0; k < span; k += 2) {
          path[base + k] = x + (frame.path[base + k] - x) * length;
          path[base + k + 1] = y + (frame.path[base + k + 1] - y) * length;
        }
        long[i] = frame.long[i] * length;
      }
    }
    if (size === 1) copyStrokeValues(sizes, frame.now.size, n);
    else for (let i = 0; i < n; i++) sizes[i] = frame.now.size[i] * size;
    return { n, places, path, long, keys: frame.keys, now: { ...frame.now, size: sizes } };
  };
}

// A point lamp, in the same space as the points it lights: +x right, +y down, +z toward the viewer.
// Attenuation 0.82 + 0.24 / (1 + (d/D0)^2): 1.06 at d=0, exactly 1 at d=650, -> 0.82 far away.
const D0SQ = 650 * 650 * 3;

// Writes the normalized direction from (x,y,z) toward the lamp into out[0..2] and returns
// a mild bounded attenuation in [0.82, 1.06]. No allocation; safe at zero distance; never NaN.
export function lightAt(lamp, x, y, z, out) {
  let dx = (+lamp[0] || 0) - (+x || 0);
  let dy = (+lamp[1] || 0) - (+y || 0);
  let dz = (+lamp[2] || 0) - (+z || 0);
  const d2 = dx * dx + dy * dy + dz * dz;
  if (!(d2 > 1e-12) || !Number.isFinite(d2)) {
    out[0] = 0; out[1] = 0; out[2] = 1;
    return d2 > 1e-12 ? 0.82 : 1.06; // overflow -> far, zero -> at the lamp
  }
  const inv = 1 / Math.sqrt(d2);
  out[0] = dx * inv; out[1] = dy * inv; out[2] = dz * inv;
  return 0.82 + 0.24 / (1 + d2 / D0SQ);
}
