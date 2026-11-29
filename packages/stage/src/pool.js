// The particles themselves, and who is where. No drawing happens here, so all of it can be tested.
//
// There is one population of particles and it never goes away. Each particle has a place in the
// background, which is where it is when no scene wants it. A frame is an arrangement: a set of places,
// layer by layer. When a frame is called for, the particles nearest each place go to it; any the last
// arrangement was using and this one is not go back to the background. Nothing is created or thrown
// away, and every journey starts from wherever the particle is at that instant, including part-way
// through an earlier journey. That is what lets the stage be sent anywhere, at any moment, gracefully.

/** Smooth start and stop. */
export const ease = (x) => { x = x < 0 ? 0 : x > 1 ? 1 : x; return x * x * (3 - 2 * x); };
/** A number from 0 to 1 that is the same for the same input. */
const hash = (n) => { const x = Math.sin(n * 127.1) * 43758.5453; return x - Math.floor(x); };
/** Smooth noise over the plane: near places get near numbers. */
export function patch(x, y) {
  const ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy, sx = fx * fx * (3 - 2 * fx), sy = fy * fy * (3 - 2 * fy);
  const h = (a, b) => hash(a + b * 57);
  return (h(ix, iy) * (1 - sx) + h(ix + 1, iy) * sx) * (1 - sy) + (h(ix, iy + 1) * (1 - sx) + h(ix + 1, iy + 1) * sx) * sy;
}

export const BACKGROUND = -1;
/** How a particle looks in the background: dim and small. */
export const REST_LOOK = { alpha: 0.46, size: 0.8 };

/**
 * A population of `count` particles. What each array holds, per particle:
 *   from, home      where its journey started and where it ends (x, y, z)
 *   t0, dur, curve  when the journey starts, how long it takes, and how far it swings off the straight line
 *   colFrom, col    its colour at the start of the journey and at the end (r, g, b)
 *   lookFrom, look  its brightness and size at the start and at the end
 *   role            which layer of the current arrangement it is in, or BACKGROUND
 *   order           its turn when its layer draws itself in, 0 to 1
 *   seed            a number of its own, 0 to 1
 *   base            its place in the background
 */
export function createPool(count, spread = 2.6) {
  const pool = {
    count, from: new Float32Array(count * 3), home: new Float32Array(count * 3), base: new Float32Array(count * 3),
    t0: new Float32Array(count), dur: new Float32Array(count), curve: new Float32Array(count),
    colFrom: new Float32Array(count * 3), col: new Float32Array(count * 3), baseCol: new Float32Array(count * 3),
    lookFrom: new Float32Array(count * 2), look: new Float32Array(count * 2),
    role: new Int16Array(count).fill(BACKGROUND), order: new Float32Array(count), seed: new Float32Array(count),
  };
  let sd = 1234567;
  const rnd = () => (sd = (sd * 1664525 + 1013904223) >>> 0) / 4294967296;
  for (let i = 0; i < count; i++) {
    // a wide soft cloud, denser towards the middle, with a little depth
    const a = rnd() * Math.PI * 2, r = spread * Math.pow(rnd(), 0.62), x = Math.cos(a) * r * 1.25, y = Math.sin(a) * r;
    pool.base.set([x, y, (rnd() - 0.5) * 0.5], i * 3);
    pool.from.set([x, y, pool.base[i * 3 + 2]], i * 3); pool.home.set([x, y, pool.base[i * 3 + 2]], i * 3);
    pool.seed[i] = rnd(); pool.dur[i] = 1; pool.t0[i] = -10;
    // the background has the soft spectrum of the book: colour by the angle round the middle
    const c = pastel(a / (Math.PI * 2) + 0.08 * pool.seed[i]);
    pool.baseCol.set(c, i * 3); pool.col.set(c, i * 3); pool.colFrom.set(c, i * 3);
    pool.look.set([REST_LOOK.alpha, REST_LOOK.size], i * 2); pool.lookFrom.set([REST_LOOK.alpha, REST_LOOK.size], i * 2);
  }
  return pool;
}
/** The book's soft rainbow: a hue (any number; it wraps) as a pale colour. */
export function pastel(h, sat = 0.42) {
  const f = (o) => { const x = Math.abs((((h + o) % 1) + 1) % 1 * 6 - 3) - 1; return Math.max(0, Math.min(1, x)); };
  const c = [f(0), f(2 / 3), f(1 / 3)], w = [1, 0.95, 0.85];
  return [w[0] + (c[0] - w[0]) * sat, w[1] + (c[1] - w[1]) * sat, w[2] + (c[2] - w[2]) * sat];
}

