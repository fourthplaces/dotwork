import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { GUIDED, riverGuide } from '../examples/living-painting/picture-river.js';

const W = 480, H = 360, UNDER = 13000;
const winding = [230, 320, 410, 500, 600, 720].map((y, i) => {
  const c = [480, 600, 470, 340, 470, 520][i], half = [30, 40, 55, 70, 90, 120][i];
  return [y, c - half, c + half];
});
const steep = [[230, 100, 130], [290, 420, 455], [350, 120, 165], [450, 700, 760], [720, 200, 330]];

const make = (banks) => {
  const guide = riverGuide(banks), rgb = new Uint8Array(W * H * 3);
  for (let y = 0; y < H; y++)
    for (let x = 0; x < W; x++)
      rgb.set(guide.inside(x * 2 + 1, y * 2 + 1) ? [30, 170, 200] : [70, 150, 55], (y * W + x) * 3);
  const scene = pictureField(rgb, { kind: 'river', line: 0.3, banks });
  const water = Array.from(scene.roles.keys()).filter((i) => scene.roles[i] === GUIDED.RIVER);
  return { guide, scene, water };
};
// (tail, middle and head of one stroke, in scene units)
const points = (f, i) => [0, 2, 4].map((o) => [f.path[i * 6 + o] * 400 + 480, f.path[i * 6 + o + 1] * 400 + 360]);
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const length = ([a, b, c]) => dist(a, b) + dist(b, c);
// (how far the middle stands off the straight line from tail to head)
const sag = ([a, b, c]) =>
  Math.abs((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])) / (dist(a, c) || 1);

for (const [name, banks] of [['winding', winding], ['steep', steep]]) {
  test(`current strokes, ${name}: in the banks, running downstream, true length`, () => {
    const { guide, scene, water } = make(banks);
    assert.ok(water.length > 500);
    for (const t of [0, 0.7, 3, 11, 40]) {
      const f = scene.frame(t);
      for (const i of water) {
        const p = points(f, i);
        for (const [x, y] of p) assert.ok(guide.inside(x, y), `leak at t=${t}: ${x},${y}`);
        assert.ok(p[0][1] <= p[1][1] && p[1][1] <= p[2][1], 'y never falls along a stroke');
        assert.ok(Math.abs(f.long[i] * 400 - length(p)) < 0.01, 'long is the polyline');
      }
    }
  });
}

// (a wide near bank after tight turns: where a fan scaled by the width used to hook)
const wide = [[230, 440, 500], [300, 560, 640], [380, 380, 500], [480, 420, 640], [580, 180, 480], [720, 20, 560]];

for (const [name, banks] of [['winding', winding], ['steep', steep], ['wide', wide]]) {
  test(`current strokes, ${name}: no hairpins, only dabs, and heads where the path ends`, () => {
    const { scene, water } = make(banks);
    for (const t of [0, 0.7, 3, 11, 40]) {
      const f = scene.frame(t);
      for (const i of water) {
        const p = points(f, i), [a, b, c] = p;
        assert.ok(dist(c, [f.now.x[i] * 400 + 480, f.now.y[i] * 400 + 360]) < 0.01, 'now is the head');
        const d = dist(a, b) * dist(b, c);
        if (dist(a, b) < 0.5 || dist(b, c) < 0.5) continue;
        const cos = ((b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])) / d;
        if (cos < 0.49) assert.ok(length(p) < 9, `hairpin at t=${t}: ${b}, length ${length(p)}`);
      }
    }
  });

  test(`the current drifts only gently sideways, ${name}`, () => {
    const guide = riverGuide(banks), out = { x: 0, y: 0 };
    for (const f of [0.2, 0.35, 0.5, 0.65, 0.8])
      for (let s = 0; s <= guide.length(guide.lane(f)); s += 3) {
        guide.current(f, s, 2, out);
        const w = guide.right(out.y) - guide.left(out.y);
        if (w < 30) continue;
        assert.ok(Math.abs(out.x - guide.xAt(f, out.y)) < 7.5, `shoved at ${out.x},${out.y}`);
      }
  });
}

test('current strokes bend round turns, stretch and ease, and keep tiny dots', () => {
  const { scene, water } = make(winding);
  const fine = water.filter((i) => i >= UNDER);
  const first = scene.frame(2), strokes = fine.map((i) => points(first, i));
  assert.ok(strokes.filter((p) => sag(p) > 0.25).length > 100, 'bent');
  assert.ok(strokes.filter((p) => length(p) < 2.5).length > fine.length * 0.1, 'tiny dots remain');
  assert.ok(strokes.filter((p) => length(p) > 14).length > 50, 'long flexible strokes');
  const before = strokes.map(length);
  const after = scene.frame(3.3);
  const changed = fine.filter((i, j) => Math.abs(length(points(after, i)) - before[j]) > 0.5);
  assert.ok(changed.length > fine.length * 0.2, `lengths live (${changed.length}/${fine.length})`);
});

test('current strokes: dots sit exactly at the middle of each stroke', () => {
  const { scene, water } = make(winding);
  const f = scene.frame(4);
  const mids = water.map((i) => points(f, i)[1]);
  const d = scene.frame(4, true);
  water.forEach((i, j) => {
    assert.equal(d.long[i], 0);
    assert.ok(dist(mids[j], [d.now.x[i] * 400 + 480, d.now.y[i] * 400 + 360]) < 0.01);
  });
});

test('the broad paint travels downstream too', () => {
  const { scene, water } = make(winding);
  const broad = water.filter((i) => i < UNDER);
  assert.ok(broad.length > 500);
  const at = (t) => {
    const f = scene.frame(t, true);
    return broad.map((i) => [f.now.x[i] * 400 + 480, f.now.y[i] * 400 + 360]);
  };
  const a = at(1), b = at(1.1);
  // (those that did not fade round to begin again)
  const moved = broad.map((_, j) => j).filter((j) => dist(a[j], b[j]) < 12);
  assert.ok(moved.length > broad.length * 0.8);
  assert.ok(moved.filter((j) => b[j][1] > a[j][1]).length > moved.length * 0.99);
  assert.ok(moved.filter((j) => dist(a[j], b[j]) > 0.3).length > moved.length * 0.95, 'all travelling');
});
