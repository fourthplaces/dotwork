// Undertow: a painted surf in a 12 s seamless loop, from three particle layers (cove behind,
// breakers, cove near). tide(art) takes the reference's raw 960x720 RGBA and returns
// { frame(seconds, look, controls), depth, ground }. frame() answers what strokePainter paints, on the
// 2.4 x 1.8 page, three places a stroke. The arrays are reused from one call to the next.
// An optional impact factory, (art) => { prepare(t, controls), back(put), front(put) }, takes the
// breakers' place with water that meets the rocks, and adds the control `impact`. If it also has
// `depth: true`, the control `view` (-1..1, default 0) moves the camera across the cove; put
// then takes a depth z as an optional 11th argument.
// An impact with a `camera` (headland.js) projects the water and land itself, after prepare: the
// controls `yaw` and `elevation` (degrees) replace `view`, and the backdrop meets camera.horizon.
// An impact with `ocean: true` plays a recording that is all the moving water: the cove behind holds
// still, only the rocks stand before it (none with `hideRocks`), the controls are `foam` and `view`,
// and time holds at 12 s instead of wrapping.
// An impact with `full: true` (the sea studies) paints the whole picture with draw(t, controls, put):
// no cove, the controls are `edition` (an index into `editions`, default the last; 0..5 without
// them), `foam` and `motion`, time holds as for an ocean, and its `editions` names are handed on to
// the viewer. With `orbit: true` (Crest) it also takes `angle` (-38..38 degrees, default 0), a turn
// about the vertical axis. With `breaking: true` (Undercurrent) it also takes `break` (0..1.3,
// default 1), how far the wave's fall goes. `suspended: true` (Suspended) marks a seamless loop,
// which the viewer repeats. With `relief: true` (the surf studies) it also takes `relief` (0..1.6,
// default 1: 0 flat), and put's depth z (normalized -1..1, positive toward us; the scene projects
// it itself) is kept in now.z, scaled by relief. With `directional: true` (the directed-paint studies)
// it takes `stroke` (0..1.6, default 1: the length of each stroke, 0 dabs) instead of using `foam`.
import { cove } from './cove.js';
import { breakers } from './breaker.js';

const WIDE = 960, HIGH = 720, LOOP = 12, CAPACITY = 110000, OCEAN_CAPACITY = 160000, CAMERA_CAPACITY = 205000, PLACES = 3;
const UNIT = 2.4 / WIDE; // page units to one world pixel
const DOTS_GROUND = [8, 17, 38];
const RANGES = { height: [0.6, 1.08], peel: [0, 1.4], foam: [0.3, 1.4] };
// The camera's controls, in degrees: [min, max, default].
const AIM = { yaw: [-42, 42, -29], elevation: [10, 24, 15] };

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);

// The paint looks' ground: the reference's mean colour, a little darkened, for what shows
// between strokes.
function mean(art) {
  const sum = [0, 0, 0];
  let count = 0;
  for (let p = 0; p + 3 < art.length; p += 4 * 37, count++) {
    for (let j = 0; j < 3; j++) sum[j] += art[p + j];
  }
  return sum.map((v) => Math.round((v / Math.max(1, count)) * 0.82));
}

