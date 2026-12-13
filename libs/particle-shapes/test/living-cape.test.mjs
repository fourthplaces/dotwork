// The living painting's cloak flow (examples/living-painting/cape.js, run by interpret.js): a few
// flicks of gold paint running down the traveler's cloak folds, carried by the cloth, drifting off
// the hem and fading. Synthetic books only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { capeFolds, capeMarks, capeFlick, routeAt } from '../examples/living-painting/cape.js';
import { interpret } from '../examples/living-painting/interpret.js';

const W = 640, H = 480, FIT = 2.4 / W, VPX = 2.4 / 960; // one viewer pixel, in page units
const toPx = (x, y) => [x / FIT + W / 2, y / FIT + H / 2];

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
// the traveler of the living-painting test book: legs, torso, head and a cloak to the left
const CLOAK_BOX = [85, 278, 142, 369];
function book({ parts = true } = {}) {
  const s = scatter(300, [85, 246, 202, 435], 23, (x, y) => (y > 369 ? 0 : y < 278 ? 2 : x < 143 ? 3 : 1));
  const swing = [
    { part: 'torso', about: [-0.2302, 0.2015], angle: 0.0046, duration: 3.5, phase: 0 },
    { part: 'head', about: [-0.2286, 0.0615], angle: 0.0185, duration: 3.5, phase: 0.12 },
    { part: 'cloak', about: [-0.2732, 0.0729], angle: -0.0074, duration: 2.4, phase: 0 },
  ];
  const painting = { x: s.x, y: s.y, c: s.c, palette: PAL, ...(parts ? { p: s.p, parts: ['legs', 'torso', 'head', 'cloak'] } : {}) };
  return {
    width: W, height: H,
    paintings: { figure_paint: painting },
    entities: { figure: { id: 'figure', forms: { main: { painting: 'figure_paint', swing } } } },
    layeredManifest: { version: 1, layers: [{ id: 'figure', role: 'character', depth: 0.14, renderMode: 'plane' }] },
  };
}
const NECK = [320 - 0.2286 * W, 240 + 0.0615 * W]; // the head pivot, book px
// the flow rows of a frame: [from, to)
const flowRows = (life, f) => [f.n - life.leaves - life.flow, f.n - life.leaves];
const dot = (f, j) => [f.path[j * 6 + 4], f.path[j * 6 + 5]];
const TIMES = Array.from({ length: 240 }, (_, i) => i * 0.05);

// ---- the pure helper -------------------------------------------------------------------------
// a hero-like cloak (reference frame 960 x 720 -> page units): fastened at the collar, sweeping
// down-left to its trailing edge and rolling down to a lower hem
const ref = (px, py) => [(px - 480) / 400, (py - 360) / 400];
function heroCloth() {
  let s = 99;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
  const poly = [[252, 426], [222, 440], [124, 502], [118, 528], [170, 582], [214, 560], [252, 470]];
  const inside = (x, y) => {
    let c = false;
    for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
      const [xi, yi] = poly[i], [xk, yk] = poly[k];
      if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) c = !c;
    }
    return c;
  };
  const xs = [], ys = [], vs = [];
  while (xs.length < 900) {
    const px = 110 + rnd() * 150, py = 420 + rnd() * 170;
    if (!inside(px, py)) continue;
    const [x, y] = ref(px, py);
    xs.push(x); ys.push(y); vs.push(rnd());
  }
  return {
    neck: ref(261, 420), pivot: ref(217.8, 430), joints: [ref(196, 484), ref(179, 526)], xs, ys, vs,
  };
}

