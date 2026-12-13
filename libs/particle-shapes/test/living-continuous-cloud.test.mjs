import test from 'node:test';
import assert from 'node:assert/strict';
import { billows } from '../examples/living-painting/bend/weather.js';
import { makeBend } from '../examples/living-painting/bend/scene.js';

// ---- the export ------------------------------------------------------------------------------

// a synthetic cloud: a block of 10 x 10 dabs
const block = Array.from({ length: 100 }, (_, i) => ({
  x: 200 + (i % 10) * 12, y: 60 + Math.floor(i / 10) * 8, dx: 8, dy: 1, size: 3,
  r: 220, g: 220, b: 225, opacity: 0.8, key: (i + 0.5) / 100, z: -0.6,
}));
const cloud = billows(block);

function read(draw, time, { wind = 1, offset = 0, live = 1, mode } = {}) {
  const out = [];
  draw(time, wind, 1, offset, (x, y, dx, dy, size, r, g, b, opacity) => out.push({ x, y, dx, dy, size, opacity }),
    live, mode);
  return out;
}
// what the air does to each dab, the drift taken away
function local(time) {
  const air = read(cloud, time), plain = read(cloud, time, { mode: 'drift' });
  return air.map((m, i) => ({
    x: m.x - plain[i].x, y: m.y - plain[i].y, size: m.size, opacity: m.opacity, dx: m.dx, dy: m.dy,
  }));
}
const apart = (a, b) => Math.max(...a.map((m, i) => Math.hypot(m.x - b[i].x, m.y - b[i].y)));

test('drift only translates, air also reshapes, off draws nothing', () => {
  for (const [i, m] of read(cloud, 20, { mode: 'drift' }).entries()) {
    const { x, y, dx, dy, size, opacity } = block[i];
    assert.deepEqual(m, { x: x + 80, y, dx, dy, size, opacity });
  }
  const at = local(20), across = at.map((m) => m.x), down = at.map((m) => m.y);
  const spread = (v) => Math.max(...v) - Math.min(...v);
  assert.ok(Math.max(spread(across), spread(down)) > 1, 'not one rigid plane');
  assert.ok(apart(at, local(28)) > 0.5, 'the shape keeps changing');
  assert.equal(read(cloud, 20, { mode: 'off' }).length, 0);
});

test('the same time always gives the same dabs', () => {
  const first = read(cloud, 57.3);
  read(cloud, 3);
  read(cloud, 400);
  assert.deepEqual(read(cloud, 57.3), first);
  assert.deepEqual(read(billows(block), 57.3), first);
});

test('the reshaping comes round every 32 s without a snap, and the drift never starts over', () => {
  assert.ok(apart(local(40), local(8)) < 1e-9);
  assert.ok(apart(local(75), local(43)) < 1e-9);
  assert.equal(read(cloud, 72, { mode: 'drift' })[0].x, block[0].x + 288);
  for (const [from, to] of [[31, 43], [70, 74]]) {
    let last = local(from);
    for (let f = 1; f <= (to - from) * 60; f++) {
      const next = local(from + f / 60);
      assert.ok(apart(next, last) < 0.6, `at ${from + f / 60} s`);
      assert.ok(next.every((m, i) => Math.abs(m.opacity - last[i].opacity) < 0.03
        && Math.abs(m.size - last[i].size) < 0.1), `look at ${from + f / 60} s`);
      last = next;
    }
  }
});

test('each dab wraps round on its own, only off the picture', () => {
  const two = billows([{ ...block[0], x: 990 }, { ...block[0], x: 500 }]);
  const [gone, stays] = read(two, 5, { mode: 'drift' });
  assert.equal(gone.x, -30);
  assert.equal(stays.x, 520);
  for (const time of [0, 100, 1000, 12345]) {
    for (const mode of ['air', 'drift']) {
      assert.ok(read(cloud, time, { mode }).every((m) => m.x >= -40 && m.x < 1000), `${mode} at ${time} s`);
    }
  }
});

// ---- The Bend --------------------------------------------------------------------------------

const WIDE = 960, HIGH = 720, UNIT = 2.4 / WIDE;
const NAMES = ['sky', 'clouds', 'valley', 'boat', 'reeds'];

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
const bend = makeBend({
  sky: plane((x, y) => [60 + band(x, y), 100, 190 - y / 8]),
  clouds: plane((x, y) => (((x - 480) / 120) ** 2 + ((y - 80) / 40) ** 2 < 1 ? [225, 215 + band(x, y), 220] : null)),
  valley: plane((x, y) => (y < 200 ? null : y < 300 ? [70, 110 + band(x, y), 80] : [175, 120 + band(x, y), 80])),
  boat: plane((x, y) => {
    const sail = y >= 236 && y < 450 && Math.abs(x - 517) < (y - 230) * 0.45;
    const hull = y >= 450 && y <= 496 && x >= 406 && x <= 629;
    return sail ? [230, 190 + band(x, y), 140] : hull ? [90, 45 + band(x, y), 35] : null;
  }),
  reeds: plane((x, y) => (y >= 420 && [70, 153, 680, 767, 820].some((bx) => Math.abs(x - bx) < 9)
    ? [110 + band(x, y), 90, 40] : null)),
});
const only = (name) => NAMES.map((other) => other === name);

// frame() reuses its arrays, so what is compared is copied out
function shot(seconds, controls = {}, look = 'Oil') {
  const { n, now, path, places } = bend.frame(seconds, look, controls);
  return {
    n, x: now.x.slice(0, n), y: now.y.slice(0, n), seen: now.seen.slice(0, n), path: path.slice(0, n * places * 2),
  };
}
const meanX = (s) => s.x.reduce((sum, x) => sum + x, 0) / s.n / UNIT;

test('with ambient the shot is the same while it runs', () => {
  for (const t of [0, 7, 16]) assert.deepEqual(shot(t, { ambient: t }), shot(t), `${t} s`);
});

test('after 18 s every layer lives on, and seeking repeats', () => {
  for (const name of NAMES) {
    const show = only(name);
    assert.notDeepEqual(shot(18, { show, ambient: 30 }), shot(18, { show, ambient: 33 }), name);
  }
  const first = shot(18, { ambient: 71 });
  shot(4);
  shot(18, { ambient: 500 });
  assert.deepEqual(shot(18, { ambient: 71 }), first);
});

test('the camera and the boat course stay where the shot left them', () => {
  const show = only('boat'), at = meanX(shot(18, { show, ambient: 18 }));
  for (const ambient of [18.02, 25, 40, 90, 300]) {
    const moved = Math.abs(meanX(shot(18, { show, ambient })) - at);
    assert.ok(moved < 5, `the boat moved ${moved} px at ${ambient} s`);
  }
});

test('clouds off leaves the other layers as they were', () => {
  assert.equal(shot(18, { show: only('clouds'), ambient: 25, clouds: 'off' }).n, 0);
  const rest = NAMES.map((name) => name !== 'clouds');
  assert.deepEqual(shot(18, { ambient: 25, clouds: 'off' }), shot(18, { ambient: 25, show: rest }));
});

test('motion 0 and a held Filament stand still', () => {
  assert.deepEqual(shot(18, { ambient: 100, motion: 0 }), shot(3, { ambient: 7, motion: 0 }));
  const held = { hold: 9, vibration: 0 };
  assert.deepEqual(shot(18, { ...held, ambient: 50 }, 'Filament'), shot(18, { ...held, ambient: 80 }, 'Filament'));
});
