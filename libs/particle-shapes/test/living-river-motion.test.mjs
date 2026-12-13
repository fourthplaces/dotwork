// The river scene's motion, on synthetic static dots (no assets): the illustrated bark breathes
// a little, dots and strokes share their centres, the sky drifts right, and the boat stays level.
import test from 'node:test';
import assert from 'node:assert/strict';
import { dots } from '../src/index.js';
import { riverScene } from '../examples/living-painting/river-scene.js';

const PX = 400; // a page unit, in 960 x 720 design px
const SKY = 48, BOAT = 30, PEAK = 12;
const NAMES = ['sky', 'boat', 'mountain'];

// One static picture for every page of the book: a band of sky, a boat, a bit of mountain.
function fakeBook() {
  const n = SKY + BOAT + PEAK;
  const d = dots(n);
  d.id.fill(0);
  d.seen.fill(1);
  d.size.fill(1);
  d.r.fill(200);
  d.g.fill(150);
  d.b.fill(90);
  const entity = new Int32Array(n);
  for (let i = 0; i < n; i++) {
    if (i < SKY) {
      entity[i] = 1;
      d.x[i] = -0.6 + (1.2 * i) / (SKY - 1);
      d.y[i] = -0.55;
    } else if (i < SKY + BOAT) {
      const j = i - SKY;
      entity[i] = 2;
      d.x[i] = -0.1 + 0.05 * (j % 5);
      d.y[i] = -0.4 + 0.17 * Math.floor(j / 5);
    } else {
      entity[i] = 3;
      d.x[i] = -0.3 + 0.05 * (i - SKY - BOAT);
      d.y[i] = 0.1;
    }
  }
  const pic = { n, entity, at: () => d, was: () => ({ x: d.x, y: d.y }) };
  return { picture: () => pic, entityId: (name) => NAMES.indexOf(name) + 1 };
}

// One dab as illustrated-maple.js unpacks it: [place, colour, the rest].
const pack = (x, y, rgb, leaf) => [
  Math.round(x * 2) + Math.round(y * 2) * 2048,
  rgb,
  (2 * 2 + 32) | ((3 * 2 + 32) << 6) | (100 << 12) | (leaf << 20),
];
const BARK = [[215, 500], [213, 440], [210, 380], [206, 340]];
const LEAVES = [[110, 210], [150, 190], [246, 150], [300, 170], [372, 224]];
const DABS = [
  ...BARK.flatMap(([x, y]) => pack(x, y, 0x5a3c28, 0)),
  ...LEAVES.flatMap(([x, y]) => pack(x, y, 0xe87622, 1)),
];

const make = () => riverScene(fakeBook(), { book: true, dabs: DABS });
const near = (v, want, tol = 0.01) => Math.abs(v - want) < tol;
const px = (f, i) => [480 + PX * f.now.x[i], 360 + PX * f.now.y[i]];

// The maple dab (z -0.45) nearest a place, in design px: never by its row.
function mapleNear(f, [x, y]) {
  let best = null, least = Infinity;
  for (let i = 0; i < f.n; i++) {
    if (!near(f.now.z[i], -0.45)) continue;
    const [ax, ay] = px(f, i), far = Math.hypot(ax - x, ay - y);
    if (far < least) {
      least = far;
      best = [ax, ay];
    }
  }
  assert.ok(best, 'a maple dab at z -0.45');
  return best;
}

test('bark dabs move a fraction of a px to about 2 px over a second', () => {
  const scene = make();
  const f0 = scene.frame(0);
  const first = BARK.map((home) => mapleNear(f0, home));
  const moved = BARK.map(() => 0);
  for (const t of [0.25, 0.5, 0.75, 1]) {
    const f = scene.frame(t);
    BARK.forEach((home, b) => {
      const [x, y] = mapleNear(f, home);
      moved[b] = Math.max(moved[b], Math.hypot(x - first[b][0], y - first[b][1]));
    });
  }
  for (const m of moved) assert.ok(m > 0.1 && m < 2.5, `bark moved ${m} px (all: ${moved})`);
});

test('dots and strokes have identical centres, and dots no tail', () => {
  const scene = make();
  const t = 2;
  const s = scene.frame(t);
  const n = s.n, x = s.now.x.slice(0, n), y = s.now.y.slice(0, n);
  const tailed = s.long.subarray(0, n).some((l) => l > 0);
  assert.ok(n > 0 && tailed, 'strokes have tails');

  const d = scene.frame(t, true);
  assert.equal(d.n, n);
  let off = 0, tails = 0;
  for (let i = 0; i < n; i++) {
    if (d.now.x[i] !== x[i] || d.now.y[i] !== y[i]) off++;
    const o = i * d.places * 2;
    if (d.long[i] !== 0 || d.path[o] !== d.now.x[i] || d.path[o + 1] !== d.now.y[i]) tails++;
  }
  assert.equal(off, 0, 'centres differ');
  assert.equal(tails, 0, 'dots with a tail');
});

test('central sky marks drift generally right, matched by key', () => {
  const scene = make();
  const skyAt = (t) => {
    const f = scene.frame(t), by = new Map();
    for (let i = 0; i < f.n; i++) if (near(f.now.z[i], 1.2)) by.set(f.keys[i], f.now.x[i] * PX);
    return by;
  };
  const a = skyAt(0), b = skyAt(6);
  let count = 0, right = 0, sum = 0;
  for (const [key, x0] of a) {
    if (Math.abs(x0) > 0.45 * PX || !b.has(key)) continue;
    const dx = b.get(key) - x0;
    count++;
    sum += dx;
    if (dx > 0) right++;
  }
  assert.ok(count >= 12, `central sky marks matched: ${count}`);
  assert.ok(sum / count > 0, `mean drift ${sum / count} px`);
  assert.ok(right > count / 2, `${right} of ${count} went right`);
});

test('the boat rides level near 508 and barely heels in a strong wind', () => {
  const scene = make();
  // (two currents drawn rightward through the sail)
  scene.setStrokes([
    { points: [[0.45, 0.5], [0.95, 0.5]], loop: false },
    { points: [[0.42, 0.49], [0.97, 0.49]], loop: false },
  ]);
  const pose = scene.pose;
  for (let i = 0; i <= 120; i++) {
    const t = i * 0.1;
    scene.frame(t);
    assert.ok(Math.abs(pose.y - 508) <= 2, `pose.y ${pose.y} at ${t}s`);
    assert.ok(Math.abs(pose.tilt) <= 0.05, `heel ${pose.tilt} at ${t}s`);
  }
  const w = scene.wind.sample(pose.x, pose.y - 150, 12);
  assert.ok(w.strength > 0.5 && w.vx > 60, `the wind is strong: ${w.strength}, ${w.vx}`);
});
