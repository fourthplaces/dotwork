/* ============================================================
   CLOUD MOTION: every cloud dab is a Lagrangian parcel carried by the moist air.

   Pure: no DOM. The dabs live in the bank's travelling frame. Each fixed tick the air is stepped,
   then each CLOUD dab takes up the air's velocity where the dab now is, with a little inertia and a
   weak pull home that keeps the silhouette. How it looks follows the condensed water it has moved
   into, against what it was painted with.
   ============================================================ */
import { CLOUD } from './picture-clouds.js';
import { moistAir } from './moist-air.js';

const HZ = 24, H = 1 / HZ,
  CATCHUP = 12 * HZ, // most ticks run for one frame
  LIMIT_X = 24, LIMIT_Y = 28, // page px, approached smoothly
  HOME = 0.11, // 1/s, the pull back to the painting
  TAKE_UP = 1 - Math.exp(-H / 0.6), // a dab's inertia
  PHASE = 1 - Math.exp(-H / 0.8), // smoothing of its look
  VANISH = 1 - Math.exp(-H / 1.6); // slower, so a thin edge fades without shimmer

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  smooth = (lo, hi, v) => {
    const t = clamp((v - lo) / (hi - lo), 0, 1);
    return t * t * (3 - 2 * t);
  },
  soft = (v, limit) => limit * Math.tanh(v / limit);

/** config.air: an air already made, in place of moistAir (same contract) */
export function cloudMotion({ roles, x, y, count, config = {} }) {
  const strength = config.strength ?? 1,
    air = config.air ?? moistAir({ roles, x, y, count, config });
  const slot = new Int32Array(count).fill(-1);
  let n = 0;
  for (let i = 0; i < count; i++) if (roles[i] === CLOUD) slot[i] = n++;
  const home = new Int32Array(n);
  for (let i = 0; i < count; i++) if (slot[i] >= 0) home[slot[i]] = i;

  // displacement, velocity and phase change now; displacement and phase one tick ago
  const dx = new Float32Array(n), dy = new Float32Array(n), vx = new Float32Array(n),
    vy = new Float32Array(n), phase = new Float32Array(n), px = new Float32Array(n),
    py = new Float32Array(n), was = new Float32Array(n), initial = new Float32Array(n),
    // how nearly a thin edge dab's water is all gone, now and one tick ago
    gone = new Float32Array(n), goneWas = new Float32Array(n);
  const s = { vx: 0, vy: 0, liquid: 0, initial: 0 };
  let start = null, done = 0, lastT = 0, lastDrift = 0, alpha = 0;

  function reset(t, drift) {
    air.reset();
    for (const a of [dx, dy, vx, vy, phase, px, py, was, gone, goneWas]) a.fill(0);
    for (let k = 0; k < n; k++) {
      const i = home[k];
      air.sample(x[i], y[i], s);
      initial[k] = s.initial;
    }
    start = lastT = t;
    lastDrift = drift;
    done = 0;
    alpha = 0;
  }

  function tick() {
    for (let k = 0; k < n; k++) {
      const i = home[k];
      px[k] = dx[k];
      py[k] = dy[k];
      was[k] = phase[k];
      air.sample(x[i] + soft(dx[k], LIMIT_X), y[i] + soft(dy[k], LIMIT_Y), s);
      vx[k] += (s.vx * strength - vx[k]) * TAKE_UP;
      vy[k] += (s.vy * strength - vy[k]) * TAKE_UP;
      dx[k] += (vx[k] - HOME * dx[k]) * H;
      dy[k] += (vy[k] - HOME * dy[k]) * H;
      // (the floor keeps a trace of water at a thin edge from counting as a whole cloud)
      const change = clamp((s.liquid - initial[k]) / (initial[k] + 0.35), -1, 1) * Math.min(1, strength);
      phase[k] += (change - phase[k]) * PHASE;
      // only tenuous paint (about .02 to .4 g/kg, eased at both ends) that has all but evaporated
      const thin = smooth(0.02, 0.08, initial[k]) * (1 - smooth(0.2, 0.4, initial[k])),
        lost = thin > 0 ? thin * smooth(0.6, 0.95, 1 - s.liquid / initial[k]) * Math.min(1, strength) : 0;
      goneWas[k] = gone[k];
      gone[k] += (lost - gone[k]) * VANISH;
    }
  }

  return {
    begin(t, drift, breeze, gain, windAt) {
      if (start === null || t < lastT) reset(t, drift);
      const at = (t - start) * HZ, due = Math.floor(at + 1e-6), span = t - lastT;
      if (due - done > CATCHUP) done = due - CATCHUP;
      while (done < due) {
        const when = start + ++done * H,
          u = span > 0 ? clamp((when - lastT) / span, 0, 1) : 1;
        air.step(H, lastDrift + (drift - lastDrift) * u, windAt, breeze, gain, when);
        tick();
      }
      alpha = clamp(at - due, 0, 1);
      lastT = t;
      lastDrift = drift;
    },
    /** displacement from (x[i] + drift, y[i]); the frame shows one tick behind, between two ticks */
    pose(i, out) {
      const k = slot[i];
      if (k < 0) {
        out.x = out.y = out.turn = 0;
        out.opacity = out.size = 1;
        return out;
      }
      out.x = soft(px[k] + (dx[k] - px[k]) * alpha, LIMIT_X);
      out.y = soft(py[k] + (dy[k] - py[k]) * alpha, LIMIT_Y);
      // the stroke leans with its climb or fall
      out.turn = 0.22 * Math.tanh((vy[k] - HOME * dy[k]) / 8);
      const c = was[k] + (phase[k] - was[k]) * alpha,
        edge = 1 - clamp((initial[k] - 0.15) / 0.65, 0, 1); // only thin paint may nearly evaporate
      out.opacity = (1 + c * (c < 0 ? 0.18 + 0.42 * edge : 0.2)) *
        (1 - 0.45 * (goneWas[k] + (gone[k] - goneWas[k]) * alpha));
      out.size = 1 + c * (c < 0 ? 0.14 : 0.18);
      return out;
    },
  };
}
