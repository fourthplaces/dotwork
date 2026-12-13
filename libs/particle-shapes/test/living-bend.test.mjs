import test from 'node:test';
import assert from 'node:assert/strict';
import { makeBend } from '../examples/living-painting/bend/scene.js';

const WIDE = 960, HIGH = 720, UNIT = 2.4 / WIDE, CAPACITY = 110000;
const STRIDE = 15; // x, y, z, r, g, b, size, seen, key, path[6]
const NAMES = ['sky', 'clouds', 'valley', 'boat', 'reeds'];

// flat synthetic planes: colour(x, y) answers [r, g, b], or null for clear paint
function plane(colour) {
  const art = new Uint8ClampedArray(WIDE * HIGH * 4);
  for (let y = 0; y < HIGH; y++) {
    for (let x = 0; x < WIDE; x++) {
      const rgb = colour(x, y);
      if (rgb) art.set([...rgb, 255], (y * WIDE + x) * 4);
    }
  }
  return art;
}

const band = (x, y) => (x + 2 * y) % 24;
const layers = {
  sky: plane((x, y) => [60 + band(x, y), 100, 190 - y / 8]),
  clouds: plane((x, y) => ([[180, 80], [520, 60], [790, 100]]
    .some(([cx, cy]) => ((x - cx) / 90) ** 2 + ((y - cy) / 32) ** 2 < 1) ? [225, 215 + band(x, y), 220] : null)),
  valley: plane((x, y) => (y < 200 ? null : y < 300 ? [70, 110 + band(x, y), 80] : [175, 120 + band(x, y), 80])),
  boat: plane((x, y) => {
    const sail = y >= 236 && y < 450 && Math.abs(x - 517) < (y - 230) * 0.45;
    const hull = y >= 450 && y <= 496 && x >= 406 && x <= 629;
    return sail ? [230, 190 + band(x, y), 140] : hull ? [90, 45 + band(x, y), 35] : null;
  }),
  reeds: plane((x, y) => (y >= 420 && [70, 153, 680, 767, 820].some((bx) => Math.abs(x - bx) < 9)
    ? [110 + band(x, y), 90, 40] : null)),
};

const bend = makeBend(layers);
const only = (...names) => NAMES.map((name) => names.includes(name));
const without = (name) => NAMES.map((other) => other !== name);

// frame() reuses its arrays, so every mark is copied out
function shot(seconds, controls = {}, scene = bend, look = 'Oil') {
  const { n, now, keys, path } = scene.frame(seconds, look, controls);
  const out = new Float32Array(n * STRIDE);
  for (let i = 0; i < n; i++) {
    out.set([now.x[i], now.y[i], now.z[i], now.r[i], now.g[i], now.b[i], now.size[i], now.seen[i], keys[i]], i * STRIDE);
    out.set(path.subarray(i * 6, i * 6 + 6), i * STRIDE + 9);
  }
  return out;
}
const marks = (s) => Array.from({ length: s.length / STRIDE }, (_, i) => s.subarray(i * STRIDE, (i + 1) * STRIDE));
const centre = (m) => [(m[9] + m[13]) / 2, (m[10] + m[14]) / 2];
const join = (parts) => Float32Array.from(parts.flatMap((part) => [...part]));
// the boat, its contact paint and its reflection lie in this stored depth band
const boatDeep = (m) => m[2] > -0.081 && m[2] < -0.051;

// the frame cut into its five layers, in drawing order
function split(seconds) {
  const all = shot(seconds);
  const solo = NAMES.slice(1).map((name) => shot(seconds, { show: only(name) }));
  const sky = all.slice(0, all.length - solo.reduce((sum, part) => sum + part.length, 0));
  return { all, parts: [sky, ...solo] };
}

test('hiding a layer and seeking away and back never changes another layer', () => {
  const { all, parts } = split(7);
  assert.ok(parts.every((part) => part.length > 0));
  assert.deepEqual(join(parts), all);
  for (const name of ['clouds', 'boat', 'reeds']) {
    shot(16, { show: without(name) });
    shot(2);
    assert.deepEqual(shot(7, { show: without(name) }), join(parts.filter((_, i) => NAMES[i] !== name)), name);
  }
  assert.deepEqual(shot(7), all);
});

test('hiding the boat takes its reflection with it', () => {
  const boat = marks(shot(8, { show: only('boat') }));
  assert.ok(boat.every(boatDeep));
  const waterline = (496 - HIGH / 2) * UNIT;
  assert.ok(boat.some((m) => Math.abs(m[2] + 0.052) < 1e-4 && centre(m)[1] > waterline), 'reflection drawn');
  assert.equal(marks(shot(8, { show: without('boat') })).filter(boatDeep).length, 0);
});

test('with the valley off the sky is whole, under the sky that was showing', () => {
  const { parts: [visible] } = split(5);
  const whole = shot(5, { show: only('sky') });
  assert.ok(whole.length > visible.length);
  assert.deepEqual(whole.slice(whole.length - visible.length), visible);
  const cells = new Set(marks(whole).map((m) => {
    const [x, y] = centre(m);
    return `${Math.floor((x / UNIT + WIDE / 2) / 80)},${Math.floor((y / UNIT + HIGH / 2) / 80)}`;
  }));
  for (let col = 0; col < 12; col++) {
    for (let row = 0; row < 9; row++) assert.ok(cells.has(`${col},${row}`), `sky at cell ${col},${row}`);
  }
});

