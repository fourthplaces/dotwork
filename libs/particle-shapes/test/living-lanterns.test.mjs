import test from 'node:test';
import assert from 'node:assert/strict';
import { lanterns } from '../examples/living-painting/lanterns.js';
import { layeredPicture } from '../examples/living-painting/picture-depth.js';
import { pictureField } from '../examples/living-painting/picture-field.js';

const config = { lights: [[300, 450, 8, 0.2], [620, 500, 7, 0.1], [480, 350, 6, 0.3]], ground: 405, bands: 7 };

// a dark forest with a golden spot painted at each light
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0, o = 0; y < 360; y++)
  for (let x = 0; x < 480; x++, o += 3) {
    const lit = config.lights.some(([lx, ly, r]) => Math.hypot(x * 2 - lx, y * 2 - ly) < r);
    rgb.set(lit ? [250, 210, 90] : [24, 46, 38], o);
  }
const paint = () => pictureField(rgb, { kind: 'forest', line: 0.56 });
const planes = [{ name: 'trunk', z: 0.15, poly: [[20, 0], [50, 0], [50, 240], [20, 240]] }];

test('lanterns fly visibly, gently, and across depth within their bounds', () => {
  const glade = lanterns(paint(), config, new Float32Array(0));
  config.lights.forEach((_, j) => {
    let far = 0, lo = 1, hi = 0, prev = glade.flight(j, 0);
    for (let t = 0.05; t < 40; t += 0.05) {
      const now = glade.flight(j, t), back = glade.flight(j, Math.max(0, t - 6));
      assert.ok(Math.hypot(now.x - prev.x, now.y - prev.y) < 4, 'no jumps');
      assert.ok(now.z >= 0.012 && now.z <= 0.36);
      far = Math.max(far, Math.hypot(now.x - back.x, now.y - back.y));
      lo = Math.min(lo, now.z);
      hi = Math.max(hi, now.z);
      prev = now;
    }
    assert.ok(far > 30 && far < 110, `travel ${far}`);
    assert.ok(hi - lo > 0.08);
  });
});

test('every frame is far to near, stable, and lanterns pass through the grass and trunk depths', () => {
  const scene = paint(), depths = new Float32Array(scene.roles.length).fill(0.34);
  depths.fill(0.15, 0, 500);
  const glade = lanterns(scene, config, depths), base = scene.frame(0);
  const keyOf = new Map(), between = new Set();
  let first;
  for (const t of [0, 3, 7, 12, 19]) {
    const out = glade.frame(scene.frame(t), t);
    first ??= out;
    assert.equal(out, first, 'buffers are reused');
    assert.equal(out.sorted, true);
    assert.equal(new Set(glade.ids).size, out.n);
    for (let i = 0; i < out.n; i++) {
      if (i) assert.ok(out.now.z[i] <= out.now.z[i - 1]);
      const id = glade.ids[i];
      if (keyOf.has(id)) assert.equal(out.keys[i], keyOf.get(id));
      else keyOf.set(id, out.keys[i]);
      if (id >= base.n + glade.grass) between.add(`${id}:${out.now.z[i] > 0.15}:${i}`);
    }
  }
  assert.ok(between.size > 150, 'lantern rows move through the stack');
});

test('painted spots are filled with dark forest and the gold leaves with the lantern', () => {
  const scene = paint(), depths = new Float32Array(scene.roles.length).fill(0.34);
  const glade = lanterns(scene, config, depths), out = glade.frame(scene.frame(0), 0);
  assert.ok(glade.replaced.length > 0);
  const row = new Map(Array.from(glade.ids, (id, i) => [id, i]));
  for (const i of glade.replaced) assert.ok(out.now.r[row.get(i)] < 140);
});

test('layered integration: opt in, grass and lanterns added, dots mode has no strokes', () => {
  const scene = paint();
  assert.equal(layeredPicture(scene, {}), scene);
  const layered = layeredPicture(scene, { planes, lanterns: config });
  for (let i = 0; i < layered.depths.length; i++) {
    const x = scene.homes.x[i], y = scene.homes.y[i];
    if (x >= 60 && x <= 150) assert.ok(Math.abs(layered.depths[i] - 0.15) < 1e-6, 'trunk keeps its depth');
    else if (y >= 405) assert.ok(layered.depths[i] >= 0.319 && layered.depths[i] <= 0.361);
  }
  for (const mode of ['parallax', 'still', 'layers']) {
    const out = layered.frame(2, false, mode);
    assert.ok(out.n > scene.roles.length + 3000);
    for (let i = 0; i < out.n; i++) assert.ok(Number.isFinite(out.now.x[i] + out.now.y[i] + out.now.size[i]));
  }
  const dots = layered.frame(2, true, 'still');
  for (let i = 0; i < dots.n; i++) assert.ok(dots.long[i] < 1e-6);
});
