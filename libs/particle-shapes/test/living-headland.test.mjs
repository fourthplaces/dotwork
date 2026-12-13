import assert from 'node:assert/strict';
import test from 'node:test';
import { headland } from '../examples/living-painting/tide/headland.js';

const art = new Uint8ClampedArray(960 * 720 * 4);
for (let at = 0; at < art.length; at += 4) art.set([96, 128, 144, 255], at);

const CAMERAS = [
  { yaw: 0, elevation: 15 },
  { yaw: -29, elevation: 22 },
  { yaw: 29, elevation: 10 },
];
const Z = 13;

const camera = (controls) => {
  const made = headland(art);
  made.update(controls);
  return made;
};

function project(view, x, z, h, vx = 0, vz = 0, vh = 0) {
  const out = {};
  const visible = view.project(x, z, h, vx, vz, vh, out);
  return { ...out, visible };
}

// The sea-level x at depth z that lands on the picture's centre column.
function centred(view, z = Z) {
  let x = 0;
  for (let i = 0; i < 12; i++) {
    const at = project(view, x, z, 0).x;
    const slope = (project(view, x + 0.001, z, 0).x - at) / 0.001;
    x -= (at - 480) / slope;
  }
  assert.ok(Math.abs(project(view, x, z, 0).x - 480) < 0.01, `no centred point at z=${z}`);
  return x;
}

function dabs(view) {
  const made = [];
  view.terrain((order, x, y, angle, length, size, rgb, alpha, key) => {
    made.push([order, x, y, angle, length, size, ...Array.from(rgb), alpha, key]);
  });
  return made;
}

test('the centre of the sea is visible, with finite projection and horizon', () => {
  for (const controls of CAMERAS) {
    const view = camera(controls);
    const out = project(view, centred(view), Z, 0);
    assert.equal(out.visible, true);
    for (const key of ['x', 'y', 'vx', 'vy', 'scale', 'order']) assert.ok(Number.isFinite(out[key]), key);
    assert.ok(out.x >= 0 && out.x <= 960 && out.y >= 0 && out.y <= 720);
    assert.ok(out.scale > 0);
    assert.ok(Number.isFinite(view.horizon));
    assert.ok(out.y > view.horizon, 'level sea lies below the horizon');
  }
});

test('nearer water has a higher order and a larger scale', () => {
  for (const controls of CAMERAS) {
    const view = camera(controls);
    const x = centred(view);
    const [far, near] = [project(view, x, Z - 3, 0), project(view, x, Z + 3, 0)]
      .sort((a, b) => a.order - b.order);
    assert.ok(near.order > far.order);
    assert.ok(near.scale > far.scale);
  }
});

test('projected velocities match a finite difference', () => {
  const step = 1e-4;
  const [vx, vz, vh] = [1.2, 2.3, -0.7];
  for (const controls of CAMERAS) {
    const view = camera(controls);
    const x0 = centred(view);
    for (const [x, z, h] of [[x0, Z, 0], [x0 + 2, Z - 2, 1.1]]) {
      const out = project(view, x, z, h, vx, vz, vh);
      const after = project(view, x + vx * step, z + vz * step, h + vh * step);
      const before = project(view, x - vx * step, z - vz * step, h - vh * step);
      for (const [name, axis] of [['vx', 'x'], ['vy', 'y']]) {
        const expected = (after[axis] - before[axis]) / (2 * step);
        assert.ok(Math.abs(out[name] - expected) < 0.1 + 0.001 * Math.abs(expected),
          `${name} at yaw ${controls.yaw}: ${out[name]} != ${expected}`);
      }
    }
  }
});

test('opposite yaw reverses the screen direction of shoreward motion', () => {
  const [left, right] = [-29, 29].map((yaw) => {
    const view = camera({ yaw, elevation: 15 });
    return project(view, centred(view), Z, 0, 0, 1, 0).vx;
  });
  assert.ok(Math.abs(left) > 1 && Math.abs(right) > 1);
  assert.ok(left * right < 0, `${left} and ${right} should differ in sign`);
});

test('height at the centre rises straight up the picture', () => {
  for (const controls of CAMERAS) {
    const view = camera(controls);
    const x = centred(view);
    const [low, mid, high] = [0, 0.6, 1.2].map((h) => project(view, x, Z, h));
    for (const out of [mid, high]) assert.ok(Math.abs(out.x - low.x) < 0.05);
    assert.ok(high.y < mid.y && mid.y < low.y);
  }
});

test('terrain dabs are finite, on screen and repeatable', () => {
  for (const controls of CAMERAS) {
    const view = camera(controls);
    const first = dabs(view);
    assert.ok(first.length > 0);
    assert.ok(first.every((dab) => dab.length === 11 && dab.every(Number.isFinite)));
    assert.ok(first.some(([, x, y, , , , , , , alpha]) => x >= 0 && x <= 960 && y >= 0 && y <= 720 && alpha > 0));
    assert.deepEqual(dabs(view), first);
    assert.deepEqual(dabs(camera(controls)), first);
  }
});
