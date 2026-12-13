import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { GUIDED, riverGuide } from '../examples/living-painting/picture-river.js';

const W = 480, H = 360;
const paint = (fn) => {
  const rgb = new Uint8Array(W * H * 3);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) rgb.set(fn(x, y), (y * W + x) * 3);
  return rgb;
};
// Sky gradient above the horizon, striped green blades below it.
const grassRgb = () => paint((x, y) => y < H * 0.42
  ? [120 + (y >> 2), 170 + (y >> 3), 235]
  : [40 + ((x * 7 + y * 3) % 40), 120 + ((x * 13 + y * 5) % 90), 40 + ((x + y) % 30)]);
// Cyan band meandering down a green bank.
const riverRgb = () => paint((x, y) => Math.abs(x - (240 + 90 * Math.sin(y / 50))) < 34
  ? [20, 200 + (y % 30), 225]
  : [60 + ((x * 5 + y) % 30), 130 + ((x + y * 3) % 50), 50]);

// A guided river with two bends, blue trees beside it, and a teal shadow that is not water.
const banks = [230, 320, 410, 500, 600, 720].map((y, i) => {
  const c = [480, 600, 470, 340, 470, 520][i], half = [30, 40, 55, 70, 90, 120][i];
  return [y, c - half, c + half];
});
const crowns = [[130, 330, 100, 120], [830, 300, 60, 70]];
const guide = riverGuide(banks);
const inCrown = (x, y) => crowns.some(([cx, cy, rx, ry]) => ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1);
const guidedRgb = () => paint((px, py) => {
  const x = px * 2 + 1, y = py * 2 + 1;
  if (Math.abs(x - 130) < 10 && y > 370 && y < 450) return [110, 75, 45];
  if (guide.inside(x, y)) return (px + py) % 17 < 3 ? [235, 242, 235] : [30, 170, 200];
  if (inCrown(x, y)) return [30 + (px % 20), 100 + (py % 30), 170];
  if (x > 760 && y > 560) return [20, 110, 120];
  return y < 220 ? [130, 180, 235] : [70, 140 + ((px + py) % 40), 55];
});
const guidedSpec = { kind: 'river', line: 0.3, banks, crowns };
// (mark centres in scene units: copied, since the frame is written over)
const centres = (f) => Array.from({ length: f.n }, (_, i) => [f.now.x[i] * 400 + 480, f.now.y[i] * 400 + 360]);
const marks = (scene, role) => Array.from(scene.roles.keys()).filter((i) => scene.roles[i] === role);

test('guided river: banks are smooth and never overshoot', () => {
  for (const [y, l, r] of banks) {
    assert.ok(Math.abs(guide.left(y) - l) < 0.01 && Math.abs(guide.right(y) - r) < 0.01);
  }
  for (let k = 1; k < banks.length; k++)
    for (let y = banks[k - 1][0]; y <= banks[k][0]; y += 3) {
      const a = banks[k - 1][1], b = banks[k][1];
      assert.ok(guide.left(y) >= Math.min(a, b) - 0.01 && guide.left(y) <= Math.max(a, b) + 0.01);
    }
});

for (const windy of [false, true]) {
  test(`guided river: water goes downstream round the bends${windy ? ' under drawn wind' : ''}`, () => {
    const scene = pictureField(guidedRgb(), guidedSpec);
    if (windy) scene.setStrokes([{ points: [[0.5, 0.2], [0.5, 0.95]], loop: false }]);
    const water = marks(scene, GUIDED.RIVER).filter((i) => i >= 13000);
    assert.ok(water.length > 500);
    let before = centres(scene.frame(1, true));
    for (let step = 1; step <= 10; step++) {
      const after = centres(scene.frame(1 + step * 0.1, true));
      // (a long jump is a faded reset back up the lane)
      const moved = water.filter((i) => Math.hypot(after[i][0] - before[i][0], after[i][1] - before[i][1]) < 25);
      assert.ok(moved.length > water.length * 0.8);
      const down = moved.filter((i) => after[i][1] > before[i][1]);
      assert.ok(down.length > moved.length * 0.99, `${down.length}/${moved.length} went downstream`);
      // (painted strokes point the way they travel: head below tail)
      const { path } = scene.frame(1 + step * 0.1);
      const headed = water.filter((i) => path[i * 6 + 5] > path[i * 6 + 1]);
      assert.ok(headed.length > water.length * 0.99, `${headed.length}/${water.length} head downstream`);
      const frac = ([x, y]) => (x - guide.left(y)) / (guide.right(y) - guide.left(y));
      const held = moved.filter((i) => Math.abs(frac(after[i]) - frac(before[i])) < 0.08);
      assert.ok(held.length > moved.length * 0.99, 'marks keep their streamline');
      before = after;
    }
  });
}

