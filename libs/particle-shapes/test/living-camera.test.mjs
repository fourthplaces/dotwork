// The living painting's camera (examples/living-painting/camera.js): far-to-near depth order and a
// subtle, seamless multiplane drift. Synthetic frames only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { camera, depthOrder, depthWeight, planeAt, overscanOf, CAMERA } from '../examples/living-painting/camera.js';

const FW = 2.4, FH = 1.8, PX = 960 / FW; // reference pixels per page unit (960 x 720)
const OPT = { frameWidth: FW, frameHeight: FH, duration: 12 };
const ROWS = ['r', 'g', 'b', 'size', 'seen', 'here', 'z'];

// a frame shaped like interpret()'s: rows given as { z, x, y, size, tag }; marks are short strokes
function frameOf(rows) {
  const n = rows.length, places = 3;
  const now = Object.fromEntries(ROWS.map(k => [k, new Float32Array(n)]));
  const path = new Float32Array(n * places * 2), long = new Float32Array(n);
  rows.forEach((m, j) => {
    for (let k = 0; k < places; k++) {
      path[(j * places + k) * 2] = m.x + (k - 1) * 0.01;
      path[(j * places + k) * 2 + 1] = m.y + (k - 1) * 0.005;
    }
    long[j] = 2 * Math.hypot(0.01, 0.005);
    now.r[j] = m.tag; now.g[j] = j; now.b[j] = 0;
    now.size[j] = m.size ?? 1; now.seen[j] = 1; now.here[j] = 1; now.z[j] = m.z;
  });
  return { n, now, places, path, long };
}
const LAYERS = [
  ['sky', 0.45], ['far', 0.33], ['mid', 0.24], ['tree', 0.14], ['traveler', 0.07], ['foreground', -0.01],
];
// interpreter order: back to front by layer, then glows/leaves appended at the end
function scene() {
  const rows = [];
  LAYERS.forEach(([, z], tag) => {
    for (let i = 0; i < 4; i++) rows.push({ z, x: -1 + 0.6 * i, y: -0.6 + 0.3 * tag, tag });
  });
  // a free leaf appended after everything: tree depth, slightly nearer than the tree host
  rows.push({ z: 0.13, x: 0.1, y: 0.2, tag: 99 });
  return rows;
}
const markAt = (f, i) => [f.path[(i * 3 + 1) * 2], f.path[(i * 3 + 1) * 2 + 1]];

test('rows come out far to near; the appended free leaf is painted behind the traveler', () => {
  const cam = camera({ ...OPT, moving: false });
  const f = cam.project(frameOf(scene()), 0);
  const z = Array.from(f.now.z.subarray(0, f.n));
  for (let i = 1; i < f.n; i++) assert.ok(z[i - 1] >= z[i], `row ${i}: ${z[i - 1]} then ${z[i]}`);
  const tags = Array.from(f.now.r.subarray(0, f.n));
  const leaf = tags.indexOf(99), traveler = tags.indexOf(4), tree = tags.lastIndexOf(3);
  assert.ok(leaf > tree && leaf < traveler, `tree ${tree} < leaf ${leaf} < traveler ${traveler}`);
  // ties keep the interpreter's order (g holds the source row)
  for (let i = 1; i < f.n; i++) if (z[i - 1] === z[i]) assert.ok(f.now.g[i - 1] < f.now.g[i]);
});

test('depthOrder is stable and sorts whole marks', () => {
  const z = Float32Array.from([0.1, 0.4, 0.1, 0.4, -0.01, 0.2]);
  assert.deepEqual(Array.from(depthOrder(z, 6)), [1, 3, 5, 0, 2, 4]);
  const into = new Uint32Array(10);
  assert.deepEqual(Array.from(depthOrder(z, 3, into)), [1, 0, 2]);
});

test('the order is learned once and the same output is reused every frame', () => {
  const cam = camera(OPT);
  const src = frameOf(scene());
  const a = cam.project(src, 1);
  const first = Array.from(cam.order);
  const path = a.path;
  // depths change after the first frame (they should not): the cached order stands
  src.now.z.reverse();
  const b = cam.project(src, 2);
  assert.equal(a, b);
  assert.equal(b.path, path);
  assert.deepEqual(Array.from(cam.order), first);
  cam.reset(); // a new scene: learned again
  cam.project(src, 2);
  assert.notDeepEqual(Array.from(cam.order), first);
});

test('a still camera only reorders: every mark is where the interpreter put it', () => {
  const src = frameOf(scene());
  const cam = camera({ ...OPT, moving: false });
  for (const t of [0, 3.3, 7.9]) {
    const f = cam.project(src, t);
    for (let i = 0; i < f.n; i++) {
      const s = f.now.g[i];
      for (let q = 0; q < 6; q++) assert.equal(f.path[i * 6 + q], src.path[s * 6 + q]);
      assert.equal(f.long[i], src.long[s]);
      assert.equal(f.now.size[i], src.now.size[s]);
    }
  }
});

