// The living painting's interpreter (examples/living-painting/interpret.js): a book's layered
// manifest read into strokePainter frames. Synthetic book only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { interpret } from '../examples/living-painting/interpret.js';

// a seeded scatter inside a box, with a palette index and an optional part index
function scatter(n, [x0, y0, x1, y1], seed, partOf) {
  let s = seed >>> 0;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
  const x = [], y = [], c = [], p = [];
  for (let i = 0; i < n; i++) {
    const px = Math.round(x0 + rnd() * (x1 - x0)), py = Math.round(y0 + rnd() * (y1 - y0));
    x.push(px); y.push(py); c.push(Math.floor(rnd() * 4));
    if (partOf) p.push(partOf(px, py));
  }
  return { x, y, c, p };
}
const PAL = ['#1a2a40', '#71afd7', '#d9a441', '#f5e6b0'];
// `only`: keep just these layer ids in the manifest (the paintings are the same either way)
function book(only) {
  const layers = [
    ['sky', 'sky_base', 0.9, 1200, [0, 0, 640, 480]],
    ['clouds', 'clouds', 0.8, 300, [80, 40, 560, 200]],
    ['cottage', 'mid', 0.5, 200, [420, 180, 620, 330]],
    ['windows', 'light', 0.47, 40, [450, 285, 520, 300]],
    ['meadow', 'near', 0.36, 600, [0, 290, 640, 480]],
    ['tree', 'tree', 0.28, 600, [40, 0, 480, 360]],
    ['figure', 'character', 0.14, 300, [85, 246, 202, 435]],
  ];
  const paintings = {}, entities = {};
  layers.forEach(([id, role, , n, box], k) => {
    let parts, partOf, swing;
    if (role === 'tree') {
      parts = ['trunk', 'crown', 'leaves_0', 'leaves_1'];
      partOf = (x, y) => (y > 220 && x > 200 && x < 300 ? 0 : y > 210 ? 1 : x < 250 ? 2 : 3);
      swing = ['leaves_0', 'leaves_1'].map((part, i) => ({ part, about: [-0.13, 0], angle: 0.0055, duration: 1.95, phase: 0.14 + i * 0.03 }));
    }
    if (role === 'character') {
      parts = ['legs', 'torso', 'head', 'cloak'];
      partOf = (x, y) => (y > 369 ? 0 : y < 278 ? 2 : x < 143 ? 3 : 1);
      swing = [
        { part: 'torso', about: [-0.2302, 0.2015], angle: 0.0046, duration: 3.5, phase: 0 },
        { part: 'head', about: [-0.2286, 0.0615], angle: 0.0185, duration: 3.5, phase: 0.12 },
        { part: 'cloak', about: [-0.2732, 0.0729], angle: -0.0074, duration: 2.4, phase: 0 },
      ];
    }
    const s = scatter(n, box, 17 + k, partOf);
    paintings[`${id}_paint`] = { x: s.x, y: s.y, c: s.c, palette: PAL, width: 640, height: 480, ...(parts ? { p: s.p, parts } : {}) };
    entities[id] = { id, forms: { main: { painting: `${id}_paint`, ...(swing ? { swing } : {}) } } };
  });
  return {
    width: 640, height: 480, paintings, entities,
    layeredManifest: {
      version: 1,
      layers: layers.filter(([id]) => !only || only.includes(id)).map(([id, role, depth]) => ({ id, role, depth, renderMode: 'plane' })),
    },
  };
}
const snap = f => ({
  n: f.n, path: Array.from(f.path.subarray(0, f.n * 6)), long: Array.from(f.long.subarray(0, f.n)),
  ...Object.fromEntries(['r', 'g', 'b', 'size', 'seen', 'here', 'z'].map(k => [k, Array.from(f.now[k].subarray(0, f.n))])),
});
// the marks of one layer, found by colour-independent order: [start, end) by counting from the front
const meanX = (f, from, to) => { let s = 0; for (let j = from; j < to; j++) s += f.path[(j * 3 + 2) * 2]; return s / (to - from); };

