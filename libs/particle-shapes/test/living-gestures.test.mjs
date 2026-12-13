// The living painting's finger-drawn currents (examples/living-painting/gestures.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { gestureField } from '../examples/living-painting/gestures.js';

const HW = 1.2, HH = 0.9, PX = HW / 480; // a 960 x 720 px frame
const pg = (X, Y) => [(X - 480) * PX, (Y - 360) * PX];
const nm = (X, Y) => [X / 960, Y / 720];
const HALF = 3 * PX;

// rest marks on an 8 px grid (horizontal dabs); `kind` may vary by place
function marks(kindAt = () => ({ kind: 'clouds' })) {
  const P = [];
  for (let Y = 4; Y < 720; Y += 8) for (let X = 4; X < 960; X += 8) {
    const [x, y] = pg(X, Y);
    P.push({ x, y, ux: 1, uy: 0, half: HALF, X, Y, ...kindAt(X, Y) });
  }
  return P;
}
function fresh(P, shiftY = 0) {
  const n = P.length, path = new Float32Array(n * 6), long = new Float32Array(n), seen = new Float32Array(n).fill(1);
  P.forEach((m, j) => {
    for (let k = 0; k < 3; k++) { path[j * 6 + 2 * k] = m.x + (k - 1) * HALF; path[j * 6 + 2 * k + 1] = m.y + shiftY * PX; }
    long[j] = 2 * HALF;
  });
  return { n, path, long, now: { seen, z: new Float32Array(n) }, places: 3 };
}
const moved = (a, b, j) => [(b.path[j * 6 + 2] - a.path[j * 6 + 2]) / PX, (b.path[j * 6 + 3] - a.path[j * 6 + 3]) / PX];
const line = (X0, Y0, X1, Y1, n = 12) => Array.from({ length: n + 1 }, (_, i) => nm(X0 + ((X1 - X0) * i) / n, Y0 + ((Y1 - Y0) * i) / n));
const circle = (CX, CY, R, cw = true) => Array.from({ length: 49 }, (_, i) => {
  const a = ((cw ? 1 : -1) * TAU * i) / 48; // y down: increasing angle is clockwise on screen
  return nm(CX + R * Math.cos(a), CY + R * Math.sin(a));
});
const TAU = Math.PI * 2;
const P = marks(), base = fresh(P);
const run = (strokes, t, P2 = P, shift = 0) => gestureField(P2, HW, HH, strokes)(fresh(P2, shift), t);
const meanDx = (out, pick) => { let s = 0, c = 0; P.forEach((m, j) => { if (pick(m)) { s += moved(base, out, j)[0]; c++; } }); return s / c; };

test('open stroke carries the paint forward along the drawn direction, both ways', () => {
  const onLine = m => m.Y === 356 && m.X > 300 && m.X < 600;
  for (const t of [0.4, 1.3, 7.7]) {
    const r = meanDx(run([{ points: line(200, 358, 760, 358) }], t), onLine);
    const l = meanDx(run([{ points: line(760, 358, 200, 358) }], t), onLine);
    assert.ok(r > 25, `rightward ${r}`);
    assert.ok(l < -25, `leftward ${l}`);
  }
  // softened banks: weaker 36 px off the line, still moving
  const out = run([{ points: line(200, 358, 760, 358) }], 1.3);
  const bank = meanDx(out, m => m.Y === 396 && m.X > 300 && m.X < 600), mid = meanDx(out, m => m.Y === 356 && m.X > 300 && m.X < 600);
  assert.ok(bank > 1 && bank < mid * 0.75, `bank ${bank} vs ${mid}`);
});

