// The living painting's swirling currents (examples/living-painting/currents.js): one-way cloud
// drift, galaxy sky eddies, leaf and cloak eddies, rolling hills. Synthetic plans only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { currents, LOOP } from '../examples/living-painting/currents.js';

const HW = 1.2, HH = 0.9, PX = HW / 480; // 960 x 720 design px
const at = (X, Y) => [(X - 480) * PX, (Y - 360) * PX];

function plan() {
  const P = [];
  const add = (X, Y, kind, part = '', extra = {}) => {
    const [x, y] = at(X, Y);
    P.push({ x, y, ux: 1, uy: 0, half: 6 * PX, r: 40, g: 80, b: 160, size: 1, seen: 0.9, z: 0.4, kind, part, seed: 0.3, lit: false, ...extra });
  };
  for (let X = 4; X < 960; X += 8) for (let Y = 4; Y < 360; Y += 8) add(X, Y, 'sky_base');
  for (let X = 500; X < 640; X += 6) for (let Y = 60; Y < 120; Y += 6) add(X, Y, 'clouds');
  for (let X = 900; X < 960; X += 6) for (let Y = 150; Y < 190; Y += 6) add(X, Y, 'clouds'); // at the right edge
  for (let X = 600; X < 700; X += 5) for (let Y = 300; Y < 380; Y += 5) add(X, Y, 'tree', 'leaves_a', { lit: true, seed: 0.7 });
  for (let X = 640; X < 660; X += 5) add(X, 460, 'tree', 'trunk');
  for (let X = 0; X < 960; X += 10) { add(X, 420, 'far'); add(X, 560, 'near'); add(X, 680, 'foreground'); }
  for (let X = 128; X <= 215; X += 3) for (let Y = 456; Y <= 573; Y += 3) add(X, Y, 'character', 'cloak', { z: 0.07 });
  add(200, 420, 'character', 'head', { z: 0.07 });
  add(400, 400, 'mid');
  return P;
}
// interpret's fresh frame: every row at rest, tail .. dot along (ux, uy)
function fresh(P, extra = 3) {
  const N = P.length + extra, path = new Float32Array(N * 6), long = new Float32Array(N);
  const now = {};
  for (const k of ['r', 'g', 'b', 'size', 'seen', 'here', 'z']) now[k] = new Float32Array(N);
  P.forEach((m, j) => {
    for (let k = 0; k < 3; k++) { path[j * 6 + k * 2] = m.x + m.ux * (k - 1) * m.half; path[j * 6 + k * 2 + 1] = m.y + m.uy * (k - 1) * m.half; }
    long[j] = 2 * m.half;
    now.r[j] = m.r; now.g[j] = m.g; now.b[j] = m.b; now.size[j] = m.size; now.seen[j] = m.seen; now.z[j] = m.z;
  });
  for (let j = P.length; j < N; j++) { path.fill(7, j * 6, j * 6 + 6); now.seen[j] = 0.5; now.z[j] = 0.1; }
  return { n: N, now, places: 3, path, long };
}
const P = plan(), apply = currents(P, HW, HH);
const frameAt = t => apply(fresh(P), t);
const rows = kind => P.map((m, j) => (m.kind === kind ? j : -1)).filter(j => j >= 0);
const mid = (f, j) => [f.path[j * 6 + 2], f.path[j * 6 + 3]];

