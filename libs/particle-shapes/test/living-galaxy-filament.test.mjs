// The gravity-guided galaxy (galaxy.js, gravity: true) drawn as The Bend's filaments.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { galaxy } from '../examples/living-painting/galaxy.js';
import { makeFilament } from '../examples/living-painting/bend/filament.js';

const gull = JSON.parse(readFileSync(new URL('../examples/finding-light/the-gull.json', import.meta.url), 'utf8'));
const ARROWS = gull.entities.galaxy.forms.galaxy_galaxy.arrows;
const STARS = 1540;
const MAIN0 = STARS + 320 * ARROWS.length + 80; // tilted: the main disc's rows start here
const LOOK = { tilt: 60, moving: false, gravity: true, trailScale: 3.6 };

const snap = (f) => ({ path: f.path.slice(), long: f.long.slice(), seen: f.now.seen.slice(), size: f.now.size.slice(), z: f.now.z.slice() });
const copy = (f) => ({ ...f, path: f.path.slice(), long: f.long.slice() });
const headX = (f, j) => f.path[j * 6 + 4];
const headY = (f, j) => f.path[j * 6 + 5];
const median = (v) => (v.sort((a, b) => a - b), v[Math.floor(v.length / 2)]);

test('gravity is off by default; on, it adds stable keys and no marks', () => {
  const plain = galaxy(ARROWS, { tilt: 60 }), off = galaxy(ARROWS, { tilt: 60, gravity: false }), on = galaxy(ARROWS, LOOK);
  assert.deepEqual(snap(off.frame(7)), snap(plain.frame(7)));
  assert.equal(plain.frame(7).keys, undefined);
  assert.equal(on.n, plain.n);
  const keys = on.frame(1).keys;
  assert.ok(keys instanceof Float32Array && keys.length === on.n);
  assert.ok(keys.every((k) => k >= 0 && k <= 1));
  assert.deepEqual(on.frame(9).keys, galaxy(ARROWS, LOOK).frame(3).keys);
});

test('depth: the tilted disc has thickness, and its lower half stays nearer', () => {
  // face on, a flat disc has one depth; a thick one does not
  const flat = galaxy(ARROWS, { tilt: 0 }).frame(4).now.z.slice(MAIN0);
  const thick = galaxy(ARROWS, { tilt: 0, gravity: true }).frame(4).now.z.slice(MAIN0);
  assert.ok(flat.every((z) => z === 0.5));
  assert.ok(thick.filter((z) => Math.abs(z - 0.5) > 1e-3).length > 0.5 * thick.length);
  const f = galaxy(ARROWS, LOOK).frame(5);
  let lowZ = 0, low = 0, highZ = 0, high = 0;
  for (let j = MAIN0; j < f.n; j++) {
    if (headY(f, j) > 0.1) { lowZ += f.now.z[j]; low++; }
    else if (headY(f, j) < -0.3) { highZ += f.now.z[j]; high++; }
  }
  assert.ok(low > 500 && high > 500);
  assert.ok(lowZ / low < highZ / high);
  assert.ok(f.path.every(Number.isFinite) && f.long.every(Number.isFinite) && f.now.size.every((s) => s > 0));
});

test('fixed perspective holds still while the current flows', () => {
  const G = galaxy(ARROWS, LOOK), a = snap(G.frame(2)), b = snap(G.frame(2.5));
  assert.deepEqual(a.path.slice(0, STARS * 6), b.path.slice(0, STARS * 6));
  let moved = 0;
  for (let j = MAIN0; j < G.n; j++) if (a.path[j * 6 + 4] !== b.path[j * 6 + 4]) moved++;
  assert.ok(moved > 0.9 * (G.n - MAIN0));
});

