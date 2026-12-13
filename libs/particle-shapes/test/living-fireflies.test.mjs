// The living painting's fireflies (examples/living-painting/fireflies.js): tiny shaded 3D spheres
// appended after a scene's rows. Synthetic scene only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { withFireflies, FIREFLIES, fireflyRadiusPx } from '../examples/living-painting/fireflies.js';

const PX = 400; // px per painter unit at the default 2.4-wide frame

// a tiny synthetic scene with its own reusable output (3 rows, 3 places)
function fakeScene() {
  const n = 3, places = 3;
  const now = {};
  for (const k of ['r', 'g', 'b', 'size', 'seen', 'here', 'z']) now[k] = new Float32Array(n);
  const path = new Float32Array(n * places * 2), long = new Float32Array(n);
  const out = { n, now, places, path, long };
  return {
    duration: 12,
    tag: 'kept',
    frame(t) {
      for (let i = 0; i < n; i++) {
        now.r[i] = 10 + i; now.g[i] = 20 + i; now.b[i] = 30 + i; now.size[i] = 1 + i;
        now.seen[i] = 0.5; now.here[i] = 1; now.z[i] = 0.1 * i;
        for (let k = 0; k < places; k++) { path[(i * places + k) * 2] = i + k * 0.01 + t; path[(i * places + k) * 2 + 1] = -i; }
        long[i] = 0.02;
      }
      return out;
    },
  };
}
const snap = o => ({ n: o.n, z: Array.from(o.now.z.subarray(0, o.n)), seen: Array.from(o.now.seen.subarray(0, o.n)), path: Array.from(o.path.subarray(0, o.n * o.places * 2)), size: Array.from(o.now.size.subarray(0, o.n)) });
const ROWS = 21;
const fly = (o, k, base = 3) => base + k * ROWS;
const centre = (o, k) => { const j = fly(o, k) + ROWS - 1; return [o.path[j * o.places * 2], o.path[j * o.places * 2 + 1]]; };

test('appends firefly rows after the scene rows, which are preserved', () => {
  const s = fakeScene(), ff = withFireflies(s);
  assert.equal(ff.tag, 'kept');
  assert.equal(ff.duration, 12);
  const ref = s.frame(3.3);
  const want = snap(ref);
  const o = ff.frame(3.3);
  assert.equal(o.places, 3);
  assert.equal(o.n, 3 + FIREFLIES.length * ROWS);
  assert.equal(ff.fireflies, FIREFLIES.length);
  assert.ok(FIREFLIES.length >= 6 && FIREFLIES.length <= 10);
  for (let i = 0; i < 3; i++) {
    assert.equal(o.now.r[i], ref.now.r[i]); assert.equal(o.now.size[i], ref.now.size[i]);
    assert.equal(o.now.z[i], ref.now.z[i]); assert.equal(o.long[i], ref.long[i]);
  }
  assert.deepEqual(Array.from(o.path.subarray(0, 18)), want.path);
  for (let j = 3; j < o.n; j++) {
    assert.ok(Number.isFinite(o.now.z[j]) && Number.isFinite(o.path[j * 6]));
    assert.equal(o.long[j], 0);
    assert.equal(o.now.here[j], 1);
    assert.ok(o.now.seen[j] >= 0 && o.now.seen[j] <= 1);
    assert.ok(o.now.r[j] <= 255 && o.now.g[j] <= 255 && o.now.b[j] <= 255);
    // warm: red and green high, blue lowest
    assert.ok(o.now.b[j] <= o.now.r[j] && o.now.b[j] <= o.now.g[j]);
  }
});

test('mix 0 is the original daylight: no rows added', () => {
  const s = fakeScene(), ff = withFireflies(s, { mix: 0 });
  assert.equal(ff.frame(2).n, 3);
  const half = withFireflies(fakeScene(), { mix: 0.5 }).frame(2), full = withFireflies(fakeScene(), { mix: 1 }).frame(2);
  const sum = o => { let a = 0; for (let j = 3; j < o.n; j++) a += o.now.seen[j]; return a; };
  assert.ok(sum(half) > 0 && sum(half) < sum(full));
});

test('every row keeps a constant z across frames; centres are distinct; spheres have depth extent', () => {
  const ff = withFireflies(fakeScene());
  const z0 = Array.from(ff.frame(0).now.z), z1 = Array.from(ff.frame(7.77).now.z);
  assert.deepEqual(z0, z1);
  const centres = FIREFLIES.map(f => f.z);
  assert.equal(new Set(centres).size, centres.length);
  const o = ff.frame(1);
  FIREFLIES.forEach((f, k) => {
    let lo = Infinity, hi = -Infinity;
    for (let j = fly(o, k) + 2; j < fly(o, k) + ROWS; j++) { lo = Math.min(lo, o.now.z[j]); hi = Math.max(hi, o.now.z[j]); }
    assert.ok(hi - lo > 0.005 && hi - lo < 0.02, `extent ${hi - lo}`);
    // never crosses a neighbouring layer: far .33 cottage .24 tree .14 character .07 grass -.01
    for (const L of [0.33, 0.24, 0.14, 0.07, -0.01]) assert.ok(!(lo < L && hi > L), `fly ${k} straddles ${L}`);
    // the core sits in front of the shell, the glow behind
    assert.ok(o.now.z[fly(o, k) + ROWS - 1] <= lo + 1e-9);
    assert.ok(o.now.z[fly(o, k)] > hi - 1e-9);
  });
  // at least one behind the tree (near the trunk) and one behind the traveler (near them)
  assert.ok(FIREFLIES.some(f => f.z > 0.14 && f.z < 0.24 && Math.abs(f.x + 0.28) < 0.05));
  assert.ok(FIREFLIES.some(f => f.z > 0.07 && f.z < 0.14 && Math.abs(f.x + 0.57) < 0.06 && Math.abs(f.y - 0.34) < 0.08));
});