test('cape.js: three folds from the neck down the cloth, ending on the cloak and drifting off it', () => {
  const cloth = heroCloth(), folds = capeFolds(cloth);
  assert.equal(folds.length, 3);
  const near = (p, q, px) => Math.hypot(p[0] - q[0], p[1] - q[1]) < px / 400;
  const onCloth = p => cloth.xs.some((x, i) => Math.hypot(x - p[0], cloth.ys[i] - p[1]) < 14 / 400);
  const P = new Float64Array(8);
  for (const f of folds) {
    const a = [...routeAt(f, 0, P).slice(0, 2)], hem = [...routeAt(f, f.on, P).slice(0, 2)], end = [...routeAt(f, f.total, P).slice(0, 2)];
    assert.ok(near(a, cloth.neck, 20), `starts at the neck ${a.map(v => v * 400 + 480)}`);
    assert.ok(hem[1] > a[1] + 40 / 400 && hem[0] < a[0] - 30 / 400, 'runs down and out (left)');
    assert.ok(onCloth(hem), 'its hem end is on the cloth');
    assert.ok(end[1] > hem[1] && end[0] < hem[0] + 2 / 400, 'the drift goes on down, off the hem');
    assert.ok(f.total > f.on && f.total - f.on < 0.35 * f.total, 'a short drift');
    // below the collar, the fold lies on (or very near) the cloak all the way to the hem
    for (let d = 0.15 * f.on; d <= f.on; d += f.on / 12) {
      routeAt(f, d, P);
      assert.ok(cloth.xs.some((x, i) => Math.hypot(x - P[0], cloth.ys[i] - P[1]) < 14 / 400), `on the cloth at ${(P[0] * 400 + 480).toFixed(0)},${(P[1] * 400 + 360).toFixed(0)}`);
    }
  }
  // the outer fold sweeps to the trailing edge, the long roll goes lower
  const P0 = new Float64Array(8), P1 = new Float64Array(8);
  routeAt(folds[0], folds[0].on, P0); routeAt(folds[1], folds[1].on, P1);
  assert.ok(P0[0] < P1[0], 'outer fold ends further out');
  assert.ok(P1[1] > P0[1], 'the roll ends lower');
  // the outer fold follows the reference sweep: through ~(207, 494) towards the edge at ~(130, 510)
  let best = Infinity;
  for (let d = 0; d <= folds[0].on; d += folds[0].on / 60) {
    routeAt(folds[0], d, P);
    best = Math.min(best, Math.hypot(P[0] - ref(207, 494)[0], P[1] - ref(207, 494)[1]));
  }
  assert.ok(best < 14 / 400, `passes ${best * 400}px from (207, 494)`);
  // no cloak, no folds
  assert.deepEqual(capeFolds({ ...cloth, xs: cloth.xs.slice(0, 5), ys: cloth.ys.slice(0, 5) }), []);
  assert.deepEqual(capeFolds({ ...cloth, neck: null }), []);
  assert.deepEqual(capeMarks([]), []);
});

test('cape.js: marks are varied, stable, and travel one way, unseen outside their life', () => {
  const folds = capeFolds(heroCloth()), marks = capeMarks(folds, { count: 26, seed: 7 });
  assert.equal(marks.length, 26);
  assert.deepEqual(marks, capeMarks(folds, { count: 26, seed: 7 }), 'deterministic');
  assert.ok(new Set(marks.map(m => m.fold)).size === 3, 'all three folds carry paint');
  for (const m of marks) {
    assert.ok(m.len >= 3 && m.len <= 8 && m.wid >= 1.8 && m.wid <= 3.6, `len ${m.len} wid ${m.wid}`);
    assert.ok(m.life >= 6.5 && m.life <= 9, `life ${m.life}`);
  }
  const O = new Float64Array(13), unit = 1 / 400;
  for (const m of marks) {
    const f = folds[m.fold];
    let seenAny = false;
    for (let t = 0; t < 12; t += 0.05) {
      capeFlick(m, f, t, unit, O);
      const live = ((((t / 12 + m.phase) % 1) + 1) % 1) * 12 < m.life;
      if (!live) { assert.ok(O[6] < 1e-9, 'unseen outside its life'); continue; }
      if (O[6] > 0) seenAny = true;
      // tail .. dot: about `len` px from tail to dot, and the dot leads down the fold
      const len = Math.hypot(O[4] - O[0], O[5] - O[1]) / unit;
      if (O[6] > 0.3) {
        assert.ok(len > 0.6 * m.len && len < 1.1 * m.len + 0.3, `flick ${len}px of ${m.len}`);
        assert.ok(O[5] >= O[1] - 0.5 * unit, 'the dot is below its tail');
      }
    }
    assert.ok(seenAny);
  }
});