test('heads, depth and visibility are the same at any trail length', () => {
  const a = galaxy(ARROWS, { ...LOOK, trailScale: 1 }).frame(11.3), b = galaxy(ARROWS, LOOK).frame(11.3);
  for (let j = 0; j < a.n; j++) {
    assert.equal(headX(a, j), headX(b, j));
    assert.equal(headY(a, j), headY(b, j));
  }
  assert.deepEqual(a.now.seen, b.now.seen);
  assert.deepEqual(a.now.z, b.now.z);
  assert.notDeepEqual(a.long, b.long);
});

test('gravity changes travel: quicker near the centre, slower far out', () => {
  // untilted the two share projection and row order, so rows compare directly
  const plain = galaxy(ARROWS, { moving: false }), pulled = galaxy(ARROWS, { moving: false, gravity: true });
  const cx = (508 - 480) * 0.0025, cy = (368 - 360) * 0.0025;
  const inner = [], outer = [];
  for (const t of [3, 8.2, 14.7, 20.1]) {
    const p0 = snap(plain.frame(t)), p1 = snap(plain.frame(t + 0.05));
    const g0 = snap(pulled.frame(t)), g1 = snap(pulled.frame(t + 0.05));
    for (let j = STARS; j < plain.n; j++) {
      const x = j * 6 + 4, y = j * 6 + 5;
      if (g0.path[x] === p0.path[x] && g0.path[y] === p0.path[y]) continue; // core and sister
      const was = Math.hypot(p1.path[x] - p0.path[x], p1.path[y] - p0.path[y]);
      const is = Math.hypot(g1.path[x] - g0.path[x], g1.path[y] - g0.path[y]);
      if (!(was > 1e-4 && was < 0.03 && is < 0.05)) continue; // not a run starting again
      const r = Math.hypot(g0.path[x] - cx, g0.path[y] - cy);
      if (r < 0.25) inner.push(is / was);
      else if (r > 0.8) outer.push(is / was);
    }
  }
  assert.ok(inner.length > 100 && outer.length > 100, `${inner.length} ${outer.length}`);
  const near = median(inner), far = median(outer);
  assert.ok(near > 1.05 && far < 0.95, `inner ${near} outer ${far}`);
});

test('galaxy and filaments loop exactly in 24 s', () => {
  const G = galaxy(ARROWS, LOOK), thread = makeFilament({ period: 24 });
  const at = (t) => { const f = thread(G.frame(t), t, 1); return { path: f.path.slice(), long: f.long.slice(), seen: f.now.seen.slice() }; };
  const a = at(2.5);
  assert.deepEqual(at(26.5), a);
  assert.deepEqual(at(-21.5), a);
});

test('filaments: both ends pinned, the inside vibrates, the head stays the anchor', () => {
  const source = copy(galaxy(ARROWS, LOOK).frame(6)), thread = makeFilament({ period: 24 });
  const first = thread(source, 1, 1);
  assert.equal(first.places, 7);
  assert.equal(first.gestureAnchor, 6);
  assert.equal(first.keys, source.keys);
  const a = first.path.slice();
  const b = thread(source, 1.4, 1).path;
  let moved = 0;
  for (let i = 0; i < source.n; i++) {
    const p = i * 6, q = i * 14;
    for (const path of [a, b]) {
      assert.equal(path[q], source.path[p]);
      assert.equal(path[q + 1], source.path[p + 1]);
      assert.equal(path[q + 12], source.path[p + 4]);
      assert.equal(path[q + 13], source.path[p + 5]);
    }
    if (a[q + 6] !== b[q + 6] || a[q + 7] !== b[q + 7]) moved++;
  }
  assert.ok(moved > 0.8 * (source.n - STARS), `moved ${moved}`);
});

test('filaments: without a period or a named head, nothing new', () => {
  const source = copy(galaxy(ARROWS, LOOK).frame(6));
  delete source.gestureAnchor;
  const thread = makeFilament(), a = thread(source, 2.5);
  assert.equal('gestureAnchor' in a, false);
  const early = a.path.slice();
  assert.notDeepEqual(thread(source, 26.5).path, early);
});