test('currents: P untouched, deterministic and seekable, seamless over 60 s, extra rows and depth untouched', () => {
  const before = JSON.stringify(P);
  const a = frameAt(17.3), b = frameAt(17.3);
  frameAt(3); // seek anywhere and back
  assert.deepEqual(Array.from(frameAt(17.3).path), Array.from(a.path));
  assert.deepEqual(Array.from(a.path), Array.from(b.path));
  assert.equal(JSON.stringify(P), before, 'the plan is never mutated');
  const s0 = frameAt(0), s60 = frameAt(LOOP), s120 = frameAt(2 * LOOP);
  for (let i = 0; i < P.length * 6; i++) {
    assert.ok(Math.abs(s0.path[i] - s60.path[i]) < 1e-5 && Math.abs(s0.path[i] - s120.path[i]) < 1e-5, `loop seam at ${i}`);
  }
  for (let j = P.length; j < a.n; j++) for (let i = 0; i < 6; i++) assert.equal(a.path[j * 6 + i], 7);
  const base = fresh(P);
  for (let j = 0; j < a.n; j++) assert.equal(a.now.z[j], base.now.z[j]);
  for (let j = 0; j < P.length; j++) {
    const l = Math.hypot(a.path[j * 6 + 2] - a.path[j * 6], a.path[j * 6 + 3] - a.path[j * 6 + 1]) + Math.hypot(a.path[j * 6 + 4] - a.path[j * 6 + 2], a.path[j * 6 + 5] - a.path[j * 6 + 3]);
    assert.ok(Math.abs(a.long[j] - l) < 1e-5, 'long recomputed');
  }
  // untouched roles: trunk, head, mid
  for (const j of P.map((m, j) => (m.part === 'trunk' || m.part === 'head' || m.kind === 'mid' ? j : -1)).filter(j => j >= 0)) {
    for (let i = 0; i < 6; i++) assert.equal(a.path[j * 6 + i], base.path[j * 6 + i]);
    assert.equal(a.now.r[j], base.now.r[j]);
  }
});

test('clouds: every mark drifts right, never back, one domain per loop, wrapping only offscreen', () => {
  const cs = rows('clouds'), { width, min } = apply.cloud;
  assert.ok(width >= 2 * HW && width < 2.2 * HW, `domain ${width / PX}px`);
  let prev = frameAt(0), wraps = 0;
  for (let t = 0.25; t <= LOOP; t += 0.25) {
    const f = frameAt(t);
    for (const j of cs) {
      const dx = f.path[j * 6 + 2] - prev.path[j * 6 + 2];
      if (dx < -HW) { // a wrap: from beyond the right edge to beyond the left
        wraps++;
        assert.ok(prev.path[j * 6 + 2] > HW && f.path[j * 6 + 2] < -HW, 'wraps offscreen');
        continue;
      }
      assert.ok(dx > 0, `cloud ${j} moved back ${dx / PX}px at ${t}`);
      assert.ok(Math.abs(dx) < 10 * PX, 'smooth');
    }
    prev = f;
  }
  assert.equal(wraps, cs.length, 'each mark crosses once per loop');
  assert.ok(min < -HW);
  // cohesion: the clump keeps its silhouette (pairwise spread stays within its orbits)
  const f = frameAt(9), g = frameAt(0), [a, b] = [cs[0], cs[30]];
  const d0 = Math.hypot(...[0, 1].map(k => g.path[a * 6 + 2 + k] - g.path[b * 6 + 2 + k]));
  const d1 = Math.hypot(...[0, 1].map(k => f.path[a * 6 + 2 + k] - f.path[b * 6 + 2 + k]));
  assert.ok(Math.abs(d1 - d0) < 15 * PX, 'no dispersal');
});