test('a frame is what strokePainter paints: n, now, places 3, path, long', () => {
  const life = interpret(book());
  assert.equal(life.duration, 12);
  const f = life.frame(2);
  assert.equal(f.places, 3);
  assert.ok(f.n > 2000, `n=${f.n}`);
  for (const k of ['r', 'g', 'b', 'size', 'seen', 'here', 'z']) assert.ok(f.now[k] instanceof Float32Array && f.now[k].length >= f.n, k);
  assert.ok(f.path.length >= f.n * 6 && f.long.length >= f.n);
  for (let j = 0; j < f.n; j++) {
    for (const k of ['r', 'g', 'b']) assert.ok(f.now[k][j] >= 0 && f.now[k][j] <= 255);
    assert.ok(f.now.size[j] > 0 && Number.isFinite(f.long[j]));
    assert.ok(f.now.seen[j] >= 0 && f.now.seen[j] <= 1);
  }
  // everything on the one frame: 2.4 x 1.8, centred, with a little room for motion
  for (let j = 0; j < f.n * 3; j++) {
    assert.ok(Math.abs(f.path[j * 2]) < 1.35 && Math.abs(f.path[j * 2 + 1]) < 1.05);
  }
  assert.equal(life.frame(3), f, 'the same arrays are reused');
});

test('deterministic, and a seamless 12s loop', () => {
  const a = snap(interpret(book()).frame(4.25)), b = snap(interpret(book()).frame(4.25));
  assert.deepEqual(a, b);
  const life = interpret(book());
  const s0 = snap(life.frame(0)), s12 = snap(life.frame(12)), s24 = snap(life.frame(24));
  assert.deepEqual(s0, s12);
  assert.deepEqual(s0, s24);
  // and the moment before the end is close to the start (no snap at the seam), for every mark
  // visible on both sides (fallen leaves reset while hidden)
  const end = snap(life.frame(11.999));
  let most = 0;
  for (let j = 0; j < s0.n; j++) {
    if (!(s0.seen[j] > 0 && end.seen[j] > 0)) continue;
    for (let i = j * 6; i < j * 6 + 6; i++) most = Math.max(most, Math.abs(end.path[i] - s0.path[i]));
  }
  assert.ok(most < 0.01, `seam jump ${most}`);
});

test('a layer hashes by its id: solo, it paints the same marks as in the full book', () => {
  const fullLife = interpret(book()), soloLife = interpret(book(['figure']));
  const full = fullLife.frame(0.5), solo = snap(soloLife.frame(0.5));
  // the figure is the last painted layer; after it come window glows, the cloak's flow, leaves
  assert.ok(soloLife.flow > 0 && soloLife.flow === fullLife.flow, `flow ${soloLife.flow} / ${fullLife.flow}`);
  const own = solo.n - soloLife.flow, tail = full.n - solo.n;
  let found = -1;
  for (let s = 0; s <= tail && found < 0; s++) if (full.path[s * 6 + 4] === solo.path[4] && full.path[s * 6 + 5] === solo.path[5]) found = s;
  assert.ok(found >= 0, 'solo figure marks found in the full book');
  for (let j = 0; j < own; j++) assert.equal(full.now.size[found + j], solo.size[j]);
  // and the same flowing paint, row for row
  const f0 = full.n - fullLife.leaves - fullLife.flow;
  for (let k = 0; k < soloLife.flow; k++) {
    for (let i = 0; i < 6; i++) assert.equal(full.path[(f0 + k) * 6 + i], solo.path[(own + k) * 6 + i]);
    assert.equal(full.now.seen[f0 + k], solo.seen[own + k]);
    assert.equal(full.now.size[f0 + k], solo.size[own + k]);
  }
});

test('leaves let go, fly left, and are all hidden by 11.95s', () => {
  const life = interpret(book());
  assert.ok(life.leaves >= 2, `leaves ${life.leaves}`);
  const N = life.leaves;
  const first = new Array(N).fill(null), last = new Array(N).fill(null);
  for (let t = 0; t <= 11.95 + 1e-9; t += 0.05) {
    const f = life.frame(t);
    for (let k = 0; k < N; k++) {
      const j = f.n - N + k, x = f.path[(j * 3 + 1) * 2];
      if (f.now.seen[j] > 0.5) { if (first[k] == null) first[k] = x; last[k] = x; }
    }
  }
  for (let k = 0; k < N; k++) {
    assert.ok(first[k] != null, `leaf ${k} is seen in flight`);
    assert.ok(last[k] < first[k] - 0.05, `leaf ${k} drifts left ${first[k]} -> ${last[k]}`);
  }
  const f = life.frame(11.95);
  for (let k = 0; k < N; k++) assert.equal(f.now.seen[f.n - N + k], 0, `leaf ${k} hidden at 11.95`);
});

