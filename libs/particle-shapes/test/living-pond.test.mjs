import assert from 'node:assert/strict';
import test from 'node:test';
import { pond } from '../examples/living-painting/pond.js';

const config = { center: [473, 379], squash: 0.47, speed: 40 };
const GOLD = [0.86, 0.66, 0.24];
const TEAL = [0.08, 0.27, 0.32];

function scene(colour = GOLD, count = 200) {
  const rows = {};
  for (const name of ['HX', 'HY', 'CL', 'KEY', 'CR', 'CG', 'CB', 'SZ', 'LN', 'TX', 'TY']) {
    rows[name] = new Float32Array(count);
  }
  for (let i = 0; i < count; i++) {
    const angle = (i / count) * Math.PI * 2;
    const radius = 260 + (i % 5) * 35;
    rows.HX[i] = 473 + Math.cos(angle) * radius;
    rows.HY[i] = 379 + Math.sin(angle) * radius * 0.47;
    rows.KEY[i] = (i * 0.618) % 1;
    [rows.CR[i], rows.CG[i], rows.CB[i]] = colour;
    rows.SZ[i] = 4;
    rows.LN[i] = 16;
    rows.TX[i] = 1;
  }
  return { rows, count, water: pond(config, rows, count) };
}

const pose = (water, i) => ({ ...water.pose(i, {}) });

test('each packet keeps its birthplace and spreads outward', () => {
  const { water } = scene();
  water.begin(10);
  const first = water.packets();
  water.begin(11);
  const later = water.packets();
  let followed = 0;
  for (const a of first) {
    const b = later.find((p) => p.born === a.born);
    if (!b) continue;
    followed++;
    assert.equal(b.x, a.x);
    assert.equal(b.y, a.y);
    assert.ok(Math.abs(b.radius - a.radius - 40) < 1e-9);
  }
  assert.ok(followed >= first.length - 1);
});

test('surface slope is the derivative of surface height', () => {
  const { water } = scene();
  water.begin(9.3);
  const e = 1e-4;
  let moving = 0;
  for (let x = 40; x < 940; x += 47) {
    for (let y = 40; y < 700; y += 43) {
      const s = water.sample(x, y);
      const du = (water.sample(x + e, y).h - water.sample(x - e, y).h) / (2 * e);
      const dv = (water.sample(x, y + e * 0.47).h - water.sample(x, y - e * 0.47).h) / (2 * e);
      assert.ok(Math.abs(du - s.gu) < 1e-4);
      assert.ok(Math.abs(dv - s.gv) < 1e-4);
      if (Math.abs(s.h) > 0.5) moving++;
    }
  }
  assert.ok(moving > 20);
});

test('seeking is deterministic and poses stay finite, bounded and continuous', () => {
  const { water, count } = scene();
  water.begin(5);
  const before = pose(water, 7);
  water.begin(5000);
  water.begin(5);
  assert.deepEqual(pose(water, 7), before);

  let previous = [];
  for (let frame = 0; frame < 900; frame++) {
    water.begin(frame / 30);
    for (let i = 0; i < count; i++) {
      const p = pose(water, i);
      for (const value of Object.values(p)) assert.ok(Number.isFinite(value));
      assert.ok(p.opacity >= 0 && p.opacity <= 1.11);
      assert.ok(p.size > 0.5 && p.size < 1.4);
      const last = previous[i];
      // A large jump is only allowed while the fleck is (all but) invisible.
      if (last && Math.hypot(p.x - last.x, p.y - last.y) > 8) {
        assert.ok(p.opacity < 0.05 && last.opacity < 0.05);
      }
      previous[i] = p;
    }
  }
});

test('gold flecks travel outward and reset at staggered times', () => {
  const { water, count } = scene();
  const start = [];
  const best = new Float64Array(count);
  const resets = new Set();
  let last = [];
  for (let frame = 0; frame < 600; frame++) {
    water.begin(frame / 30);
    for (let i = 0; i < count; i++) {
      const p = pose(water, i);
      const radius = Math.hypot(p.x - 473, (p.y - 379) / 0.47);
      if (!start[i] || (last[i] && radius < last[i] - 30)) {
        if (start[i]) resets.add(frame);
        start[i] = { x: p.x, y: p.y, radius };
      }
      if (radius > start[i].radius) {
        best[i] = Math.max(best[i], Math.hypot(p.x - start[i].x, p.y - start[i].y));
      }
      last[i] = radius;
    }
  }
  assert.ok(best.filter((d) => d > 50).length > count * 0.4);
  assert.ok(best.filter((d) => d < 30).length > count * 0.15, 'some gold stays home');
  assert.ok(resets.size > 40);
});

