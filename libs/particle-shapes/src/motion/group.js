/* ============================================================
   A FLOATING GROUP

   Bodies that float about their places, may gather in small clusters, and may be joined by a thread.
   This file checks what it is told, joins the three motions, and hands back one frame it writes over each time.
   It paints nothing and asks nothing of a host.
   Takes from: ./float.js, ./clusters.js, ./thread.js.
   ============================================================ */
import { makeMotion } from './float.js';
import { makeClusters } from './clusters.js';
import { makeGoldenThread } from './thread.js';

const TAU = Math.PI * 2;
const CAMERA = { cx: 480, cy: 360, focal: 1150, width: 960, height: 720 };
// `repulsion` and `thread.tension` multiply forces (1 = designed). Far above this the simulation can blow up.
const MAX_GAIN = 4;

const fail = (why) => {
  throw new TypeError(`createFloatingGroup: ${why}`);
};

// Finite once held in a Float32Array, too.
const held = (v) => typeof v === 'number' && Number.isFinite(Math.fround(v));

function number(v, name, ok) {
  if (!held(v) || !ok(v)) fail(`${name} is out of range`);
  return v;
}

export function createFloatingGroup(options = {}) {
  const {
    actors,
    thread,
    repulsion = 1,
    clusters = false,
    period = 144,
    seed = 0xca4e5,
    clusterSeed = 0xc1a573,
    camera = CAMERA,
  } = options;
  if (!Array.isArray(actors)) fail('actors must be an array');

  const n = actors.length;
  const X0 = new Float32Array(n), Y0 = new Float32Array(n), Z0 = new Float32Array(n), RW = new Float32Array(n);
  const indexOf = new Map();
  for (let i = 0; i < n; i++) {
    const a = actors[i] || {};
    if (typeof a.id !== 'string' || !a.id) fail(`actor ${i} needs a nonempty string id`);
    if (indexOf.has(a.id)) fail(`actor id "${a.id}" is used twice`);
    if (!held(a.x) || !held(a.y) || !held(a.z)) fail(`actor "${a.id}" needs finite x, y and z`);
    if (!held(a.radius) || !(Math.fround(a.radius) > 0)) fail(`actor "${a.id}" needs a positive radius`);
    indexOf.set(a.id, i);
    X0[i] = a.x;
    Y0[i] = a.y;
    Z0[i] = a.z;
    RW[i] = a.radius;
  }

  const route = [];
  if (thread) {
    if (!Array.isArray(thread.follows)) fail('thread.follows must be an array');
    const seen = new Set();
    for (const id of thread.follows) {
      if (!indexOf.has(id)) fail(`thread follows unknown id "${id}"`);
      if (seen.has(id)) fail(`thread follows "${id}" twice`);
      seen.add(id);
      route.push(indexOf.get(id));
    }
  }

  const positive = (v) => v > 0;
  const gain = (v) => v >= 0 && v <= MAX_GAIN;
  const any = () => true;
  number(period, 'period', positive);
  const view = { ...CAMERA, ...camera };
  const settings = {
    cx: number(view.cx, 'camera.cx', any),
    cy: number(view.cy, 'camera.cy', any),
    focal: number(view.focal, 'camera.focal', positive),
    width: number(view.width, 'camera.width', positive),
    height: number(view.height, 'camera.height', positive),
    seed: number(seed, 'seed', any),
    clusterSeed: number(clusterSeed, 'clusterSeed', any),
    tension: thread ? number(thread.tension ?? 1, 'thread.tension', gain) : 0,
    repulsion: number(repulsion, 'repulsion', gain),
  };

  const motion = n ? makeMotion(X0, Y0, Z0, RW, route, settings) : null;
  const gathering = clusters && n > 1 ? makeClusters(X0, Y0, Z0, RW, motion.move, settings) : null;
  // A thread that follows one body is a single sample at its centre.
  const strand = route.length > 0 ? makeGoldenThread(X0, Y0, Z0, route, settings) : null;
  const S = strand ? strand.S : 0;

  const frame = {
    x: X0.slice(),
    y: Y0.slice(),
    z: Z0.slice(),
    thread: {
      x: new Float32Array(S),
      y: new Float32Array(S),
      z: new Float32Array(S),
      anchorSamples: strand ? strand.anchorSamples : new Int32Array(0),
    },
    waves: gathering ? gathering.waves : [],
  };
  const { x, y, z, waves } = frame;
  const { x: tx, y: ty, z: tz } = frame.thread;

  const blank = (w) => {
    w.x = 0;
    w.y = 0;
    w.z = 0;
    w.radius = 0;
    w.alpha = 0;
  };

  function at(seconds, gather = 1) {
    if (!motion) return frame;
    const t = Number.isFinite(seconds) ? seconds : 0;
    const th = ((((t % period) + period) % period) / period) * TAU;
    const g = Number.isFinite(gather) ? Math.max(0, gather) : 1;

    const clustered = gathering !== null && g > 0;
    if (clustered) gathering.move(th, x, y, z, g);
    else motion.move(th, x, y, z);

    for (let i = 0; i < n; i++) {
      if (!Number.isFinite(x[i])) x[i] = X0[i];
      if (!Number.isFinite(y[i])) y[i] = Y0[i];
      if (!Number.isFinite(z[i])) z[i] = Z0[i];
    }
    for (let i = 0; i < waves.length; i++) {
      const w = waves[i];
      if (!clustered || !Number.isFinite(w.x + w.y + w.z + w.radius + w.alpha)) blank(w);
    }

    if (strand) {
      strand.sample(th, x, y, z, tx, ty, tz);
      for (let k = 0; k < S; k++) {
        if (!Number.isFinite(tx[k])) tx[k] = 0;
        if (!Number.isFinite(ty[k])) ty[k] = 0;
        if (!Number.isFinite(tz[k])) tz[k] = 0;
      }
    }
    return frame;
  }

  return Object.freeze({
    ids: Object.freeze(Array.from(indexOf.keys())),
    period,
    at,
    frame,
  });
}
