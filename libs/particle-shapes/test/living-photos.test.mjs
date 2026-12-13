import test from 'node:test';
import assert from 'node:assert/strict';
import { makePhoto } from '../examples/living-painting/filament-gallery/photos.js';
import { PHOTO_LAYERS } from '../examples/living-painting/filament-gallery/photo-list.js';

// flat synthetic photographs, laid out as each guide expects
function picture(colour) {
  const art = new Uint8ClampedArray(960 * 720 * 4);
  for (let y = 0, o = 0; y < 720; y++)
    for (let x = 0; x < 960; x++, o += 4) art.set([...colour(x, y), 255], o);
  return art;
}
const mix = (a, b, q) => a + (b - a) * q;

const ART = {
  maple: picture((x, y) =>
    x >= 600 && x < 660 ? [28, 20, 18]
      : (x - 250) ** 2 + (y - 260) ** 2 < 150 ** 2 ? [214, 96, 32]
        : [110, 160, 225]),
  merced: picture((x, y) =>
    y > 575 ? (x > 360 && x < 440 && y < 600 ? [34, 32, 30] : [76, 118, 122])
      : y < 200 ? [105, 160, 228]
        : x < 300 ? [62, 112, 48] : [165, 155, 145]),
  green: picture((x, y) => {
    const q = Math.min(1, y / 380);
    if (y <= 380 && x >= mix(450, 395, q) && x <= mix(720, 750, q)) return [200, 212, 220];
    if (y > 380 && y < 640 && x > 200 && x < 700) return [70, 95, 112];
    return x < 300 ? [42, 92, 38] : [34, 30, 26];
  }),
  prairie: picture((x, y) =>
    y >= mix(364, 341, x / 960) ? [86, 130, 48]
      : y >= mix(330, 267, x / 960) ? [232, 190, 92]
        : [92 + ((x >> 5) % 3) * 14, 108, 134]),
};

const made = {};
const painter = (id) => (made[id] ??= makePhoto(ART[id], id));

// what one frame paints, copied out of the reused arrays: each mark's middle in art pixels
function snap(id, seconds, look, controls) {
  const f = painter(id).frame(seconds, look, controls);
  const x = new Float64Array(f.n), y = new Float64Array(f.n);
  for (let i = 0; i < f.n; i++) {
    const o = i * 6;
    x[i] = (f.path[o] + f.path[o + 4]) * 200 + 480;
    y[i] = (f.path[o + 1] + f.path[o + 5]) * 200 + 360;
  }
  return { n: f.n, x, y, seen: f.now.seen.slice(0, f.n), r: f.now.r.slice(0, f.n), size: f.now.size.slice(0, f.n) };
}

// the mean distance moved by the marks that stood in a box
function moved(a, b, [left, top, right, bottom]) {
  assert.equal(a.n, b.n);
  let sum = 0, count = 0;
  for (let i = 0; i < a.n; i++) {
    if (a.x[i] < left || a.x[i] > right || a.y[i] < top || a.y[i] > bottom) continue;
    sum += Math.hypot(b.x[i] - a.x[i], b.y[i] - a.y[i]);
    count++;
  }
  assert.ok(count > 50, `too few marks in the box: ${count}`);
  return sum / count;
}

for (const id of Object.keys(ART)) {
  test(`${id}: deterministic, bounded, and alive past twelve seconds`, () => {
    const p = painter(id);
    assert.equal(p.ground.length, 3);
    assert.equal(p.dotsGround.length, 3);
    const first = snap(id, 13.5);
    assert.ok(first.n > 30000 && first.n < 110000, `marks: ${first.n}`);
    const later = snap(id, 25.5);
    const again = snap(id, 13.5);
    assert.deepEqual(again, first);
    assert.notDeepEqual(later.x, first.x);
    assert.notDeepEqual(snap(id, 12).x, first.x);
    assert.ok(first.x.every(Number.isFinite) && first.y.every(Number.isFinite));
  });
}

test('maple: leaves rustle, the branch stays, the sky only eddies', () => {
  const a = snap('maple', 1), b = snap('maple', 1.5);
  const leaves = moved(a, b, [180, 190, 320, 330]);
  const branch = moved(a, b, [612, 100, 648, 620]);
  const sky = moved(a, b, [760, 100, 900, 620]);
  assert.ok(leaves > 1 && leaves < 8, `leaves ${leaves}`);
  assert.ok(branch < 0.05, `branch ${branch}`);
  assert.ok(sky > 0.05 && sky < leaves, `sky ${sky}`);
});

test('merced: the river ripples and the granite holds', () => {
  const a = snap('merced', 1), b = snap('merced', 1.5);
  const water = moved(a, b, [600, 610, 900, 690]);
  const granite = moved(a, b, [500, 300, 900, 500]);
  assert.ok(water > 0.8, `water ${water}`);
  assert.ok(granite < 0.05, `granite ${granite}`);
});

