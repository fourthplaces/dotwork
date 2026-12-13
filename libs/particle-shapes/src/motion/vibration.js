// Vibration: every mark of a frame, stroke or dot, quivers a little where it is. It goes between a
// scene's frame (or filament.js) and strokePainter:
//   makeVibration({ period }) -> (frame, seconds, strength = 1) -> a frame
// Each mark is moved whole: one small xy translation for all its places and for now.x/y, so its
// shape, length, colour, size, opacity and depth are the source's own. The way it goes is a small
// ellipse with its own radius (at strength 1, .45 to .85 art px), tilt, turn, phase and speed
// (.22 to .45 Hz), all from its key alone: a pure function of key, time and strength, whatever the
// mark's place in the frame.
// period (seconds) closes the loop, position and velocity: each speed is rounded to a whole number
// of cycles in it, at least one (so below a period of about 5 s the speeds leave that range).
// The source is not written. The returned arrays are reused from one call to the next. At strength 0
// the source frame itself is returned.
const TAU = Math.PI * 2;
const PIXEL = 2.4 / 960; // page units to one art pixel
const SLOW = 0.22, FAST = 0.45; // Hz

const float = new Float32Array(1), bits = new Uint32Array(float.buffer);

/** A number 0..1 for one key and one use of it, well spread even for neighbouring keys. */
function chance(seed, salt) {
  let h = Math.imul(seed ^ salt, 0x27d4eb2d);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

// What a row keeps of its key: turn rate, phase, long and short radius factors, tilt cos and sin.
const KEPT = 6;

export function makeVibration({ period } = {}) {
  const loop = Number.isFinite(period) && period > 0 ? period : 0;
  // the whole cycles in a period that keep within the speeds
  const fewest = Math.max(1, Math.ceil(SLOW * loop)), most = Math.max(fewest, Math.floor(FAST * loop));
  let xs = new Float32Array(0), ys = new Float32Array(0), path = new Float32Array(0);
  // Each row's key bits and what follows from them, worked out again only when the key there is
  // another one. Doubles, so a kept value is the very one the sum would give. Rows below `filled`
  // hold something.
  let seeds = new Uint32Array(0), kept = new Float64Array(0), filled = 0;

  return (frame, seconds, strength = 1) => {
    if (!(strength > 0)) return frame;
    const { n, now, keys, places } = frame, from = frame.path;
    if (xs.length < n) {
      xs = new Float32Array(now.x.length);
      ys = new Float32Array(now.y.length);
    }
    const wide = places * 2;
    if (path.length < n * wide) path = new Float32Array(from.length);
    if (seeds.length < n) {
      const rows = Math.max(n, now.x.length);
      seeds = new Uint32Array(rows);
      kept = new Float64Array(rows * KEPT);
      filled = 0;
    }
    let time = Number.isFinite(seconds) ? seconds : 0;
    if (loop) time = ((time % loop) + loop) % loop;
    const reach = Math.min(2, strength) * PIXEL;

    for (let i = 0; i < n; i++) {
      float[0] = keys[i];
      const seed = bits[0], k = i * KEPT;
      if (i >= filled || seeds[i] !== seed) {
        seeds[i] = seed;
        let speed = SLOW + (FAST - SLOW) * chance(seed, 1);
        if (loop) speed = Math.min(most, Math.max(fewest, Math.round(speed * loop))) / loop;
        const way = chance(seed, 2) < 0.5 ? -1 : 1;
        const tilt = TAU * chance(seed, 6);
        kept[k] = way * TAU * speed;
        kept[k + 1] = TAU * chance(seed, 3);
        kept[k + 2] = 0.6 + 0.25 * chance(seed, 4);
        kept[k + 3] = 0.75 + 0.25 * chance(seed, 5);
        kept[k + 4] = Math.cos(tilt);
        kept[k + 5] = Math.sin(tilt);
      }
      const turn = kept[k] * time + kept[k + 1];
      const long = reach * kept[k + 2];
      const short = long * kept[k + 3];
      const u = long * Math.cos(turn), v = short * Math.sin(turn);
      const cos = kept[k + 4], sin = kept[k + 5];
      const dx = u * cos - v * sin, dy = u * sin + v * cos;

      xs[i] = now.x[i] + dx;
      ys[i] = now.y[i] + dy;
      for (let p = i * wide, end = p + wide; p < end; p += 2) {
        path[p] = from[p] + dx;
        path[p + 1] = from[p + 1] + dy;
      }
    }
    if (n > filled) filled = n;
    return { ...frame, now: { ...now, x: xs, y: ys }, path };
  };
}
