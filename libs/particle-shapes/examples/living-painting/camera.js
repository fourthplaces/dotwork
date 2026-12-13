/* ============================================================
   THE LIVING PAINTING'S CAMERA: a slow, subtle multiplane drift, and the order marks are painted in.

   camera(options) -> { project(frame, seconds), moving, reset() }
   project() takes an interpret() frame { n, now: { r, g, b, size, seen, here, z }, places, path, long }
   and returns one of the same shape (plus `keys`), reused every call:

   ORDER. Rows come out far to near by each mark's now.z (positive = far), stable on ties (the
   interpreter's own order). Depths are constant within a scene, so the order is worked out once,
   on the first frame, and cached until reset() (a new scene) or a change of n. It is applied even
   when the camera is still, so a free leaf (tree depth) is always painted behind the traveler.
   `keys` carries each mark's own chance (the painter's per-row default, taken from the source
   row) so re-ordering does not change how any mark looks.

   A frame with `sorted === true` is already far to near (its source arranges that every frame).
   It is not re-ordered: `order` is the identity, and depth weights and keys (the frame's, else the
   row default) are read afresh each time. The next frame without it learns its order again.

   MOTION. One smooth period over `duration` (a seamless loop; still at t = 0). Every mark moves as a
   unit by its depth alone (never by which other marks are present, so solo views match the full
   painting): a gentle yaw/truck sideways, a dolly that grows near marks slightly, and a little
   crane. With w = clamp((FAR - z) / (FAR - NEAR), 0, 1) ** 1.3 and phi = 2 pi t / duration,
   in pixels of a 960 px wide frame:
     side  = (1.2 + 8.3 w) sin(phi)                 sky .45: ~1 px, tree .14: ~6, foreground -.01: ~9.5
     lift  = -0.15 side-amplitude (1 - cos phi) / 2  at most ~1.5 px
     zoom  = 1 + (0.0008 + 0.0042 w)(1 - cos phi)/2  under 0.5 % (+ ~2.4 px at the frame edge)
   About the page centre: p' = overscan (zoom p + shift), and size and long scale by overscan zoom.
   The overscan is constant (from the farthest plane's travel), just enough that a full-frame
   backdrop never shows its edge.
   ============================================================ */

export const CAMERA = Object.freeze({
  ref: 960, // the pixel widths below are for a frame this many pixels wide
  far: 0.45, near: -0.01, curve: 1.3,
  side: [1.2, 8.3], // px: at the far plane, and added by the near plane
  lift: 0.15, // vertical travel, as a share of the sideways travel
  zoom: [0.0008, 0.0042],
  margin: 0.5, // px of spare overscan
});

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
// the painter's own per-row chance when a frame has no keys (painter.js, keysOf)
const plainKey = i => Math.abs((Math.sin(i * 12.9898) * 43758.5453) % 1);
const ROWS = ['r', 'g', 'b', 'seen', 'here', 'z'];
// stands in for the source keys after a sorted frame: no frame's keys match it, so the order is relearned
const SORTED = Symbol('sorted');

/** depth weight: 0 at (or beyond) the far plane, 1 at (or nearer than) the near plane */
export const depthWeight = (z, c = CAMERA) => clamp((c.far - z) / (c.far - c.near), 0, 1) ** c.curve;

/** the far-to-near order of the first n rows by z (stable): a Uint32Array of source rows */
export function depthOrder(z, n, into) {
  const order = into && into.length >= n ? into.subarray(0, n) : new Uint32Array(n);
  for (let i = 0; i < n; i++) order[i] = i;
  // (z[a] > z[b]: a is farther, painted first; ties keep the source order)
  order.sort((a, b) => (z[b] - z[a]) || (a - b));
  return order;
}

/**
 * The transform of one depth plane at `seconds`, in page units.
 * frameWidth/frameHeight are the page's units across (interpret's direction.frameWidth/Height).
 */
export function planeAt(z, seconds, { frameWidth = 2.4, frameHeight = 1.8, duration = 12, moving = true } = {}, c = CAMERA) {
  const px = frameWidth / c.ref; // page units per reference pixel
  const over = overscanOf({ frameWidth, frameHeight, moving }, c);
  if (!moving) return { x: 0, y: 0, k: over, zoom: 1, over };
  const w = depthWeight(z, c);
  const phi = (2 * Math.PI * (((Number(seconds) || 0) / duration) % 1 + 1)) % (2 * Math.PI);
  const ease = (1 - Math.cos(phi)) / 2;
  const side = (c.side[0] + c.side[1] * w) * px;
  const zoom = 1 + (c.zoom[0] + c.zoom[1] * w) * ease;
  return { x: over * side * Math.sin(phi), y: -over * c.lift * side * ease, k: over * zoom, zoom, over };
}