test('guided river: no water outside the banks, none leaks out', () => {
  const scene = pictureField(guidedRgb(), guidedSpec);
  const water = marks(scene, GUIDED.RIVER);
  for (let i = 0; i < scene.roles.length; i++)
    assert.equal(scene.roles[i] === GUIDED.RIVER, guide.inside(scene.homes.x[i], scene.homes.y[i]));
  assert.ok(!Array.from(scene.roles).includes(5), 'no water by colour');
  // (and banks that cross far in a short fall)
  const steep = [[230, 100, 130], [290, 420, 455], [350, 120, 165], [450, 700, 760], [720, 200, 330]];
  for (const [field, river] of [[scene, guide], [pictureField(guidedRgb(), { ...guidedSpec, banks: steep }), riverGuide(steep)]]) {
    const wet = field === scene ? water : marks(field, GUIDED.RIVER);
    assert.ok(wet.length > 500);
    for (const t of [0, 0.7, 3, 11, 40]) {
      const at = centres(field.frame(t, true));
      for (const i of wet) {
        const [x, y] = at[i];
        assert.ok(river.inside(x, y), `leak at t=${t}: ${x},${y}`);
      }
    }
  }
});

test('guided trees: trunks stay rooted, leaves sway together in small clusters', () => {
  const scene = pictureField(guidedRgb(), guidedSpec);
  const leaves = marks(scene, GUIDED.TREE), trunks = marks(scene, GUIDED.TRUNK);
  assert.ok(leaves.length > 500 && trunks.length > 20);
  const { x: hx, y: hy } = scene.homes;
  // (pairs of near neighbours)
  const cells = new Map(), pairs = [];
  for (const i of leaves) {
    const key = `${hx[i] >> 3},${hy[i] >> 3}`;
    if (cells.has(key)) pairs.push([cells.get(key), i]);
    else cells.set(key, i);
  }
  for (const t of [0, 1.3, 4, 9]) {
    const at = centres(scene.frame(t, true));
    const off = (i) => [at[i][0] - hx[i], at[i][1] - hy[i]];
    for (const i of leaves) assert.ok(Math.hypot(...off(i)) < 10, 'bounded');
    for (const i of trunks) assert.ok(Math.hypot(...off(i)) < 1.5, 'rooted');
    const apart = pairs.reduce((s, [a, b]) => s + Math.hypot(off(a)[0] - off(b)[0], off(a)[1] - off(b)[1]), 0);
    assert.ok(apart / pairs.length < 2.2, `neighbours go together (${apart / pairs.length})`);
    const dx = leaves.filter((i) => hx[i] < 300).map((i) => off(i)[0]);
    const mean = dx.reduce((s, v) => s + v, 0) / dx.length;
    assert.ok(Math.sqrt(dx.reduce((s, v) => s + (v - mean) ** 2, 0) / dx.length) > 1, 'not one block');
  }
});

test('guided scene: deterministic, and dots sit at the stroke centres', () => {
  const a = pictureField(guidedRgb(), guidedSpec), b = pictureField(guidedRgb(), guidedSpec);
  for (const t of [0, 2.5]) assert.deepEqual(snap(a.frame(t)), snap(b.frame(t)));
  const f = a.frame(4);
  const mids = Array.from({ length: f.n }, (_, i) => [f.path[i * 6 + 2] * 400 + 480, f.path[i * 6 + 3] * 400 + 360]);
  const dots = centres(a.frame(4, true));
  for (const i of [...marks(a, GUIDED.RIVER), ...marks(a, GUIDED.TREE), ...marks(a, GUIDED.TRUNK)])
    assert.ok(Math.hypot(mids[i][0] - dots[i][0], mids[i][1] - dots[i][1]) < 0.01);
});