/** How far along its journey a particle is at `now`, 0 to 1, eased. */
export const along = (pool, i, now) => ease((now - pool.t0[i]) / Math.max(0.001, pool.dur[i]));
/**
 * Where a particle is at `now`: on the way from where it started to where it is going, swinging a little
 * off the straight line. The drawing code works this out the same way, so the two never disagree.
 * (Whatever its layer's movement adds on top, turning or drifting about its place, is not in here.)
 */
export function where(pool, i, now, out = [0, 0, 0]) {
  const e = along(pool, i, now), k = i * 3, fx = pool.from[k], fy = pool.from[k + 1], hx = pool.home[k], hy = pool.home[k + 1];
  const swing = pool.curve[i] * Math.sin(Math.PI * e);
  out[0] = fx + (hx - fx) * e - (hy - fy) * swing;
  out[1] = fy + (hy - fy) * e + (hx - fx) * swing;
  out[2] = pool.from[k + 2] + (pool.home[k + 2] - pool.from[k + 2]) * e;
  return out;
}

/**
 * Sends the population to an arrangement. `layers` is a list of { points: [x, y, x, y, ...], colour: [r, g, b] or
 * null for the soft spectrum, look: { alpha, size } }; an empty list sends everyone to the background.
 * `over` is how many seconds the journeys take. Returns which particles are in which layer.
 *
 * Each place is taken by a particle that is near it now. A particle already at the place it is asked to go to
 * (the same layer of the same arrangement, shown again) is left exactly as it is.
 */