export function tide(art, factory = null) {
  const impact = factory ? factory(art) : null;
  const full = Boolean(impact?.full);
  const { behind, near, stones } = full ? {} : cove(art);
  const surf = impact ? null : breakers(art);
  const ocean = full || Boolean(impact?.ocean);
  const ranges = ocean ? { foam: RANGES.foam } : impact ? { ...RANGES, impact: [0, 1.4] } : RANGES;
  const camera = (!full && ocean && impact.camera) || null;
  const capacity = full ? CAPACITY : camera ? CAMERA_CAPACITY : ocean ? OCEAN_CAPACITY : CAPACITY;
  const now = {};
  for (const k of ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here']) now[k] = new Float32Array(capacity);
  now.here.fill(1);
  const path = new Float32Array(capacity * PLACES * 2);
  const long = new Float32Array(capacity), keys = new Float32Array(capacity);
  const out = { n: 0, now, places: PLACES, path, long, keys };
  let n = 0, dots = false, scale = 1, view = 0;
  // Only an impact that knows its depth gets the camera (controls.view).
  const depth = Boolean(impact?.depth) && !camera;
  const relief = full && Boolean(impact.relief);
  let raise = 0; // this frame's controls.relief

  // A producer with `stableRows: true` puts its marks in the same order every frame: an unseen mark
  // then keeps its row (seen 0), so the painter's history never joins one mark to another.
  const stable = Boolean(impact?.stableRows);
  const put = (x, y, dx, dy, size, r, g, b, opacity, key, z) => {
    if (n >= capacity) return;
    const hidden = !(opacity > 0.004) || !(size > 0) || !Number.isFinite(x + y);
    if (hidden) {
      if (!stable) return;
      if (!Number.isFinite(x)) x = WIDE / 2;
      if (!Number.isFinite(y)) y = HIGH / 2;
      if (!(size > 0)) size = 0.2;
    }
    if (view) {
      // Oblique: shift by depth about z=385, zoomed a little so the edges stay covered.
      // Projection only. Without a z, the ground plane: depth is y, the sky held at 190.
      const far = Number.isFinite(z) ? z : clamp(y, 190, 720);
      const zoom = 1 + 0.09 * Math.abs(view);
      x = WIDE / 2 + (x + (far - 385) * 0.12 * view - WIDE / 2) * zoom;
      y = HIGH / 2 + (y - HIGH / 2) * zoom;
      dx *= zoom; dy *= zoom; size *= zoom;
    }
    const own = Number.isFinite(key) ? clamp(key, 0, 1) : 0;
    const X = (clamp(x, -120, WIDE + 120) - WIDE / 2) * UNIT;
    const Y = (clamp(y, -120, HIGH + 120) - HIGH / 2) * UNIT;
    const hx = dots || !Number.isFinite(dx) ? 0 : clamp(dx, -48, 48) * UNIT * 0.5;
    const hy = dots || !Number.isFinite(dy) ? 0 : clamp(dy, -48, 48) * UNIT * 0.5;
    // a slight bow, the dot's own, so strokes are not ruled lines
    const bow = (own - 0.5) * 0.28;
    const mx = X - hy * bow, my = Y + hx * bow;
    // the two legs' lengths: page units, far from where a square would overflow, so no hypot
    const ax = mx - X + hx, ay = my - Y + hy, bx = X + hx - mx, by = Y + hy - my;
    const p = n * PLACES * 2;
    path[p] = X - hx; path[p + 1] = Y - hy;
    path[p + 2] = mx; path[p + 3] = my;
    path[p + 4] = X + hx; path[p + 5] = Y + hy;
    long[n] = hx !== 0 || hy !== 0 ? Math.sqrt(ax * ax + ay * ay) + Math.sqrt(bx * bx + by * by) : 0;
    now.x[n] = X + hx; now.y[n] = Y + hy;
    now.r[n] = clamp(r || 0, 0, 255); now.g[n] = clamp(g || 0, 0, 255); now.b[n] = clamp(b || 0, 0, 255);
    now.size[n] = clamp(size * scale, 0.2, 8);
    now.seen[n] = hidden ? 0 : clamp(dots ? opacity * 1.15 : opacity, 0, 1);
    keys[n] = own;
    // The painter's z is in page units, positive away from us.
    if (relief) now.z[n] = Number.isFinite(z) ? -z * 0.2 * raise : 0;
    n++;
  };

  const set = { height: 1, peel: 1, foam: 1 };
  function frame(seconds, look = 'Oil', controls = {}) {
    const t = !Number.isFinite(seconds) ? 0 : ocean ? clamp(seconds, 0, LOOP) : ((seconds % LOOP) + LOOP) % LOOP;
    for (const name in ranges) {
      const value = Number(controls[name] ?? 1);
      set[name] = clamp(Number.isFinite(value) ? value : 1, ...ranges[name]);
    }
    const turn = depth ? Number(controls.view ?? 0) : 0;
    view = Number.isFinite(turn) ? clamp(turn, -1, 1) : 0;
    dots = look === 'Dots';
    scale = dots ? 0.46 : 1;
    n = 0;
    if (full) {
      const last = (impact.editions?.length ?? 6) - 1;
      const motion = Number(controls.motion ?? 1), edition = Number(controls.edition ?? last);
      const asked = {
        edition: Number.isFinite(edition) ? clamp(Math.round(edition), 0, last) : last,
        foam: set.foam,
        motion: Number.isFinite(motion) ? clamp(motion, 0, 1.6) : 1,
      };
      if (impact.orbit) {
        const angle = Number(controls.angle ?? 0);
        asked.angle = Number.isFinite(angle) ? clamp(angle, -38, 38) : 0;
      }
      if (impact.breaking) {
        const amount = Number(controls.break ?? 1);
        asked.break = Number.isFinite(amount) ? clamp(amount, 0, 1.3) : 1;
      }
      if (impact.directional) {
        const amount = Number(controls.stroke ?? 1);
        asked.stroke = Number.isFinite(amount) ? clamp(amount, 0, 1.6) : 1;
      }
      if (relief) {
        const amount = Number(controls.relief ?? 1);
        asked.relief = Number.isFinite(amount) ? clamp(amount, 0, 1.6) : 1;
        raise = asked.relief;
      }
      impact.draw(t, asked, put);
      out.n = n;
      return out;
    }
    if (camera) {
      for (const name in AIM) {
        const [lo, hi, rest] = AIM[name];
        const value = Number(controls[name] ?? rest);
        set[name] = clamp(Number.isFinite(value) ? value : rest, lo, hi);
      }
      // The horizon is known once the camera is aimed. Land and water come sorted in back().
      impact.prepare(t, set);
      behind(t, set, put, true, camera.horizon);
      impact.back(put);
      out.n = n;
      return out;
    }
    behind(t, set, put, ocean);
    if (ocean) {
      impact.prepare(t, set);
      impact.back(put);
      if (!impact.hideRocks) stones(put);
      impact.front(put);
    } else if (impact) {
      impact.prepare(t, set);
      impact.back(put);
      near(t, set, put, true);
      impact.front(put);
    } else {
      surf(t, set, put);
      near(t, set, put);
    }
    out.n = n;
    return out;
  }

  return {
    frame, depth, relief, ocean, camera: Boolean(camera), editions: full ? impact.editions : null,
    orbit: full && Boolean(impact.orbit),
    breaking: full && Boolean(impact.breaking),
    suspended: full && Boolean(impact.suspended),
    directional: full && Boolean(impact.directional),
    ground: full ? [7, 15, 31] : mean(art), dotsGround: DOTS_GROUND,
  };
}