test('green: the fall travels downward and the dark wall holds', () => {
  const a = snap('green', 1), b = snap('green', 1.05);
  let down = 0, up = 0;
  for (let i = 0; i < a.n; i++) {
    if (a.x[i] < 480 || a.x[i] > 690 || a.y[i] < 80 || a.y[i] > 280) continue;
    const step = b.y[i] - a.y[i];
    if (step > 1) down++;
    else if (step < -1) up++;
  }
  assert.ok(down > 500 && down > up * 4, `down ${down}, up ${up}`);
  assert.ok(moved(a, b, [800, 100, 940, 340]) < 0.05);
});

test('green: no clearly visible fall dab jumps back up as it wraps', () => {
  for (const t of [0, 0.4, 1, 1.7, 2.9, 5.3, 11.98, 13.5]) {
    const a = snap('green', t), b = snap('green', t + 1 / 30);
    assert.equal(a.n, b.n);
    let seen = 0, worst = 0;
    for (let i = 0; i < a.n; i++) {
      // above the splashes, which rightly fly up
      if (a.x[i] < 400 || a.x[i] > 750 || a.y[i] > 350) continue;
      if (!(a.seen[i] > 0.35 && b.seen[i] > 0.35)) continue;
      seen++;
      worst = Math.min(worst, b.y[i] - a.y[i]);
    }
    assert.ok(seen > 1000, `visible marks at ${t}: ${seen}`);
    assert.ok(worst >= -3, `upward jump at ${t}: ${worst}`);
  }
});

test('prairie: the cloud bank drifts right and the grass rolls', () => {
  const a = snap('prairie', 2, 'Oil', { clouds: 'drift' }), b = snap('prairie', 3, 'Oil', { clouds: 'drift' });
  assert.equal(a.n, b.n);
  let sailing = 0;
  for (let i = 0; i < a.n; i++) if (Math.abs(b.x[i] - a.x[i] - 5) < 0.05) sailing++;
  assert.ok(sailing > 10000, `cloud marks ${sailing}`);
  const grass = moved(a, b, [100, 560, 860, 700]);
  assert.ok(grass > 1 && grass < 9, `grass ${grass}`);
});

test('prairie: the cloud control moves only the cloud bank', () => {
  const air = snap('prairie', 14, 'Oil', { clouds: 'air' });
  const drift = snap('prairie', 14, 'Oil', { clouds: 'drift' });
  const off = snap('prairie', 14, 'Oil', { clouds: 'off' });
  assert.equal(air.n, drift.n);
  assert.ok(off.n < air.n - 10000);
  // the paint under the bank comes first and the field last: both are untouched
  const clouds = air.n - off.n;
  let head = 0;
  while (head < off.n && off.x[head] === air.x[head] && off.y[head] === air.y[head]) head++;
  for (let i = head; i < off.n; i++) {
    assert.equal(off.x[i], air.x[i + clouds]);
    assert.equal(off.y[i], drift.y[i + clouds]);
  }
});

test('other photographs ignore the cloud control', () => {
  assert.deepEqual(snap('maple', 3, 'Oil', { clouds: 'off' }), snap('maple', 3));
});

// every mark of one frame, whole, as text: key, places and colour among them
function marksOf(id, controls) {
  const f = painter(id).frame(13.5, 'Oil', controls);
  return Array.from({ length: f.n }, (_, i) => [
    f.keys[i], ...f.path.subarray(i * 6, i * 6 + 6),
    f.now.r[i], f.now.g[i], f.now.b[i], f.now.size[i], f.now.seen[i], f.now.z[i],
  ].join());
}

for (const id of Object.keys(ART)) {
  const name = id[0].toUpperCase() + id.slice(1);
  test(`${id}: the layers share out every mark, and hiding them all leaves none`, () => {
    const layers = PHOTO_LAYERS[name];
    for (const clouds of ['air', 'off']) {
      const full = marksOf(id, { clouds });
      assert.deepEqual(marksOf(id, { clouds, hidden: [] }), full);
      assert.equal(marksOf(id, { clouds, hidden: layers }).length, 0);
      const union = [];
      for (const layer of layers) {
        const solo = marksOf(id, { clouds, hidden: layers.filter((other) => other !== layer) });
        // with the cloud mode off the bank is empty whether or not its layer shows
        if (clouds === 'off' && layer === 'clouds') assert.equal(solo.length, 0);
        else assert.ok(solo.length > 0, `${layer} has no marks`);
        for (const mark of solo) union.push(mark);
      }
      assert.equal(union.length, full.length);
      assert.deepEqual(union.sort(), [...full].sort());
      // shown again, in the same order as before
      assert.deepEqual(marksOf(id, { clouds }), full);
    }
  });
}

test('an unknown photograph is refused', () => {
  assert.throws(() => makePhoto(ART.maple, 'desert'), /unknown photograph/);
});