export function arrange(pool, layers, now, over = 2.4) {
  const { count } = pool, CELL = 0.16;
  // where everyone is at this instant, and how they look
  const cur = new Float32Array(count * 3), curCol = new Float32Array(count * 3), curLook = new Float32Array(count * 2), p = [0, 0, 0];
  for (let i = 0; i < count; i++) {
    where(pool, i, now, p); cur.set(p, i * 3);
    const e = along(pool, i, now);
    for (let c = 0; c < 3; c++) curCol[i * 3 + c] = pool.colFrom[i * 3 + c] + (pool.col[i * 3 + c] - pool.colFrom[i * 3 + c]) * e;
    for (let c = 0; c < 2; c++) curLook[i * 2 + c] = pool.lookFrom[i * 2 + c] + (pool.look[i * 2 + c] - pool.lookFrom[i * 2 + c]) * e;
  }
  // everyone, by where they are, so that the nearest to a place can be found without looking at them all
  const cells = new Map(), key = (x, y) => Math.round(x / CELL) * 4096 + Math.round(y / CELL), free = new Uint8Array(count).fill(1);
  for (let i = 0; i < count; i++) { const k = key(cur[i * 3], cur[i * 3 + 1]); let list = cells.get(k); if (!list) cells.set(k, (list = [])); list.push(i); }
  const takeNear = (x, y) => {
    const cx = Math.round(x / CELL), cy = Math.round(y / CELL);
    for (let ring = 0; ring < 40; ring++) {
      let best = -1, bestD = Infinity;
      for (let dx = -ring; dx <= ring; dx++) for (let dy = -ring; dy <= ring; dy++) {
        if (Math.max(Math.abs(dx), Math.abs(dy)) !== ring) continue;
        const list = cells.get((cx + dx) * 4096 + cy + dy); if (!list) continue;
        for (let n = list.length - 1; n >= 0; n--) { const i = list[n]; if (!free[i]) { list.splice(n, 1); continue; } const d = (cur[i * 3] - x) ** 2 + (cur[i * 3 + 1] - y) ** 2; if (d < bestD) { bestD = d; best = i; } }
      }
      if (best >= 0) { free[best] = 0; return best; }
    }
    return -1;
  };
  const total = layers.reduce((n, l) => n + Math.floor(l.points.length / 2), 0), keep = Math.min(1, (count * 0.9) / Math.max(1, total));   // never more than the population can give: thin every layer alike
  const members = layers.map(() => []), next = new Int16Array(count).fill(BACKGROUND), goal = new Float32Array(pool.base), goalCol = new Float32Array(pool.baseCol), goalLook = new Float32Array(count * 2), turn = new Float32Array(count);
  for (let i = 0; i < count; i++) { goalLook[i * 2] = REST_LOOK.alpha; goalLook[i * 2 + 1] = REST_LOOK.size; }
  layers.forEach((layer, li) => {
    const n = Math.floor(layer.points.length / 2), want = Math.max(1, Math.floor(n * keep));
    for (let j = 0; j < want; j++) {
      const at = Math.floor((j * n) / want), x = layer.points[at * 2], y = layer.points[at * 2 + 1], i = takeNear(x, y);
      if (i < 0) break;
      next[i] = li; members[li].push(i); turn[i] = at / n;
      goal[i * 3] = x; goal[i * 3 + 1] = y; goal[i * 3 + 2] = (pool.seed[i] - 0.5) * 0.12;
      const c = layer.colour || pastel(Math.atan2(y, x) / (Math.PI * 2) + 0.06 * pool.seed[i]);
      goalCol[i * 3] = c[0]; goalCol[i * 3 + 1] = c[1]; goalCol[i * 3 + 2] = c[2];
      goalLook[i * 2] = layer.look ? layer.look.alpha : 0.8; goalLook[i * 2 + 1] = layer.look ? layer.look.size : 1;
    }
  });
  for (let i = 0; i < count; i++) {
    const k = i * 3, same = Math.abs(goal[k] - pool.home[k]) < 1e-6 && Math.abs(goal[k + 1] - pool.home[k + 1]) < 1e-6;
    pool.role[i] = next[i]; pool.order[i] = turn[i];
    if (same) {                                              // already there, or already on its way there: only what it looks like may be changing
      const lookSame = Math.abs(goalLook[i * 2] - pool.look[i * 2]) < 1e-6 && Math.abs(goalLook[i * 2 + 1] - pool.look[i * 2 + 1]) < 1e-6 && Math.abs(goalCol[k] - pool.col[k]) + Math.abs(goalCol[k + 1] - pool.col[k + 1]) + Math.abs(goalCol[k + 2] - pool.col[k + 2]) < 1e-6;
      if (lookSame) continue;
    }
    // set off from here, as it is now. Not all at once: each has its own moment, and neighbours go nearly together.
    pool.from[k] = cur[k]; pool.from[k + 1] = cur[k + 1]; pool.from[k + 2] = cur[k + 2];
    pool.home[k] = goal[k]; pool.home[k + 1] = goal[k + 1]; pool.home[k + 2] = goal[k + 2];
    for (let c = 0; c < 3; c++) { pool.colFrom[k + c] = curCol[k + c]; pool.col[k + c] = goalCol[k + c]; }
    for (let c = 0; c < 2; c++) { pool.lookFrom[i * 2 + c] = curLook[i * 2 + c]; pool.look[i * 2 + c] = goalLook[i * 2 + c]; }
    const wait = 0.55 * pool.seed[i] + 0.45 * patch(cur[k] * 1.7 + 3, cur[k + 1] * 1.7);
    pool.t0[i] = now + over * 0.36 * wait; pool.dur[i] = over * (0.6 + 0.1 * pool.seed[i]);
    pool.curve[i] = same ? 0 : (patch(cur[k] * 1.1, cur[k + 1] * 1.1 + 9) - 0.5) * 0.7;
  }
  return members;
}