test('a curved stroke steers along its curve and turns dabs toward it', () => {
  const pts = Array.from({ length: 25 }, (_, i) => { const a = Math.PI + (Math.PI * i) / 24; return nm(480 + 200 * Math.cos(a), 500 + 200 * Math.sin(a)); });
  const out = run([{ points: pts }], 1.2);
  // the top of the arch (480, 300) runs right; the left foot runs up
  const at = (X, Y) => P.findIndex(m => m.X === X && m.Y === Y);
  let right = 0; for (let X = 444; X <= 516; X += 8) right += moved(base, out, at(X, 300))[0];
  assert.ok(right > 50, `the top runs right ${right}`);
  let up = 0; for (const Y of [436, 444, 452, 460]) up += moved(base, out, at(284, Y))[1];
  assert.ok(up < -10, `left foot rises ${up}`);
  // a horizontal dab on the rising foot is turned along the arch (across its radius); lengths kept (rigid)
  const j = at(284, 452), dx = out.path[j * 6 + 4] - out.path[j * 6], dy = out.path[j * 6 + 5] - out.path[j * 6 + 1];
  const [cx, cy] = pg(480, 500), rx = out.path[j * 6 + 2] - cx, ry = out.path[j * 6 + 3] - cy;
  assert.ok(Math.abs(dx * rx + dy * ry) / (Math.hypot(dx, dy) * Math.hypot(rx, ry)) < 0.5, 'aligned to the current');
  assert.ok(Math.abs(Math.hypot(dx, dy) - 2 * HALF) < 1e-5);
});

test('a loop orbits by its winding, fastest at the heart', () => {
  const top = P.findIndex(m => m.X === 476 && m.Y === 260);
  const cw = run([{ points: circle(476, 356, 110), loop: true }], 0.3);
  const ccw = run([{ points: circle(476, 356, 110, false), loop: true }], 0.3);
  assert.ok(moved(base, cw, top)[0] > 8, `clockwise ${moved(base, cw, top)[0]}`);
  assert.ok(moved(base, ccw, top)[0] < -8, `counter ${moved(base, ccw, top)[0]}`);
  const ang = (out, j) => { const m = P[j], [x, y] = pg(476, 356), a = Math.atan2(m.y - y, m.x - x), b = Math.atan2(out.path[j * 6 + 3] - y, out.path[j * 6 + 2] - x); return Math.abs(Math.atan2(Math.sin(b - a), Math.cos(b - a))); };
  const near = P.findIndex(m => m.X === 476 && m.Y === 340);
  assert.ok(ang(cw, near) > 2 * ang(cw, top), 'galaxy: the centre turns faster');
  // outside the bank nothing moves
  const far = P.findIndex(m => m.X === 476 && m.Y === 180);
  assert.deepEqual(moved(base, cw, far), [0, 0]);
});

test('locality: only a swath moves; house and wood stay; marks moving through are steered', () => {
  const out = run([{ points: line(200, 358, 760, 358) }], 1.3);
  P.forEach((m, j) => { if (Math.abs(m.Y - 358) > 62 || m.X < 130 || m.X > 900) assert.deepEqual(moved(base, out, j), [0, 0]); });
  const P2 = marks((X) => (X < 480 ? { kind: 'mid' } : { kind: 'tree', part: X < 720 ? 'trunk' : 'leaf' }));
  const o2 = gestureField(P2, HW, HH, [{ points: line(200, 358, 860, 358) }])(fresh(P2), 1.3), b2 = fresh(P2);
  let leaf = 0;
  P2.forEach((m, j) => { const [dx, dy] = moved(b2, o2, j); if (m.X < 720) assert.ok(dx === 0 && dy === 0, `still ${m.kind}`); else leaf += Math.abs(dx); });
  assert.ok(leaf > 100, 'leaves are carried');
  // marks resting 60 px above the line but currently on it (a drifting cloud) are steered
  const P3 = marks(), shifted = gestureField(P3, HW, HH, [{ points: line(200, 358, 760, 358) }])(fresh(P3, 60), 1.3), b3 = fresh(P3, 60);
  let s = 0, c = 0; P3.forEach((m, j) => { if (m.Y === 300 && m.X > 300 && m.X < 600) { s += moved(b3, shifted, j)[0]; c++; } });
  assert.ok(s / c > 25);
});

test('latest stroke wins where strokes overlap', () => {
  const onLine = m => m.Y === 356 && m.X > 300 && m.X < 600;
  const out = run([{ points: line(200, 358, 760, 358) }, { points: line(760, 358, 200, 358) }], 1.3);
  assert.ok(meanDx(out, onLine) < -25);
});