test('the gust: legs planted, cape eases a few px left at t~4.7, windows come on', () => {
  const b = book();
  const life = interpret(b);
  const calm = snap(life.frame(0.5)), gusty = snap(life.frame(4.7));
  // figure is the last layer: legs never move; the cloak goes left. Only the painted figure is
  // measured: the cloak's flowing paint and the free leaves (the rows after it) travel on their own
  const cloth = calm.n - life.flow - life.leaves, fig = 300;
  const figStart = cloth - fig - 64; // margin for glows; find by x range instead:
  let legsMoved = 0, cloakDx = 0, cloakN = 0, cloakMost = 0;
  const L = b.paintings.figure_paint;
  for (let j = Math.max(0, figStart); j < cloth; j++) {
    const x = calm.path[(j * 3 + 2) * 2], y = calm.path[(j * 3 + 2) * 2 + 1];
    const px = x / (2.4 / 640) + 320, py = y / (2.4 / 640) + 240;
    if (px < 80 || px > 210 || py < 240 || py > 440) continue;
    const dx = gusty.path[(j * 3 + 2) * 2] - x;
    if (py > 392) legsMoved = Math.max(legsMoved, Math.abs(dx));
    if (px < 140 && py > 290 && py < 365) { cloakDx += dx; cloakN++; cloakMost = Math.max(cloakMost, Math.abs(dx)); }
  }
  assert.ok(L.x.length === 300);
  assert.ok(legsMoved < 1e-6, `legs moved ${legsMoved}`);
  // subdued: the cloth goes left by a px or two on average, never more than ~6px (2.4 / 960 = 1px)
  const VPX = 2.4 / 960;
  assert.ok(cloakN > 10 && cloakDx / cloakN < -0.6 * VPX, `cape dx ${cloakDx / cloakN / VPX}px`);
  assert.ok(cloakMost < 6 * VPX, `cape at most ${cloakMost / VPX}px`);
  // a soft swell, not an attack: the cloth at 4.0s is still well short of its peak at 4.7s
  const early = snap(life.frame(4.0));
  let earlyDx = 0;
  for (let j = Math.max(0, figStart); j < cloth; j++) {
    const px = calm.path[(j * 3 + 2) * 2] / (2.4 / 640) + 320, py = calm.path[(j * 3 + 2) * 2 + 1] / (2.4 / 640) + 240;
    if (px > 80 && px < 140 && py > 290 && py < 365) earlyDx += early.path[(j * 3 + 2) * 2] - calm.path[(j * 3 + 2) * 2];
  }
  assert.ok(earlyDx > 0.7 * cloakDx, `early ${earlyDx / cloakN / VPX}px vs peak ${cloakDx / cloakN / VPX}px`);
  // windows: brighter at 6s than at 1s (warm marks inside the window box)
  const lit = t => {
    const f = interpret(b).frame(t);
    let s = 0;
    for (let j = 0; j < f.n; j++) {
      const px = f.path[(j * 3 + 2) * 2] / (2.4 / 640) + 320, py = f.path[(j * 3 + 2) * 2 + 1] / (2.4 / 640) + 240;
      if (px > 445 && px < 525 && py > 282 && py < 303) s += f.now.r[j] * f.now.seen[j];
    }
    return s;
  };
  assert.ok(lit(6) > lit(1));
});