test('dark water stays near home', () => {
  const { water, rows, count } = scene(TEAL);
  for (let t = 0; t < 30; t += 0.7) {
    water.begin(t);
    for (let i = 0; i < count; i++) {
      const p = pose(water, i);
      assert.ok(Math.hypot(p.x - rows.HX[i], p.y - rows.HY[i]) < 16);
      assert.equal(p.opacity > 0.85, true);
    }
  }
});

// A ring of leaf marks; a ring of radius r has the spread of a disk of radius r * sqrt(2).
function leafPackets({ x, y, radius = 120, n = 32 }, extra = {}) {
  const rows = {};
  for (const name of ['HX', 'HY', 'CL', 'KEY', 'CR', 'CG', 'CB', 'SZ', 'LN', 'TX', 'TY']) {
    rows[name] = new Float32Array(n);
  }
  for (let i = 0; i < n; i++) {
    const angle = (i / n) * Math.PI * 2;
    rows.HX[i] = x + Math.cos(angle) * radius;
    rows.HY[i] = y + Math.sin(angle) * radius;
    rows.CL[i] = 8;
  }
  const water = pond({ ...config, ...extra }, rows, n);
  water.begin(12.4);
  return water.packets();
}

function assertShifted(a, b, dx, dy) {
  assert.equal(a.length, b.length);
  for (let s = 0; s < a.length; s++) {
    assert.ok(Math.abs(b[s].x - a[s].x - dx) < 1e-3);
    assert.ok(Math.abs(b[s].y - a[s].y - dy) < 1e-3);
  }
}

test('waves are born where the leaf marks are', () => {
  const home = leafPackets({ x: 485, y: 382 });
  assertShifted(home, leafPackets({ x: 615, y: 322 }), 130, -60);
  // The projection origin does not move the birthplaces.
  assertShifted(home, leafPackets({ x: 485, y: 382 }, { center: [300, 500] }), 0, 0);
});

test('contacts scale with the leaf, within limits and only for enough marks', () => {
  const spread = (leaf) => {
    const xs = leafPackets({ x: 485, y: 382, ...leaf }).map((p) => p.x);
    return Math.max(...xs) - Math.min(...xs);
  };
  assert.ok(spread({ radius: 160 }) > spread({ radius: 80 }) * 1.8);
  assert.ok(Math.abs(spread({ radius: 1000 }) - spread({ radius: 2000 })) < 1e-3);
  assert.ok(spread({ radius: 1 }) > 30);
  assert.ok(Math.abs(spread({ radius: 1, n: 3 }) - spread({ radius: 170 / Math.SQRT2 })) < 0.1);
});

test('rows without leaf roles fall back to the centre', () => {
  const { rows, count, water } = scene();
  const { CL, ...bare } = rows;
  const other = pond(config, bare, count);
  water.begin(7);
  other.begin(7);
  assert.deepEqual(other.packets(), water.packets());
});

test('unusable speed and squash fall back instead of hanging', () => {
  for (const bad of [0, -5, NaN, Infinity, 1e-12]) {
    const packets = leafPackets({ x: 485, y: 382 }, { speed: bad, squash: bad });
    assert.ok(packets.length < 1000);
    for (const p of packets) assert.ok(Object.values(p).every(Number.isFinite));
  }
});

test('light follows the colour units of the rows', () => {
  const unit = scene(GOLD).water;
  const byte = scene(GOLD.map((c) => c * 255)).water;
  unit.begin(8);
  byte.begin(8);
  for (let i = 0; i < 200; i += 9) {
    assert.ok(Math.abs(pose(byte, i).light - pose(unit, i).light * 255) < 0.01);
  }
});