/** the constant overscan: enough that the farthest plane's travel never shows a full-frame edge */
export function overscanOf({ frameWidth = 2.4, frameHeight = 1.8, moving = true } = {}, c = CAMERA) {
  if (!moving) return 1;
  const halfW = c.ref / 2, halfH = (c.ref * frameHeight) / frameWidth / 2; // reference px
  const sx = c.side[0] + c.margin, sy = c.lift * c.side[0] + c.margin;
  return 1 + Math.max(sx / halfW, sy / halfH);
}

/**
 * A reusable projector for one scene. options: { frameWidth, frameHeight, duration, moving }.
 * Make a new one (or reset()) when the scene is rebuilt.
 */
export function camera(options = {}) {
  const opt = {
    frameWidth: Number(options.frameWidth) || 2.4,
    frameHeight: Number(options.frameHeight) || 1.8,
    duration: Number(options.duration) || 12,
  };
  let moving = options.moving !== false;
  let cap = 0, n = -1, order = new Uint32Array(0), weight = new Float32Array(0);
  let srcKeys = null, keys = new Float32Array(0);
  const now = {};
  for (const k of [...ROWS, 'size']) now[k] = new Float32Array(0);
  const out = { n: 0, now, places: 3, path: new Float32Array(0), long: new Float32Array(0), keys };

  const grow = (rows, places) => {
    if (rows <= cap && out.path.length >= rows * places * 2) return;
    cap = Math.max(rows, cap);
    n = -1; // (fresh arrays: learn the order again)
    for (const k in now) now[k] = new Float32Array(cap);
    out.path = new Float32Array(cap * places * 2);
    out.long = new Float32Array(cap);
    order = new Uint32Array(cap);
    weight = new Float32Array(cap);
    keys = out.keys = new Float32Array(cap);
  };
  // first frame of a scene (or n changed): cache the order, each row's weight and its chance
  const learn = f => {
    n = f.n;
    const z = f.now.z;
    depthOrder(z, n, order); // (sorted in place: grow() keeps order at least n long)
    srcKeys = f.keys ?? null;
    for (let i = 0; i < n; i++) {
      const s = order[i];
      weight[i] = depthWeight(z[s]);
      keys[i] = srcKeys ? srcKeys[s] : plainKey(s);
    }
  };
  // an already sorted frame: nothing is cached, since rows may change places in the same buffers
  const follow = f => {
    n = f.n;
    srcKeys = SORTED;
    const z = f.now.z, k = f.keys ?? null;
    for (let i = 0; i < n; i++) {
      order[i] = i;
      weight[i] = depthWeight(z[i]);
      keys[i] = k ? k[i] : plainKey(i);
    }
  };

  function project(f, seconds) {
    const places = Number(f.places) || 3;
    grow(f.n, places);
    if (f.sorted === true) follow(f);
    else if (f.n !== n || (f.keys ?? null) !== srcKeys) learn(f);
    out.n = f.n; out.places = places;
    const fw = opt.frameWidth, px = fw / CAMERA.ref, over = overscanOf({ ...opt, moving });
    const phi = 2 * Math.PI * ((((Number(seconds) || 0) / opt.duration) % 1) + 1);
    const sin = Math.sin(phi), ease = (1 - Math.cos(phi)) / 2;
    const src = f.now, sp = f.path, dp = out.path, stride = places * 2;
    // fixed SoA columns, hoisted (no per-row property lookups in the hot loop)
    const sr = src.r, sg = src.g, sb = src.b, sSeen = src.seen, sHere = src.here, sz = src.z, sSize = src.size;
    const nr = now.r, ng = now.g, nb = now.b, nSeen = now.seen, nHere = now.here, nz = now.z, nSize = now.size;
    const sLong = f.long, dLong = out.long;
    for (let i = 0; i < f.n; i++) {
      const s = order[i];
      nr[i] = sr[s]; ng[i] = sg[s]; nb[i] = sb[s];
      nSeen[i] = sSeen[s]; nHere[i] = sHere[s]; nz[i] = sz[s];
      let k = over, dx = 0, dy = 0;
      if (moving) {
        const w = weight[i], side = (CAMERA.side[0] + CAMERA.side[1] * w) * px;
        k = over * (1 + (CAMERA.zoom[0] + CAMERA.zoom[1] * w) * ease);
        dx = over * side * sin;
        dy = -over * CAMERA.lift * side * ease;
      }
      nSize[i] = sSize[s] * k;
      dLong[i] = sLong[s] * k;
      const a = s * stride, b = i * stride;
      for (let q = 0; q < stride; q += 2) {
        dp[b + q] = sp[a + q] * k + dx;
        dp[b + q + 1] = sp[a + q + 1] * k + dy;
      }
    }
    return out;
  }

  return {
    project,
    get moving() { return moving; },
    set moving(v) { moving = !!v; },
    /** forget the cached order (call when the scene is rebuilt) */
    reset() { n = -1; srcKeys = null; },
    get order() { return order.subarray(0, Math.max(0, n)); },
  };
}