const grassEdge = [[0, 480], [300, 440], [960, 500]];
const edgeY = (x) => x <= 300 ? 480 - (40 * x) / 300 : 440 + (60 * (x - 300)) / 660;
// The same meadow with red poppy heads in the foreground.
const poppyRgb = () => {
  const rgb = grassRgb();
  for (let y = 270; y < 340; y++)
    for (let x = 20; x < W - 20; x++) if (x % 40 < 6 && y % 24 < 6) rgb.set([210, 50, 40], (y * W + x) * 3);
  return rgb;
};
const edgeSpec = { kind: 'grass', line: 0.42, grassEdge };
const SKY = 1, GRASS = 2, HILL = 3;
// (tail, centre and head of each painted stroke, in scene units)
const strokes = (f) => Array.from({ length: f.n }, (_, i) =>
  [0, 2, 4].map((o) => [f.path[i * 6 + o] * 400 + 480, f.path[i * 6 + o + 1] * 400 + 360]));
const apart = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);

for (const windy of [false, true]) {
  test(`grass contour: far land holds still, near tips stir from pinned roots${windy ? ' under drawn wind' : ''}`, () => {
    const scene = pictureField(poppyRgb(), edgeSpec);
    if (windy) scene.setStrokes([{ points: [[0.05, 0.7], [0.95, 0.7]], loop: false }]);
    const { x: hx, y: hy } = scene.homes, all = Array.from(scene.roles.keys());
    const home = (i) => [hx[i], hy[i]];
    const land = (i) => scene.roles[i] === GRASS || scene.roles[i] === HILL;
    const far = all.filter((i) => scene.roles[i] !== SKY && (land(i) || hy[i] >= 0.42 * 720) && hy[i] < edgeY(hx[i]));
    const near = all.filter((i) => land(i) && hy[i] > edgeY(hx[i]) + 80);
    const poppies = near.filter((i) => scene.roles[i] === HILL);
    const blades = near.filter((i) => scene.roles[i] === GRASS && i >= 13000);
    const under = near.filter((i) => scene.roles[i] === GRASS && i < 13000);
    assert.ok(far.length > 500 && poppies.length > 50 && blades.length > 500 && under.length > 500);

    const first = strokes(scene.frame(0));
    const long = blades.filter((i) => apart(first[i][0], first[i][2]) > 4);
    const reach = new Float64Array(scene.roles.length);
    for (let step = 1; step <= 24; step++) {
      const t = step * 0.37;
      const dots = centres(scene.frame(t, true));
      for (const i of [...far, ...under]) assert.ok(apart(dots[i], home(i)) < 0.3, `dot drifted at t=${t}`);
      for (const i of poppies) {
        assert.ok(Math.abs(dots[i][1] - hy[i]) < 0.3, 'no bounce');
        assert.ok(Math.abs(dots[i][0] - hx[i]) < 4, 'gentle lean');
      }
      const now = strokes(scene.frame(t));
      for (const i of [...far, ...under]) assert.ok(apart(now[i][1], home(i)) < 0.3, `stroke drifted at t=${t}`);
      for (const i of long) {
        assert.ok(apart(now[i][0], first[i][0]) < 0.5, 'root pinned');
        assert.ok(Math.abs(apart(now[i][0], now[i][2]) - apart(first[i][0], first[i][2])) < 0.5, 'not stretched');
        const moved = apart(now[i][2], first[i][2]);
        assert.ok(moved < 10, 'bounded');
        reach[i] = Math.max(reach[i], moved);
      }
    }
    const stirred = long.filter((i) => reach[i] > 1);
    assert.ok(stirred.length > long.length * 0.4, `tips move (${stirred.length}/${long.length})`);
  });
}

test('grass contour: the sky is painted as before, and playback repeats', () => {
  const a = pictureField(poppyRgb(), edgeSpec), b = pictureField(poppyRgb(), edgeSpec);
  const plain = pictureField(poppyRgb(), { kind: 'grass', line: 0.42 });
  const sky = marks(a, SKY);
  assert.ok(sky.length > 500);
  for (const t of [0, 2.5, 7]) {
    const s = snap(a.frame(t)), p = snap(plain.frame(t));
    assert.deepEqual(s, snap(b.frame(t)));
    assert.equal(s.n, p.n);
    assert.deepEqual(s.keys, p.keys);
    for (const k of ['r', 'g', 'b', 'size']) assert.deepEqual(s[k], p[k]);
    for (const k of ['x', 'y']) for (const i of sky) assert.equal(s[k][i], p[k][i]);
  }
});