// ---- in the painting -------------------------------------------------------------------------
test('flow: fixed rows just before the leaves, in front of the figure, warm, small', () => {
  const life = interpret(book());
  assert.equal(life.flow, 26);
  const f = life.frame(3);
  const [a, b] = flowRows(life, f);
  assert.equal(b - a, 26);
  for (let j = a; j < b; j++) {
    assert.equal(f.now.z[j], Math.fround(0.066), 'just in front of the figure (0.07)');
    assert.ok(f.now.r[j] >= f.now.g[j] && f.now.g[j] >= f.now.b[j] && f.now.r[j] > 100, `gold/ochre ${f.now.r[j]},${f.now.g[j]},${f.now.b[j]}`);
    const wpx = f.now.size[j] / (130 * 0.72) / VPX;
    assert.ok(wpx >= 1.8 - 1e-4 && wpx <= 3.6 + 1e-4, `width ${wpx}px`);
  }
  // the row count never changes, wind or not; no cloak, no flow
  for (const t of [0, 4.7, 11.9]) assert.equal(life.frame(t).n, f.n);
  const calm = interpret(book(), { wind: 0 });
  assert.equal(calm.flow, 26);
  assert.equal(calm.frame(4).n, f.n);
  assert.equal(interpret(book({ parts: false })).flow, 0);
});

test('flow: 12-22 flicks in view, each 3-8px, moving slowly down (no faster than ~1 px/frame)', () => {
  const life = interpret(book());
  let views = 0, speedSum = 0, speedN = 0, fastest = 0, prev = null;
  for (const t of TIMES) {
    const f = life.frame(t), [a, b] = flowRows(life, f);
    let inView = 0;
    const cur = [];
    for (let j = a; j < b; j++) {
      cur.push({ seen: f.now.seen[j], d: dot(f, j) });
      if (f.now.seen[j] > 0.3) {
        inView++;
        assert.ok(f.long[j] > 2.4 * VPX && f.long[j] < 8.5 * VPX, `flick ${f.long[j] / VPX}px`);
      }
    }
    views += inView;
    if (prev) for (let k = 0; k < cur.length; k++) {
      if (!(prev[k].seen > 0.2 && cur[k].seen > 0.2)) continue;
      const v = Math.hypot(cur[k].d[0] - prev[k].d[0], cur[k].d[1] - prev[k].d[1]) / VPX / 0.05;
      speedSum += v; speedN++; fastest = Math.max(fastest, v);
    }
    prev = cur;
  }
  const mean = views / TIMES.length;
  assert.ok(mean >= 12 && mean <= 22, `${mean} in view on average`);
  assert.ok(speedSum / speedN > 8 && speedSum / speedN < 45, `mean ${speedSum / speedN}px/s`);
  assert.ok(fastest < 60, `fastest ${fastest}px/s`);
});

test('flow: each flick starts at the neck, runs down the cloak and drifts off the hem before fading', () => {
  const life = interpret(book());
  const N = life.flow, onset = new Array(N).fill(null), lowest = new Array(N).fill(-Infinity), off = new Array(N).fill(false);
  let prev = null;
  for (let t = 0; t <= 24; t += 0.05) {
    const f = life.frame(t), [a] = flowRows(life, f);
    for (let k = 0; k < N; k++) {
      const s = f.now.seen[a + k], px = toPx(...dot(f, a + k));
      if (prev && prev[k] === 0 && s > 0 && onset[k] == null) onset[k] = px;
      if (s > 0.05) {
        lowest[k] = Math.max(lowest[k], px[1]);
        if (px[1] > CLOAK_BOX[3] + 2 || px[0] < CLOAK_BOX[0] - 2) off[k] = true;
      }
    }
    prev = Array.from({ length: N }, (_, k) => f.now.seen[a + k]);
  }
  for (let k = 0; k < N; k++) {
    assert.ok(onset[k], `flick ${k} appears`);
    const d = Math.hypot(onset[k][0] - NECK[0], onset[k][1] - NECK[1]);
    assert.ok(d < 22, `flick ${k} appears ${d}px from the neck`);
    assert.ok(lowest[k] > NECK[1] + 0.6 * (CLOAK_BOX[3] - NECK[1]), `flick ${k} runs down to ${lowest[k]}`);
  }
  const drifted = off.filter(Boolean).length;
  assert.ok(drifted >= N * 0.6, `${drifted} of ${N} drift visibly off the hem`);
});