test('sky and cloud air travels along its brush tangent, and recycles without pops', () => {
  const life = interpret(book(['sky', 'clouds']));
  // progress: from 3s to 4s, each clearly visible mark's dot moves forward along its own stroke
  const a = snap(life.frame(3)), b = snap(life.frame(4));
  let fwd = 0, count = 0, sum = 0;
  for (let j = 0; j < a.n; j++) {
    if (!(a.seen[j] > 0.3 && b.seen[j] > 0.3)) continue;
    const o = j * 6, tx = a.path[o + 4] - a.path[o], ty = a.path[o + 5] - a.path[o + 1], l = Math.hypot(tx, ty);
    const p = ((b.path[o + 4] - a.path[o + 4]) * tx + (b.path[o + 5] - a.path[o + 5]) * ty) / l;
    count++; sum += p; if (p > 0) fwd++;
  }
  assert.ok(count > 600, `visible ${count}`);
  assert.ok(fwd / count > 0.95, `forward share ${fwd / count}`);
  // ~35px (sky) / ~22px (clouds) per 12s at 960 wide: 1px = 2.4 / 960
  const px = sum / count / (2.4 / 960);
  assert.ok(px > 1.5 && px < 4, `mean progress ${px}px/s`);
  // continuity: through the whole loop, a mark visible in two frames 0.1s apart never jumps
  // (all three places, so a recycle cannot streak), and recycles do happen
  let prev = snap(life.frame(0)), most = 0, recycled = 0;
  for (let k = 1; k <= 120; k++) {
    const cur = snap(life.frame(k * 0.1));
    for (let j = 0; j < cur.n; j++) {
      if (prev.seen[j] > 0 && cur.seen[j] > 0) {
        for (let i = j * 6; i < j * 6 + 6; i++) most = Math.max(most, Math.abs(cur.path[i] - prev.path[i]));
      } else if (prev.seen[j] === 0 && cur.seen[j] > 0) recycled++;
    }
    prev = cur;
  }
  // (a recycle pop would jump a whole run: ~0.05..0.09)
  assert.ok(most < 0.005, `jump ${most}`);
  assert.ok(recycled > 500, `recycled ${recycled}`);
});

test('wind 0: no free leaves, and the tree only sways', () => {
  const calm = interpret(book(), { wind: 0 }), windy = interpret(book());
  assert.equal(calm.leaves, 0);
  assert.equal(calm.frame(5).n, windy.frame(5).n - windy.leaves);
  const tree = b => {
    const l = interpret(book(['tree']), b), f0 = snap(l.frame(1)), f1 = snap(l.frame(4.7));
    let m = 0;
    for (let j = 0; j < f0.n; j++) if (f0.seen[j] > 0 && f1.seen[j] > 0) for (let i = j * 6; i < j * 6 + 6; i++) m = Math.max(m, Math.abs(f1.path[i] - f0.path[i]));
    return m;
  };
  assert.ok(tree({ wind: 1 }) > tree({ wind: 0 }), 'wind moves the tree more than calm');
});

test('direction: scale, mix, wind, frame', () => {
  const b = book();
  const one = snap(interpret(b).frame(4));
  const big = snap(interpret(b, { scale: 2 }).frame(4));
  assert.ok(Math.abs(big.size[0] - one.size[0] * 2) < 1e-4);
  // mix 0: the book's own colours (with grain)
  const raw = snap(interpret(b, { mix: 0 }).frame(1));
  const pal = PAL.map(h => parseInt(h.slice(1, 3), 16));
  assert.ok(pal.some(r => Math.abs(raw.r[0] - r) <= r * 0.07));
  // no wind: the figure alone (a stable set of marks) barely moves from t=1 to the gust at 4.7
  // (its painted cloth only: the flowing paint rows after it run down the folds either way)
  const fig = book(['figure']);
  const still = interpret(fig, { wind: 0 }), windy = interpret(fig, { wind: 1 });
  assert.equal(still.flow, windy.flow);
  const spread = l => {
    const f0 = snap(l.frame(1)), f1 = snap(l.frame(4.7));
    assert.equal(f0.n, f1.n);
    let m = 0;
    for (let i = 0; i < (f0.n - l.flow) * 6; i++) m = Math.max(m, Math.abs(f1.path[i] - f0.path[i]));
    return m;
  };
  assert.ok(spread(windy) > spread(still) * 2, `spread ${spread(windy)} vs ${spread(still)}`);
  // a wider frame scales positions
  const wide = snap(interpret(b, { frameWidth: 4.8, frameHeight: 3.6 }).frame(0.5));
  const narrow = snap(interpret(b).frame(0.5));
  assert.ok(Math.abs(wide.path[0] - narrow.path[0] * 2) < 1e-3);
});
