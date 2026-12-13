// Weather for The Bend: the clouds drift right and reshape in moist air, the cattails bend from their
// roots. Every pose is a pure function of (elapsed, wind), so any time can be sought.
//   makeWeather(clouds, reeds) -> { draw(layer, elapsed, wind, stroke, offsetX, put) }
import { CLOUD, PAD, PERIOD } from '../picture-clouds.js';
import { cloudMotion } from '../cloud-motion.js';
import { wheatWind, profile, hash } from '../tide/wheat.js';

const HIGH = 720, TAU = Math.PI * 2;

const DRIFT = 4; // px/s at wind 1
const KNOT = 0.5, LAST_KNOT = 80; // s between baked cloud poses, and the last one (40 s)
const PARTS = 5; // x, y, opacity, size, turn
// past 40 s the air's poses repeat from LOOP_FROM: over the last LOOP_FROM s before 40 they ease into
// the ones LOOP s earlier, so there is no seam. The drift itself never starts over.
const LOOP_FROM = 8, LOOP = 32;
const LEFT = -PAD; // a dab that leaves [-40, 1000), off the picture, comes back round

const GUSTS = 16; // s, one round of the reed wind
const SWAY = 9; // px, the most a tip moves at wind 1
// the cattail heads, by bank: a head is carried by its own stalk only
const BANKS = [[70, 153], [680, 767, 820]];

const clamp = (v, lo, hi) => (v > lo ? (v < hi ? v : hi) : lo);
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a), 0, 1);
  return q * q * (3 - 2 * q);
};

// The cloud marks as parcels of moist air. The air is only ever stepped forward from 0, one knot at a
// time, and every knot is kept (81 at most, counting the start): seeking back reads them, seeking ahead
// bakes up to there.
//   billows(marks, drift = 4) -> (elapsed, wind, stroke, offsetX, put, live = 1, mode = 'air')
// marks: {x, y, dx, dy, size, r, g, b, opacity, key, z}; drift: px/s at wind 1; live 0..1 scales the
// reshaping. mode 'air' drifts and reshapes, 'drift' only drifts, 'off' draws nothing.
export function billows(marks, drift = DRIFT) {
  const count = marks.length;
  const motion = cloudMotion({
    roles: new Uint8Array(count).fill(CLOUD),
    x: Float32Array.from(marks, (m) => m.x),
    y: Float32Array.from(marks, (m) => m.y),
    count,
  });
  const knots = [], out = {};

  function bake(upTo) {
    while (knots.length <= upTo) {
      motion.begin(knots.length * KNOT, 0, null, 0, null);
      const knot = new Float32Array(count * PARTS);
      for (let i = 0; i < count; i++) {
        motion.pose(i, out);
        knot.set([out.x, out.y, out.opacity, out.size, out.turn], i * PARTS);
      }
      knots.push(knot);
    }
  }

  // this frame's poses, reused
  const pose = new Float64Array(count * PARTS);

  // moves `pose` the share of the way to the air's poses at `time`, 0..40 s
  function take(time, share) {
    const at = clamp(time / KNOT, 0, LAST_KNOT), k = Math.floor(at), q = at - k;
    bake(q > 0 ? k + 1 : k);
    const a = knots[k], b = q > 0 ? knots[k + 1] : a;
    for (let j = 0; j < pose.length; j++) {
      const v = a[j] + (b[j] - a[j]) * q;
      pose[j] = share < 1 ? pose[j] + (v - pose[j]) * share : v;
    }
  }

  return (elapsed, wind, stroke, offsetX, put, live = 1, mode = 'air') => {
    if (!count || mode === 'off') return;
    const time = Number.isFinite(elapsed) ? Math.max(0, elapsed) : 0;
    const moved = drift * wind * time;
    const gain = mode === 'drift' ? 0 : clamp(wind, 0, 1) * clamp(live, 0, 1);
    if (gain) {
      const end = LOOP_FROM + LOOP;
      const s = time < end ? time : LOOP_FROM + ((time - end) % LOOP);
      take(s, 1);
      if (s > LOOP) take(s - LOOP, smooth(LOOP, end, s));
    }
    for (let i = 0, j = 0; i < count; i++, j += PARTS) {
      const m = marks[i];
      let x = m.x + offsetX + moved, y = m.y, dx = m.dx, dy = m.dy, size = m.size, opacity = m.opacity;
      if (gain) {
        x += pose[j] * gain;
        y += pose[j + 1] * gain;
        opacity *= 1 + (pose[j + 2] - 1) * gain;
        size *= 1 + (pose[j + 3] - 1) * gain;
        const turn = pose[j + 4] * gain, cos = Math.cos(turn), sin = Math.sin(turn);
        dx = m.dx * cos - m.dy * sin;
        dy = m.dx * sin + m.dy * cos;
      }
      if (x < LEFT || x >= LEFT + PERIOD) x -= PERIOD * Math.floor((x - LEFT) / PERIOD);
      put(x, y, dx * stroke, dy * stroke, size, m.r, m.g, m.b, clamp(opacity, 0, 1), m.key, m.z);
    }
  };
}