test('depth moves the foreground against a still sky', () => {
  const moved = (name) => {
    const show = only(name), flat = marks(shot(18, { show, depth: 0 })), deep = marks(shot(18, { show, depth: 1 }));
    assert.equal(deep.length, flat.length);
    return deep.map((m, i) => centre(m)[0] - centre(flat[i])[0]);
  };
  assert.ok(moved('sky').every((d) => Math.abs(d) < 1e-6));
  // half of the reeds' 32 px of travel, leftward by the end
  assert.ok(moved('reeds').every((d) => Math.abs(d + 16 * UNIT) < 1e-5));
});

test('wind drifts the clouds and bends the reed tips, not the roots', () => {
  const meanX = (wind) => {
    const all = marks(shot(9, { show: only('clouds'), wind }));
    return all.reduce((sum, m) => sum + centre(m)[0], 0) / all.length;
  };
  assert.ok(meanX(1.6) - meanX(0) > 20 * UNIT);

  let tip = 0, root = 0;
  for (const t of [3, 6, 9, 12]) {
    const still = marks(shot(t, { show: only('reeds'), wind: 0 }));
    const blown = marks(shot(t, { show: only('reeds'), wind: 1.6 }));
    assert.equal(blown.length, still.length);
    still.forEach((m, i) => {
      const [x, y] = centre(m), push = Math.abs(centre(blown[i])[0] - x);
      if (y < (450 - HIGH / 2) * UNIT) tip = Math.max(tip, push);
      else if (y > (705 - HIGH / 2) * UNIT) root = Math.max(root, push);
    });
  }
  assert.ok(tip > UNIT, `tips moved ${tip / UNIT} px`);
  assert.ok(root < UNIT / 2 && root < tip / 4, `roots moved ${root / UNIT} px`);
});

// a mark's centre in art pixels
const pixel = (m) => {
  const [x, y] = centre(m);
  return [x / UNIT + WIDE / 2, y / UNIT + HIGH / 2];
};

// How far each mark's centre gets, in art px, from where it was at 2 s, up to 10 s, with the camera
// flat. Marks are followed by key; `where` picks them by their place at 2 s. Sorted, least first.
function travel(look, layer, where) {
  const read = (t) => marks(shot(t, { show: only(layer), depth: 0, wind: 0 }, bend, look));
  const followed = new Map(), shared = new Set();
  for (const m of read(2)) {
    const [x, y] = pixel(m), key = m[8];
    if (followed.has(key)) shared.add(key);
    else if (where(x, y)) followed.set(key, { x, y, far: 0, seen: 0 });
  }
  for (const key of shared) followed.delete(key);
  for (let t = 2.5; t <= 10; t += 0.5) {
    for (const m of read(t)) {
      const mark = followed.get(m[8]);
      if (!mark) continue;
      const [x, y] = pixel(m);
      mark.far = Math.max(mark.far, Math.hypot(x - mark.x, y - mark.y));
      mark.seen++;
    }
  }
  const whole = [...followed.values()].filter((mark) => mark.seen === 16);
  assert.ok(whole.length > 20, `${layer}: only ${whole.length} marks to follow`);
  return whole.map((mark) => mark.far).sort((a, b) => a - b);
}

test('with the camera flat every stroke still moves, as dots and as oil', () => {
  const sunAt = (x, y) => Math.hypot(x - 575, y - 174);
  const cases = [
    // name, layer, where, least, median from and to, most
    ['sky', 'sky', (x, y) => x > 0 && x < 960 && y > 0 && sunAt(x, y) > 100, 1, 3, 5, 7],
    ['sun', 'sky', (x, y) => sunAt(x, y) < 40, 0.1, 0.15, 0.5, 0.6],
    ['upper hills', 'valley', (x, y) => x > 330 && x < 900 && y > 215 && y < 280, 0.6, 1.3, 2.1, 3],
    ['cottage', 'valley', (x, y) => x > 125 && x < 210 && y > 215 && y < 275, 0.08, 0.15, 0.45, 0.52],
    ['reed feet', 'reeds', (x, y) => y > 690 && y < 720, 0.04, 0.07, 0.2, 0.22],
  ];
  for (const look of ['Dots', 'Oil']) {
    for (const [name, layer, where, least, from, to, most] of cases) {
      const far = travel(look, layer, where);
      const median = far[far.length >> 1];
      assert.ok(far[0] > least, `${look} ${name}: the stillest moved ${far[0]} px`);
      assert.ok(median >= from && median <= to, `${look} ${name}: typically ${median} px`);
      assert.ok(far.at(-1) <= most, `${look} ${name}: the busiest moved ${far.at(-1)} px`);
    }
  }
});

test('motion 0 freezes every mark', () => {
  for (const look of ['Dots', 'Oil']) {
    assert.deepEqual(shot(10, { motion: 0, depth: 0 }, bend, look), shot(2, { motion: 0, depth: 0 }, bend, look), look);
  }
});

test('a crowded painting is thinned to fit, never clipped at capacity', () => {
  const full = () => [200, 150, 90];
  const crowded = makeBend({ ...layers, clouds: plane(full), valley: plane(full) });
  assert.ok(crowded.counts.reduce((a, b) => a + b) <= 101000);
  for (const show of [only(...NAMES), without('valley')]) {
    for (const t of [0, 9, 18]) {
      const { n } = crowded.frame(t, 'Oil', { show });
      assert.ok(n > 0 && n < CAPACITY, `${n} marks at ${t} s`);
    }
  }
});