test('flow: seamless through the loop, no pops between frames', () => {
  const life = interpret(book());
  const s0 = life.frame(0), [a, b] = flowRows(life, s0);
  const snap = f => ({ path: Array.from(f.path.subarray(a * 6, b * 6)), seen: Array.from(f.now.seen.subarray(a, b)) });
  const first = snap(s0);
  assert.deepEqual(snap(life.frame(12)), first);
  assert.deepEqual(snap(life.frame(24)), first);
  let prev = first, most = 0, recycled = 0;
  for (let k = 1; k <= 240; k++) {
    const cur = snap(life.frame(k * 0.05));
    for (let j = 0; j < b - a; j++) {
      if (prev.seen[j] > 0 && cur.seen[j] > 0) for (let i = j * 6; i < j * 6 + 6; i++) most = Math.max(most, Math.abs(cur.path[i] - prev.path[i]));
      else if (prev.seen[j] === 0 && cur.seen[j] > 0) recycled++;
      // a recycle starts unseen: no flick ever appears at strength
      if (prev.seen[j] === 0) assert.ok(cur.seen[j] < 0.15, `pops in at ${cur.seen[j]}`);
    }
    prev = cur;
  }
  assert.ok(most < 4 * VPX, `jump ${most / VPX}px`);
  assert.ok(recycled >= 26, `recycled ${recycled}`);
});

test('flow: carried by the cloth, a few px left with the gust, identical before it', () => {
  const windy = interpret(book()), still = interpret(book(), { wind: 0 });
  const calmW = windy.frame(0.5), calmS = still.frame(0.5), [a, b] = flowRows(windy, calmW);
  for (let j = a; j < b; j++) for (let i = 0; i < 6; i++) assert.ok(Math.abs(calmW.path[j * 6 + i] - calmS.path[j * 6 + i]) < 1e-9);
  const gw = windy.frame(4.7), gs = still.frame(4.7);
  let sum = 0, cnt = 0, most = 0;
  for (let j = a; j < b; j++) {
    if (gw.now.seen[j] <= 0) continue;
    const px = toPx(...dot(gs, j));
    const dx = gw.path[j * 6 + 4] - gs.path[j * 6 + 4], dy = gw.path[j * 6 + 5] - gs.path[j * 6 + 5];
    most = Math.max(most, Math.hypot(dx, dy));
    if (px[0] < CLOAK_BOX[2] - 15) { sum += dx; cnt++; } // well out on the cloak
  }
  assert.ok(cnt >= 3, `on the cloak ${cnt}`);
  assert.ok(sum / cnt < -0.5 * VPX, `carried left ${sum / cnt / VPX}px`);
  assert.ok(most < 6 * VPX, `at most ${most / VPX}px`);
  // the painted cloth under it moves the same way
  const [c0, c1] = [0, a];
  let cloth = 0, cn = 0;
  for (let j = c0; j < c1; j++) {
    const px = toPx(calmS.path[j * 6 + 4], calmS.path[j * 6 + 5]);
    if (px[0] < CLOAK_BOX[2] - 15 && px[1] > CLOAK_BOX[1] && px[1] < CLOAK_BOX[3]) { cloth += gw.path[j * 6 + 4] - gs.path[j * 6 + 4]; cn++; }
  }
  assert.ok(cn > 10 && cloth / cn < 0, `cloth ${cloth / cn / VPX}px`);
});