test('no pop, no yoyo: continuous where seen, seamless over 60 s, deterministic', () => {
  const S = [{ points: line(200, 358, 760, 358) }, { points: circle(700, 200, 90), loop: true }];
  const f = gestureField(P, HW, HH, S), g = gestureField(P, HW, HH, S);
  const js = P.map((m, j) => j).filter(j => (P[j].Y === 356 && P[j].X > 300 && P[j].X < 600) || Math.hypot(P[j].X - 700, P[j].Y - 200) < 150);
  let prev = f(fresh(P), 0), back = 0;
  for (let i = 1; i <= 360; i++) {
    const t = i / 60, cur = f(fresh(P), t);
    for (const j of js) {
      const d = Math.hypot(cur.path[j * 6 + 2] - prev.path[j * 6 + 2], cur.path[j * 6 + 3] - prev.path[j * 6 + 3]) / PX;
      assert.ok(d * Math.min(cur.now.seen[j], prev.now.seen[j]) < 3, `visible jump ${d} at ${t}`);
      if (P[j].Y === 356 && cur.now.seen[j] > 0.9 && prev.now.seen[j] > 0.9 && cur.path[j * 6 + 2] < prev.path[j * 6 + 2] - 1e-7) back++;
    }
    prev = cur;
  }
  assert.equal(back, 0, 'the current never runs backward');
  for (const t of [0, 3.3, 41.7]) {
    const a = f(fresh(P), t), b = g(fresh(P), t + 60);
    for (let i = 0; i < a.path.length; i++) assert.ok(Math.abs(a.path[i] - b.path[i]) < 1e-5);
    for (let i = 0; i < a.now.seen.length; i++) assert.ok(Math.abs(a.now.seen[i] - b.now.seen[i]) < 1e-5);
    assert.deepEqual(Array.from(f(fresh(P), t).path), Array.from(a.path), 'same inputs, same output');
  }
});

test('input safety and degenerate strokes', () => {
  const bad = [null, undefined, 'x', 5, [null], [{}], [{ points: 'no' }], [{ points: [[NaN, 1], [0.5]] }],
    [{ points: [[0.5, 0.5]] }], [{ points: [[0.5, 0.5], [0.5, 0.5], [0.5, 0.5]] }], [{ points: [[0.5, 0.5], [0.5012, 0.5]] }],
    [{ points: [[0.2, 0.5], [0.8, 0.5]], loop: true }], [{ points: [[0.5, 0.5], [0.501, 0.5], [0.5, 0.501]], loop: true }]];
  for (const s of bad) {
    const out = gestureField(P, HW, HH, s)(fresh(P), 2);
    if (s?.[0]?.loop && s[0].points.length === 2) continue; // a "loop" that is a line falls back to an open stroke
    assert.deepEqual(Array.from(out.path), Array.from(base.path), JSON.stringify(s));
  }
  const f = gestureField(null, NaN, -1, [{ points: line(200, 358, 760, 358) }]);
  assert.equal(f(null, 1), null);
  assert.doesNotThrow(() => f({ path: new Float32Array(12), n: 2 }, NaN));
  // rows past P (glows, leaves) are never touched
  const P1 = P.slice(0, 10), o = fresh(P), before = Array.from(o.path.slice(60));
  gestureField(P1, HW, HH, [{ points: line(0, 0, 960, 720) }])(o, 1);
  assert.deepEqual(Array.from(o.path.slice(60)), before);
});

test('fast on 50k marks and 6 strokes', () => {
  const big = [];
  for (let j = 0; j < 50000; j++) { const X = (j * 37) % 960, Y = (j * 0.0144) % 720; const [x, y] = pg(X, Y); big.push({ x, y, kind: 'clouds' }); }
  const S = [line(50, 100, 900, 150), line(100, 600, 800, 300), line(900, 700, 50, 400), line(480, 0, 480, 720)].map(points => ({ points }));
  S.push({ points: circle(300, 300, 120), loop: true }, { points: circle(700, 500, 80, false), loop: true });
  const f = gestureField(big, HW, HH, S), o = fresh(big);
  f(fresh(big), 0);
  const t0 = performance.now();
  for (let i = 0; i < 10; i++) f(o, i / 60);
  const ms = (performance.now() - t0) / 10;
  assert.ok(ms < 60,`${ms.toFixed(1)} ms per frame`);
});