test('every colour/visibility/depth column is carried by source row, moving or still', () => {
  const src = frameOf(scene());
  src.now.b.forEach((_, j, b) => { b[j] = 0.01 * j; src.now.seen[j] = 0.5 + 0.01 * j; src.now.here[j] = 1 - 0.01 * j; });
  for (const moving of [true, false]) {
    const f = camera({ ...OPT, moving }).project(src, 5.1);
    for (let i = 0; i < f.n; i++) {
      const s = f.now.g[i];
      for (const k of ['r', 'g', 'b', 'seen', 'here', 'z']) assert.equal(f.now[k][i], src.now[k][s], `${k}[${i}]`);
    }
  }
});

test('each mark keeps its own chance (the painter default keyed by its source row)', () => {
  const src = frameOf(scene());
  const f = camera(OPT).project(src, 0);
  for (let i = 0; i < f.n; i++) {
    const s = f.now.g[i];
    assert.equal(f.keys[i], Math.fround(Math.abs((Math.sin(s * 12.9898) * 43758.5453) % 1)));
  }
});

test('parallax by depth at 960 px: sky barely moves, foreground at most ~10-12 px', () => {
  const peak = z => {
    let side = 0, lift = 0, zoom = 0;
    for (let t = 0; t <= 12; t += 0.05) {
      const p = planeAt(z, t, OPT);
      side = Math.max(side, Math.abs(p.x) * PX);
      lift = Math.max(lift, Math.abs(p.y) * PX);
      zoom = Math.max(zoom, p.zoom - 1);
    }
    return { side, lift, zoom };
  };
  const want = { 0.45: [0.8, 2], 0.33: [2, 3.5], 0.24: [3, 5], 0.14: [5, 7], 0.07: [6.5, 9], '-0.01': [8.5, 10.5] };
  let last = 0;
  for (const [z, [lo, hi]] of Object.entries(want)) {
    const p = peak(Number(z));
    assert.ok(p.side >= lo && p.side <= hi, `z ${z}: ${p.side.toFixed(2)} px`);
    assert.ok(p.side > last, 'nearer moves more');
    last = p.side;
    assert.ok(p.lift <= 2, `z ${z}: vertical ${p.lift.toFixed(2)} px`);
    assert.ok(p.zoom < 0.008, `z ${z}: zoom ${p.zoom}`);
    // at the frame's edge (480 px out) the dolly adds a little: still within ~12 px each side
    assert.ok(p.side + p.zoom * 480 * overscanOf(OPT) <= 12.5, `z ${z} edge travel`);
  }
  // nothing beyond the near plane moves more than the near plane
  assert.equal(depthWeight(-0.5), 1);
  assert.equal(depthWeight(2), 0);
});

test('one smooth period per scene: still at t = 0, seamless at the loop, slow between', () => {
  const src = frameOf(scene());
  const cam = camera(OPT);
  const snap = t => Array.from(cam.project(src, t).path.subarray(0, src.n * 6));
  const over = overscanOf(OPT);
  const at0 = snap(0), at12 = snap(12), at24 = snap(24);
  for (let q = 0; q < at0.length; q++) {
    const s = cam.project(src, 0).now.g[Math.floor(q / 6)];
    assert.ok(Math.abs(at0[q] - src.path[s * 6 + (q % 6)] * over) < 1e-6, 'centred composition at t = 0');
    assert.ok(Math.abs(at0[q] - at12[q]) < 1e-5 && Math.abs(at0[q] - at24[q]) < 1e-5, 'seamless');
  }
  // per 60 fps frame nothing moves more than a few hundredths of a pixel
  let worst = 0;
  for (let t = 0; t < 12; t += 1 / 60) {
    const a = snap(t), b = snap(t + 1 / 60);
    for (let q = 0; q < a.length; q++) worst = Math.max(worst, Math.abs(a[q] - b[q]) * PX);
  }
  assert.ok(worst < 0.1, `fastest ${worst.toFixed(3)} px/frame`);
});

test('a mark moves as a unit: size and long scale with its path; projection matches planeAt', () => {
  const src = frameOf(scene());
  const cam = camera(OPT);
  const t = 4.2, f = cam.project(src, t);
  for (let i = 0; i < f.n; i++) {
    const s = f.now.g[i], p = planeAt(src.now.z[s], t, OPT);
    let len = 0;
    for (let k = 1; k < 3; k++) {
      const o = i * 6 + k * 2;
      len += Math.hypot(f.path[o] - f.path[o - 2], f.path[o + 1] - f.path[o - 1]);
    }
    assert.ok(Math.abs(len - f.long[i]) < 1e-5, 'long is the drawn length');
    assert.ok(Math.abs(f.long[i] - src.long[s] * p.k) < 1e-6);
    assert.ok(Math.abs(f.now.size[i] - src.now.size[s] * p.k) < 1e-5);
    const [x, y] = markAt(f, i);
    assert.ok(Math.abs(x - (src.path[s * 6 + 2] * p.k + p.x)) < 1e-5);
    assert.ok(Math.abs(y - (src.path[s * 6 + 3] * p.k + p.y)) < 1e-5);
  }
});

