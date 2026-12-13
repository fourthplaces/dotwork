import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { layeredPicture } from '../examples/living-painting/picture-depth.js';

// (a plain sea picture: pale sky above y 300, blue water below)
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0; y < 360; y++)
  for (let x = 0; x < 480; x++) rgb.set(y < 150 ? [150, 190, 230] : [40, 100, 160], (y * 480 + x) * 3);

const base = { kind: 'sea', line: 300 / 720 };
const spec = {
  ...base,
  surf: { water: [[0, 300], [960, 300], [960, 720], [0, 720]] },
  atmosphere: { ridge: [[0, 300], [960, 300]] },
  planes: [{ name: 'all', z: 0.3 }]
};

const assertFinite = frame => {
  const { n, path, keys, long, now } = frame;
  for (let q = 0; q < n * 6; q++) assert.ok(Number.isFinite(path[q]), `path ${q}`);
  for (let i = 0; i < n; i++)
    for (const column of [keys, long, now.x, now.y, now.z, now.r, now.g, now.b, now.size, now.seen])
      assert.ok(Number.isFinite(column[i]), `mark ${i}`);
};

test('unconfigured scenes carry no behaviour columns', () => {
  const scene = pictureField(rgb, base);
  assert.equal(scene.owner, undefined);
  assert.equal(scene.depth, undefined);
  assert.equal(layeredPicture(scene, base), scene);
});

test('surf and atmosphere together: finite, stably keyed, centred on their dots', () => {
  const scene = pictureField(rgb, spec);
  const owned = [];
  scene.owner.forEach((who, i) => who && owned.push(i));
  assert.ok(new Set(owned.map(i => scene.owner[i])).size === 2, 'both behaviours own marks');

  let keys = null;
  for (const t of [0, 1.7, 9.3]) {
    const strokes = scene.frame(t);
    assertFinite(strokes);
    keys ??= strokes.keys.slice(0, strokes.n);
    assert.deepEqual(strokes.keys.slice(0, strokes.n), keys);
    const path = strokes.path.slice(0, strokes.n * 6);

    const still = scene.frame(t, true);
    assertFinite(still);
    assert.equal(still.n * 6, path.length);
    for (const i of owned) {
      // (the quadratic's middle, bent or not, is where the dot stands)
      const o = i * 6;
      for (let axis = 0; axis < 2; axis++) {
        const middle = 0.25 * path[o + axis] + 0.5 * path[o + 2 + axis] + 0.25 * path[o + 4 + axis];
        const dot = axis ? still.now.y[i] : still.now.x[i];
        assert.ok(Math.abs(middle - dot) < 1e-5, `mark ${i} at ${t}: ${middle} against ${dot}`);
      }
    }
  }

  const layered = layeredPicture(scene, spec);
  scene.depth?.forEach((z, i) => {
    if (z >= 0) assert.equal(layered.depths[i], Math.min(Math.fround(0.45), z));
  });
  for (const mode of ['parallax', 'still', 'layers']) assertFinite(layered.frame(2, false, mode));
});

test('a depth override comes after the clouds and alone is enough to layer', () => {
  const scene = {
    roles: new Uint8Array([13, 0, 0]),
    homes: { x: new Float32Array(3), y: new Float32Array(3) },
    depth: new Float32Array([0.1, -1, 0])
  };
  const layered = layeredPicture(scene, { clouds: { z: 0.3 } });
  assert.deepEqual([...layered.depths], [...new Float32Array([0.1, 0.45, 0])]);
  assert.notEqual(layeredPicture(scene, {}), scene);
});
