import assert from 'node:assert/strict';
import test from 'node:test';

import { chart, stir } from '../examples/living-painting/tide/guides.js';
import { surf } from '../examples/living-painting/tide/surf.js';
import { tide } from '../examples/living-painting/tide/tide.js';

// Orange sky, a teal sea with an ivory lip, brown rocks below.
const art = new Uint8ClampedArray(960 * 720 * 4);
for (let y = 0; y < 720; y++) {
  for (let x = 0; x < 960; x++) {
    const lip = x >= 300 && x < 660 && y >= 100 && y < 160;
    const colour = lip ? [244, 236, 208] : y < 200 ? [232, 138, 78] : y < 500 ? [40, 122, 128] : [112, 72, 46];
    const grain = lip ? 0 : ((x * 7 + y * 5) % 11) - 5;
    art.set([colour[0] + grain, colour[1] + grain, colour[2] + grain, 255], (y * 960 + x) * 4);
  }
}

// put's arguments, and where the key and depth sit among them.
const KEY = 9, Z = 10;

function drawn(scene, t, controls = {}) {
  const marks = [];
  scene.draw(t, { motion: 1, foam: 1, relief: 1, ...controls }, (...mark) => marks.push(mark));
  return marks;
}

// A copy of what the adapter hands the painter (it reuses its arrays), with key and z in the same places.
function adapted(scene, t, controls = {}) {
  const { n, now, path, keys } = scene.frame(t, 'Oil', controls);
  return Array.from({ length: n }, (_, i) => [
    now.x[i], now.y[i], path[i * 6], path[i * 6 + 1], now.size[i],
    now.r[i], now.g[i], now.b[i], now.seen[i], keys[i], now.z[i],
  ]);
}

const same = (a, b, within = 0) => a.length === b.length
  && a.every((m, i) => m.every((v, j) => Math.abs(v - b[i][j]) <= within));

// The depths under each key: the order of strokes may change from one frame to the next.
function depths(marks) {
  const byKey = new Map();
  for (const m of marks) {
    if (!byKey.has(m[KEY])) byKey.set(m[KEY], []);
    byKey.get(m[KEY]).push(m[Z]);
  }
  for (const list of byKey.values()) list.sort((a, b) => a - b);
  return byKey;
}

function depthChanges(a, b) {
  const after = depths(b);
  return [...depths(a)].some(([key, list]) => {
    const other = after.get(key);
    return other?.length === list.length && list.some((z, i) => Math.abs(z - other[i]) > 1e-4);
  });
}

const JADE = [40, 122, 100], SHADE = [18, 66, 74], IVORY = [244, 236, 208], OCHRE = [112, 72, 46];
const ROCK_POINTS = [[150, 540], [230, 510], [345, 545], [500, 532], [563, 601], [700, 520], [870, 480]];

test('Glass: the barrel runs one way, up the face and forward into the lip', () => {
  const at = chart('Glass');
  const way = (x, y) => {
    const { kind, angle } = at(x, y, ...JADE);
    assert.equal(kind, 'face', `${x},${y}`);
    return { ux: Math.cos(angle), uy: Math.sin(angle) };
  };
  for (const [x, y] of [[420, 430], [480, 450], [560, 410]]) {
    const low = way(x, y);
    assert.ok(low.ux < 0 && low.uy < 0, `floor does not run up-left at ${x},${y}`);
  }
  assert.ok(way(480, 318).uy < -0.9, 'mid height is not upright');
  for (const [x, y] of [[400, 190], [480, 128], [480, 175], [530, 150], [560, 210]]) {
    const high = way(x, y);
    assert.ok(high.ux > 0 && high.uy < 0, `upper sheet does not climb right at ${x},${y}`);
  }
  const curl = way(640, 160);
  assert.ok(curl.ux > 0 && curl.uy > 0, 'crown does not curl down-right');
});

test('Glass: neighbouring face marks never turn sharply, across the crown and shaded throat', () => {
  const at = chart('Glass');
  const turn = (a, b) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
  for (const colour of [JADE, SHADE]) {
    for (let y = 120; y <= 470; y += 8) {
      for (let x = 360; x <= 620; x += 8) {
        const { angle } = at(x, y, ...colour);
        assert.ok(turn(angle, at(x + 8, y, ...colour).angle) < 0.4, `across ${x},${y}`);
        assert.ok(turn(angle, at(x, y + 8, ...colour).angle) < 0.4, `down ${x},${y}`);
      }
    }
  }
});