test('the same transform in solo and full: a mark moves by its depth, not its company', () => {
  const all = scene();
  const solo = all.filter(m => m.tag === 3 || m.tag === 99); // the tree and its leaf
  const full = camera(OPT), alone = camera(OPT);
  for (const t of [1, 5.5, 9]) {
    const a = full.project(frameOf(all), t), b = alone.project(frameOf(solo), t);
    const pos = (f, tag) => { const out = []; for (let i = 0; i < f.n; i++) if (f.now.r[i] === tag) out.push(markAt(f, i)); return out; };
    for (const tag of [3, 99]) assert.deepEqual(pos(a, tag), pos(b, tag));
  }
});

test('the overscan is just enough that a full-frame backdrop never shows its edge', () => {
  const over = overscanOf(OPT);
  assert.ok(over > 1 && over < 1.006, `overscan ${over}`);
  assert.equal(overscanOf({ ...OPT, moving: false }), 1);
  const hw = FW / 2, hh = FH / 2;
  // the backdrop's corners, pushed by the farthest plane's whole travel, still cover the frame
  for (let t = 0; t < 12; t += 0.1) {
    const p = planeAt(CAMERA.far, t, OPT);
    assert.ok(hw * p.k - Math.abs(p.x) >= hw, `t ${t}: x edge`);
    assert.ok(hh * p.k - Math.abs(p.y) >= hh, `t ${t}: y edge`);
  }
});

// a sorted source that reuses its buffers (keys included) and rewrites them between frames
function sortedScene() {
  const src = frameOf(scene().sort((a, b) => b.z - a.z));
  src.sorted = true;
  src.keys = Float32Array.from({ length: src.n }, (_, i) => i / 100);
  return src;
}
const identity = n => Array.from({ length: n }, (_, i) => i);

test('a sorted frame is followed row for row, with fresh keys and depth weights', () => {
  const src = sortedScene(), cam = camera(OPT), t = 4.2;
  const check = () => {
    const f = cam.project(src, t);
    assert.deepEqual(Array.from(cam.order), identity(src.n));
    assert.deepEqual(Array.from(f.keys.subarray(0, f.n)), Array.from(src.keys));
    for (const k of ['r', 'g', 'b', 'seen', 'here', 'z']) {
      assert.deepEqual(Array.from(f.now[k].subarray(0, f.n)), Array.from(src.now[k]), k);
    }
    for (let i = 0; i < f.n; i++) {
      const p = planeAt(src.now.z[i], t, OPT);
      assert.ok(Math.abs(f.path[i * 6 + 2] - (src.path[i * 6 + 2] * p.k + p.x)) < 1e-5);
      assert.ok(Math.abs(f.path[i * 6 + 3] - (src.path[i * 6 + 3] * p.k + p.y)) < 1e-5);
      assert.ok(Math.abs(f.now.size[i] - src.now.size[i] * p.k) < 1e-5);
    }
  };
  check();
  src.now.z.forEach((v, i, z) => { z[i] = v - 0.05; }); // same n, same buffers
  src.keys.reverse();
  check();
});

test('a sorted frame is never re-ordered, and without keys takes the row default', () => {
  const src = frameOf(scene()); // (the appended leaf is out of order: left where it is)
  src.sorted = true;
  const f = camera(OPT).project(src, 0);
  for (let i = 0; i < f.n; i++) {
    assert.equal(f.now.g[i], i);
    assert.equal(f.keys[i], Math.fround(Math.abs((Math.sin(i * 12.9898) * 43758.5453) % 1)));
  }
});

test('back from sorted, a regular frame learns its order again', () => {
  const src = frameOf(scene());
  const want = Array.from(depthOrder(src.now.z, src.n));
  for (const keys of [undefined, Float32Array.from({ length: src.n }, (_, i) => i / 100)]) {
    src.keys = keys;
    const cam = camera(OPT), fresh = camera(OPT);
    cam.project(src, 1);
    src.sorted = true;
    cam.project(src, 2);
    delete src.sorted;
    const a = cam.project(src, 3), b = fresh.project(src, 3);
    assert.deepEqual(Array.from(cam.order), want);
    assert.deepEqual(a.keys, b.keys);
    assert.deepEqual(a.path, b.path);
    assert.deepEqual(a.now, b.now);
  }
});

test('toggling the camera keeps the order and returns to the still picture', () => {
  const src = frameOf(scene());
  const cam = camera(OPT);
  const order = Array.from((cam.project(src, 3), cam.order));
  cam.moving = false;
  const f = cam.project(src, 3);
  assert.deepEqual(Array.from(cam.order), order);
  for (let i = 0; i < f.n; i++) assert.equal(f.path[i * 6 + 2], src.path[f.now.g[i] * 6 + 2]);
});