for (const windy of [false, true]) {
  test(`layered scene without grassEdge: no land wave, grass tips still stir${windy ? ' under drawn wind' : ''}`, () => {
    const scene = pictureField(poppyRgb(), { kind: 'grass', line: 0.42, planes: [{}] });
    if (windy) scene.setStrokes([{ points: [[0.05, 0.7], [0.95, 0.7]], loop: false }]);
    const land = [...marks(scene, GRASS), ...marks(scene, HILL)];
    assert.ok(marks(scene, GRASS).length > 500 && marks(scene, HILL).length > 50);
    const first = strokes(scene.frame(0));
    const reach = new Float64Array(scene.roles.length);
    for (let step = 1; step <= 24; step++) {
      const t = step * 0.37;
      const now = strokes(scene.frame(t));
      for (const i of land) {
        // (only the dab's own tiny ellipse moves its root)
        assert.ok(apart(now[i][0], first[i][0]) < 2.5, `root moved at t=${t}`);
        reach[i] = Math.max(reach[i], apart(now[i][2], first[i][2]));
      }
    }
    const stirred = marks(scene, GRASS).filter((i) => reach[i] > 3);
    assert.ok(stirred.length > 500, `tips move (${stirred.length})`);
  });
}

const cases = [
  ['grass', grassRgb, { kind: 'grass', line: 0.42, title: 'The Long Grass' }],
  ['river', riverRgb, { kind: 'river', line: 0.3, title: 'The Cyan River' }],
];
const FIELDS = ['x', 'y', 'z', 'r', 'g', 'b', 'seen', 'size'];
// frame() reuses its result, so copy what we compare.
const snap = (f) => {
  const s = { n: f.n, keys: Array.from(f.keys).slice(0, f.n) };
  for (const k of FIELDS) s[k] = Array.from(f.now[k]).slice(0, f.n);
  return s;
};
const assertFinite = (s, label) => {
  assert.ok(s.n > 0, `${label}: has marks`);
  assert.equal(s.keys.length, s.n, `${label}: a key per mark`);
  for (const k of FIELDS) assert.ok(s[k].length === s.n && s[k].every(Number.isFinite), `${label}: ${k} finite`);
};
const tails = (f) => typeof f.long === 'number' ? f.long : Array.from(f.long ?? []).slice(0, f.n).reduce((a, v) => a + (v ? 1 : 0), 0);

for (const [name, makeRgb, spec] of cases) {
  test(`${name}: finite marks at t=0,2,10 and dots mode has no tails`, () => {
    const scene = pictureField(makeRgb(), spec);
    for (const t of [0, 2, 10]) {
      assertFinite(snap(scene.frame(t)), `${name} t=${t}`);
      const dots = scene.frame(t, true);
      assertFinite(snap(dots), `${name} dots t=${t}`);
      assert.equal(tails(dots), 0, `${name} dots t=${t}: no tails`);
    }
  });

  test(`${name}: keys are stable identities and no mark stays frozen`, () => {
    const scene = pictureField(makeRgb(), spec);
    const frames = [0, 1, 2, 5, 10].map((t) => snap(scene.frame(t)));
    const maps = frames.map((s) => new Map(s.keys.map((k, i) => [k, i])));
    frames.forEach((s, f) => assert.equal(maps[f].size, s.n, 'keys unique within a frame'));
    const shared = frames[0].keys.filter((k) => maps.every((m) => m.has(k)));
    assert.ok(shared.length >= frames[0].n * 0.25, `enough dabs persist (${shared.length}/${frames[0].n})`);
    const frozen = shared.filter((k) => frames.every((s, f) => {
      const i = maps[f].get(k), j = maps[0].get(k);
      return s.x[i] === frames[0].x[j] && s.y[i] === frames[0].y[j];
    }));
    assert.equal(frozen.length, 0, `${frozen.length} of ${shared.length} marks never moved`);
  });

  test(`${name}: start is repeatable and a wind gesture plays finite`, () => {
    const a = pictureField(makeRgb(), spec), b = pictureField(makeRgb(), spec);
    assert.deepEqual(snap(a.frame(0)), snap(b.frame(0)));
    a.setStrokes([{ points: [[0.1, 0.1], [0.8, 0.6]], loop: false }]);
    for (const t of [0.5, 1, 3, 10]) {
      assertFinite(snap(a.frame(t)), `${name} wind t=${t}`);
      const w = a.wind.sample(480, 360, t);
      const nums = typeof w === 'object' ? Object.values(w).filter((v) => typeof v === 'number') : [w];
      assert.ok(nums.length > 0 && nums.every(Number.isFinite), `${name} wind sample finite t=${t}`);
    }
  });
}