// The reeds. Each cattail is a stalk with its own wind response, rooted at the foot of the picture.
// A mark is bent by the stalk it stands by; between two stalks the bend passes smoothly from one to
// the other, well clear of the heads, so no leaf tears.
function cattails(marks) {
  const air = wheatWind();
  const stalks = BANKS.flat().map((x, n) => {
    const id = 910000 + n;
    // its height: the highest paint over the root, ignoring a few stray marks
    const over = marks.filter((m) => Math.abs(m.x - x) < 18 && m.opacity > 0.3).map((m) => m.y).sort((a, b) => a - b);
    const top = clamp(over.length ? over[Math.floor(over.length * 0.02)] : 500, 200, 640);
    const blade = air.blade(id, x, top);
    const { low, high } = air.pose(blade, 0);
    return {
      x, length: HIGH - top, blade, low, high,
      rate: 0.22 + 0.16 * hash(id, 61), phase: TAU * hash(id, 62),
      now: { low: 0, high: 0, own: 0 },
    };
  });

  // which two stalks carry a mark, and how much of the second
  const [left, right] = BANKS, middle = (left.at(-1) + right[0]) / 2; // halfway across the open water
  const holds = marks.map((m) => {
    const bank = m.x < middle ? left : right;
    let n = 0;
    while (n < bank.length - 2 && m.x > bank[n + 1]) n++;
    const a = (bank === left ? 0 : left.length) + n;
    return { a, b: a + 1, share: smooth(0.3, 0.7, (m.x - bank[n]) / (bank[n + 1] - bank[n])) };
  });

  // a stalk's sideways movement at height y, 0 at the root
  const bend = (s, y, wind) => {
    const h = clamp((HIGH - y) / s.length, 0, 1.08), q = profile(h);
    const raw = 6 * (0.55 * s.now.low * q.low + 0.45 * s.now.high * q.high) + 3 * s.now.own * q.low;
    return SWAY * Math.tanh((raw * wind) / SWAY);
  };

  return (elapsed, wind, stroke, offsetX, put, live) => {
    const u = (elapsed / GUSTS) % 1;
    for (const s of stalks) {
      // measured from the pose at time 0, so the still picture is the painting itself
      const { low, high } = air.pose(s.blade, u);
      s.now.low = low - s.low;
      s.now.high = high - s.high;
      s.now.own = Math.sin(TAU * s.rate * elapsed + s.phase) - Math.sin(s.phase);
    }
    for (let i = 0; i < marks.length; i++) {
      const m = marks[i], { a, b, share } = holds[i];
      const at = (y) => {
        const one = bend(stalks[a], y, wind);
        return share ? one + (bend(stalks[b], y, wind) - one) * share : one;
      };
      const push = at(m.y);
      // the stroke leans with the stalk where it stands
      const lean = (at(m.y + 4) - at(m.y - 4)) / 8;
      // the paint itself breathes a tenth of a pixel, wind or none, even where the stalk is rooted
      const turn = m.phase * TAU + elapsed * (0.9 + 0.6 * m.key);
      put(
        m.x + offsetX + push + Math.cos(turn) * 0.1 * live,
        m.y + (0.3 * push * push) / stalks[a].length + Math.sin(turn) * 0.07 * live,
        (m.dx + lean * m.dy) * stroke,
        m.dy * stroke,
        m.size, m.r, m.g, m.b, m.opacity, m.key, m.z,
      );
    }
  };
}

export function makeWeather(clouds, reeds) {
  const layers = { clouds: billows(clouds), reeds: cattails(reeds) };
  return {
    // mode is for the clouds only: 'air', 'drift' or 'off'
    draw(layer, elapsed, wind, stroke, offsetX, put, live = 1, mode = 'air') {
      const time = Number.isFinite(elapsed) ? Math.max(0, elapsed) : 0;
      layers[layer]?.(time, clamp(wind, 0, 1.6), clamp(stroke, 0, 1.6), offsetX || 0, put, clamp(live, 0, 1), mode);
    },
  };
}