test('Breakers: the face rises and tips over, and the lip spills', () => {
  const at = chart('Breakers');
  const way = (x, y, colour) => {
    const { kind, angle } = at(x, y, ...colour);
    return { kind, ux: Math.cos(angle), uy: Math.sin(angle) };
  };
  const low = way(560, 320, JADE), upright = way(370, 230, JADE), high = way(450, 145, JADE);
  assert.deepEqual([low.kind, upright.kind, high.kind], ['face', 'face', 'face']);
  assert.ok(low.ux < 0 && low.uy < 0, 'low stroke does not run up-left');
  assert.ok(upright.uy < -0.9, 'middle stroke is not upright');
  assert.ok(high.ux > 0 && high.uy < 0, 'high stroke does not climb right');
  const spill = way(650, 130, IVORY);
  assert.equal(spill.kind, 'lip');
  assert.ok(spill.ux > 0 && spill.uy > 0, 'lip does not spill down-right');
});

test('Breakers: the crest stands forward of the shadowed wall', () => {
  const at = chart('Breakers');
  const lip = at(520, 80, ...IVORY), shade = at(420, 230, ...SHADE), jade = at(420, 230, ...JADE);
  assert.ok(lip.z > jade.z && jade.z > shade.z);
  assert.ok(lip.z - shade.z > 0.6);
});

test('Breakers: rocks are land, unstirred, and held at full motion and relief', () => {
  const at = chart('Breakers'), swell = stir('Breakers');
  for (const [x, y] of ROCK_POINTS) {
    assert.equal(at(x, y, ...OCHRE).kind, 'land', `${x},${y}`);
    assert.ok(swell(x, y).parts.every((p) => p[1] === 0 && p[2] === 0 && p[3] === 0), `stirred at ${x},${y}`);
  }
  const scene = surf(art, 'Breakers');
  const home = drawn(scene, 0, { motion: 0, relief: 1.6 })
    .filter((m) => Math.hypot(m[0] - 870, m[1] - 500) < 12);
  assert.ok(home.length > 0);
  for (const t of [2, 5, 9]) {
    const later = new Map(drawn(scene, t, { motion: 1.6, relief: 1.6 }).map((m) => [m[KEY], m]));
    assert.ok(home.every((m) => Math.hypot(later.get(m[KEY])[0] - m[0], later.get(m[KEY])[1] - m[1]) < 1), `t=${t}`);
  }
});

for (const name of ['Glass', 'Sound', 'Lace', 'Breakers']) {
  const ways = [
    ['surf', () => surf(art, name), drawn],
    ['tide adapter', () => tide(art, (raw) => surf(raw, name)), adapted],
  ];
  for (const [way, make, marks] of ways) {
    const scene = make();
    const label = `${name} (${way})`;

    test(`${label}: declares itself`, () => {
      assert.equal(scene.suspended, true);
      assert.equal(scene.relief, true);
      assert.deepEqual(scene.editions, [name]);
    });

    test(`${label}: finite, under capacity and deterministic`, () => {
      const fresh = make();
      for (const t of [0, 3, 7.5, 12]) {
        for (const controls of [{}, { motion: 1.6, foam: 1.4, relief: 1.6 }, { motion: 0, foam: 0.3, relief: 0 }]) {
          const all = marks(scene, t, controls);
          const at = `t=${t} ${JSON.stringify(controls)}`;
          assert.ok(all.length > 0 && all.length < 110000, `${all.length} strokes, ${at}`);
          assert.ok(all.every((m) => m.length === 11 && m.every(Number.isFinite)), at);
          assert.ok(same(all, marks(fresh, t, controls)), `not deterministic, ${at}`);
        }
      }
    });

    test(`${label}: seamless, moving, and still at motion 0`, () => {
      for (const controls of [{}, { motion: 1.6, foam: 1.4, relief: 1.6 }]) {
        assert.ok(same(marks(scene, 0, controls), marks(scene, 12, controls), 1e-3), 'seam');
      }
      const frozen = marks(scene, 0, { motion: 0 });
      for (const t of [2.3, 6, 11]) assert.ok(same(frozen, marks(scene, t, { motion: 0 }), 1e-6), `moved at t=${t}`);
      assert.ok(!same(marks(scene, 0), marks(scene, 3), 1e-3), 'nothing moved');
    });

    test(`${label}: depth changes the picture, and particles move in z`, () => {
      assert.ok(!same(marks(scene, 3, { relief: 0 }), marks(scene, 3, { relief: 1 }), 1e-3), 'Depth does nothing');
      assert.ok(depthChanges(marks(scene, 0), marks(scene, 3)), 'no particle changed depth');
    });

    if (marks === adapted) {
      test(`${label}: the painter's z is zero when flat and spans depth with relief`, () => {
        assert.ok(marks(scene, 3, { relief: 0 }).every((m) => m[Z] === 0), 'flat, but z is not zero');
        const zs = marks(scene, 3, { relief: 1 }).map((m) => m[Z]);
        const span = zs.reduce((hi, z) => Math.max(hi, z), -Infinity) - zs.reduce((lo, z) => Math.min(lo, z), Infinity);
        assert.ok(span > 0, 'no depth span');
      });
    }
  }
}