test('sky: eddy rings circulate at constant radius as curved tangent strokes, galaxy speeds; calm sky travels one way', () => {
  const sky = apply.eddies.sky;
  assert.equal(sky.length, 3);
  for (const e of sky) assert.ok(e.reff > 18 * PX && e.reff <= e.R, `eddy ${e.reff / PX}px`);
  const rings = rows('sky_base').filter(j => apply.modes[j] === 2), calm = rows('sky_base').filter(j => apply.modes[j] === 3);
  assert.ok(rings.length > 100 && calm.length > 500);
  const f = frameAt(0), g = frameAt(5);
  const speeds = new Set();
  for (const j of rings) {
    const rad = (h, e) => Math.hypot(mid(h, j)[0] - e.x, mid(h, j)[1] - e.y);
    const e = sky.find(e => rad(f, e) <= e.reff + 1e-6 && Math.abs(rad(f, e) - rad(g, e)) < 1e-4);
    assert.ok(e, 'on its circle');
    const turn = Math.abs(Math.atan2(Math.sin(Math.atan2(mid(g, j)[1] - e.y, mid(g, j)[0] - e.x) - Math.atan2(mid(f, j)[1] - e.y, mid(f, j)[0] - e.x)), Math.cos(Math.atan2(mid(g, j)[1] - e.y, mid(g, j)[0] - e.x) - Math.atan2(mid(f, j)[1] - e.y, mid(f, j)[0] - e.x))));
    speeds.add(Math.round((turn / (Math.PI * 2)) * 12)); // turns per 60 s
    // curved: the centre is off the chord tail -> dot
    const [x0, y0, x1, y1, x2, y2] = Array.from(g.path.subarray(j * 6, j * 6 + 6));
    const cross = (x2 - x0) * (y1 - y0) - (y2 - y0) * (x1 - x0);
    assert.ok(Math.abs(cross) > 0, 'a bowed stroke');
  }
  assert.deepEqual([...speeds].sort(), [1, 2, 3], 'inner rings turn faster');
  // arms: some ring marks are lit lighter than their painted colour, some lanes deeper
  const lit = rings.filter(j => g.now.g[j] > P[j].g + 15).length, deep = rings.filter(j => g.now.g[j] < P[j].g - 2).length;
  assert.ok(lit > rings.length * 0.1 && deep > 0, `${lit} lit, ${deep} deep`);
  // calm sky: displacement along its own direction grows monotonically while seen
  for (const j of calm.slice(0, 200)) {
    let prev = null;
    for (let t = 0; t < 15; t += 0.5) {
      const h = frameAt(t);
      const p = h.path.subarray(j * 6, j * 6 + 6), dx = p[4] - p[0], dy = p[5] - p[1], l = Math.hypot(dx, dy);
      const s = ((p[2] - P[j].x) * dx + (p[3] - P[j].y) * dy) / l; // along its own stroke
      if (prev && h.now.seen[j] > 0.3 && prev.seen > 0.3) assert.ok(s >= prev.s - 1e-6, 'one way');
      prev = { s, seen: h.now.seen[j] };
    }
  }
});

test('leaves, hills and cloak: modest eddies within bounds', () => {
  const base = fresh(P);
  for (let t = 0; t < LOOP; t += 1.7) {
    const f = frameAt(t);
    for (const j of rows('tree').filter(j => P[j].part === 'leaves_a')) {
      const d = Math.hypot(mid(f, j)[0] - mid(base, j)[0], mid(f, j)[1] - mid(base, j)[1]);
      assert.ok(d <= 16.01 * PX, `leaf ${d / PX}px`);
    }
    for (const k of ['far', 'near', 'foreground']) for (const j of rows(k)) {
      const d = Math.hypot(mid(f, j)[0] - P[j].x, mid(f, j)[1] - P[j].y);
      assert.ok(d < 7 * PX, `hill ${d / PX}px`);
    }
    for (const j of rows('character').filter(j => P[j].part === 'cloak')) {
      const [x, y] = mid(f, j), X = x / PX + 480, Y = y / PX + 360;
      assert.ok(X > 117 && X < 226 && Y > 445 && Y < 584, `cloak paint at ${X},${Y}`);
    }
  }
  const cloakRings = rows('character').filter(j => apply.modes[j] === 6);
  assert.ok(cloakRings.length > 50, `${cloakRings.length} cloak ring marks`);
  const [e1, e2] = apply.eddies.cloak;
  assert.ok(Math.abs(e1.x / PX + 480 - 179) < 2 && Math.abs(e1.y / PX + 360 - 517) < 2, 'eddy from the bbox');
  assert.ok(Math.abs(e2.x / PX + 480 - 206) < 2 && Math.abs(e2.y / PX + 360 - 494) < 2);
  const f = frameAt(7);
  assert.ok(cloakRings.some(j => f.now.r[j] > P[j].r + 40), 'gold highlights');
  // hills roll right: the wave pattern travels +x
  const j = rows('far')[40];
  assert.notDeepEqual(mid(frameAt(0), j), mid(frameAt(2), j));
});