test('deterministic, seekable, and periodic every 12 s', () => {
  const a = withFireflies(fakeScene(), { seed: 3 }), b = withFireflies(fakeScene(), { seed: 3 });
  for (const t of [0, 1.25, 5.5, 11.9]) {
    const sa = snap(a.frame(t)), sb = snap(b.frame(t + 12));
    const sc = snap(b.frame(t - 24));
    // the fake scene's own path depends on raw t, so compare firefly rows only (t mod 12 can
    // differ in the last float bit, so within a hair)
    const near = (p, q) => { assert.equal(p.length, q.length); for (let i = 0; i < p.length; i++) assert.ok(Math.abs(p[i] - q[i]) < 1e-5); };
    near(sa.seen.slice(3), sb.seen.slice(3));
    near(sa.path.slice(18), sb.path.slice(18));
    near(sa.path.slice(18), sc.path.slice(18));
  }
  // seeking backwards gives the same as a fresh instance
  a.frame(9); const back = snap(a.frame(2)), fresh = snap(withFireflies(fakeScene(), { seed: 3 }).frame(2));
  assert.deepEqual(back, fresh);
  // seamless: tiny step across the loop boundary moves very little
  const e = snap(a.frame(11.999)).path.slice(18), s = snap(a.frame(0)).path.slice(18);
  for (let i = 0; i < e.length; i++) assert.ok(Math.abs(e[i] - s[i]) < 0.001);
});

test('perspective: nearer fireflies are larger, radii ~1.3..2.8 px', () => {
  const o = withFireflies(fakeScene()).frame(4);
  const order = FIREFLIES.map((f, k) => k).sort((p, q) => FIREFLIES[q].z - FIREFLIES[p].z); // far -> near
  let prev = 0;
  for (const k of order) {
    const r = fireflyRadiusPx(FIREFLIES[k].z);
    assert.ok(r >= 1.2 && r <= 2.9, `radius ${r}`);
    assert.ok(r > prev); prev = r;
    // measured shell radius on screen matches
    const [cx, cy] = centre(o, k);
    let m = 0;
    for (let j = fly(o, k) + 2; j < fly(o, k) + ROWS - 1; j++) m = Math.max(m, Math.hypot(o.path[j * 6] - cx, o.path[j * 6 + 1] - cy) * PX);
    assert.ok(Math.abs(m - r) < 0.05, `shell ${m} vs ${r}`);
    // dot sizes scale with it (core size in painter units, 7.5 px each)
    assert.ok(Math.abs(o.now.size[fly(o, k) + ROWS - 1] * 7.5 - r * 1.8) < 1e-4);
  }
});

test('near hemisphere is brighter; flights stay tiny (10..42 px) and clear of the window', () => {
  const ff = withFireflies(fakeScene());
  const o = ff.frame(6);
  for (let k = 0; k < FIREFLIES.length; k++) {
    let front = 0, back = 0, nf = 0, nb = 0;
    const zc = FIREFLIES[k].z;
    for (let j = fly(o, k) + 2; j < fly(o, k) + ROWS - 1; j++) {
      const lum = o.now.r[j] + o.now.g[j] + o.now.b[j];
      if (o.now.z[j] < zc) { front += lum * o.now.seen[j]; nf++; } else { back += lum * o.now.seen[j]; nb++; }
    }
    assert.ok(front / nf > back / nb);
  }
  const lo = FIREFLIES.map(() => [Infinity, Infinity]), hi = FIREFLIES.map(() => [-Infinity, -Infinity]);
  for (let t = 0; t < 12; t += 0.05) {
    const f = ff.frame(t);
    FIREFLIES.forEach((_, k) => {
      const [x, y] = centre(f, k);
      lo[k][0] = Math.min(lo[k][0], x); lo[k][1] = Math.min(lo[k][1], y);
      hi[k][0] = Math.max(hi[k][0], x); hi[k][1] = Math.max(hi[k][1], y);
      assert.ok(Math.hypot(x - 0.54, y - 0.2) > 0.1, 'near the cottage window');
      assert.ok(y < 0.64 && y > -0.9 && Math.abs(x) < 1.2);
    });
  }
  FIREFLIES.forEach((_, k) => {
    const span = Math.max(hi[k][0] - lo[k][0], hi[k][1] - lo[k][1]) * PX;
    assert.ok(span >= 10 && span <= 42, `flight ${span}px`);
  });
  // the one behind the trunk really crosses it
  const k = FIREFLIES.findIndex(f => f.z > 0.14 && Math.abs(f.x + 0.28) < 0.05);
  assert.ok(lo[k][0] < -0.285 && hi[k][0] > -0.275);
});

test('pulses independently and slowly', () => {
  const ff = withFireflies(fakeScene());
  const core = (o, k) => o.now.seen[fly(o, k) + ROWS - 1];
  const series = FIREFLIES.map(() => []);
  for (let t = 0; t < 12; t += 0.25) { const o = ff.frame(t); FIREFLIES.forEach((_, k) => series[k].push(core(o, k))); }
  for (const s of series) {
    assert.ok(Math.max(...s) - Math.min(...s) > 0.2);
    for (let i = 1; i < s.length; i++) assert.ok(Math.abs(s[i] - s[i - 1]) < 0.25); // slow
  }
  assert.notDeepEqual(series[0], series[1]);
});

test('reuses its buffers between frames', () => {
  const ff = withFireflies(fakeScene());
  const a = ff.frame(1), r = a.now.r, p = a.path;
  const b = ff.frame(5);
  assert.equal(a, b); assert.equal(b.now.r, r); assert.equal(b.path, p);
});
