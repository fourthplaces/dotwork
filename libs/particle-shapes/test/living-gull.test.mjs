// The painted gull's skeleton (examples/living-painting/gull.js). Synthetic outlines only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { gull, BODY, WING, FAR_WING } from '../examples/living-painting/gull.js';

const config = {
  body: [[453, 312], [560, 262], [690, 228], [763, 215], [846, 263], [760, 285], [660, 320], [540, 325]],
  wing: [[572, 280], [545, 215], [480, 110], [359, 18], [470, 45], [545, 110], [620, 170], [690, 228], [630, 262]],
  shoulder: [620, 265], elbow: [586, 184], wrist: [545, 120], tip: [359, 18],
};
const at = (rig, part, [x, y]) => rig.pose(part, x, y, { x: 0, y: 0, turn: 0 });
const dist = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
const TIMES = Array.from({ length: 1800 }, (_, i) => i / 60);

test('roles: the wing wins over the body, elsewhere is nothing', () => {
  const rig = gull(config);
  assert.equal(rig.role(540, 115), WING);
  assert.equal(rig.role(640, 250), WING);
  assert.equal(rig.role(763, 234), BODY);
  assert.equal(rig.role(100, 600), 0);
});

test('at rest the wing is as painted and the far wing hides behind it', () => {
  const rig = gull(config);
  rig.begin(0, 0);
  for (const p of [...config.wing, config.elbow, config.wrist]) {
    const a = at(rig, WING, p), b = at(rig, FAR_WING, p);
    assert.ok(dist(a, b) < 1e-9);
    assert.ok(Math.abs(a.turn) < 0.05);
  }
});

test('slow strokes: the tip goes down and out, the chain bends, the far wing separates', () => {
  const rig = gull(config);
  let low = -Infinity, high = Infinity, left = Infinity, apart = 0, bend = 0;
  for (const t of TIMES) {
    rig.begin(t, 0);
    const s = at(rig, WING, config.shoulder), e = at(rig, WING, config.elbow);
    const w = at(rig, WING, config.wrist), tip = at(rig, WING, config.tip);
    low = Math.max(low, tip.y - s.y); high = Math.min(high, tip.y - s.y); left = Math.min(left, tip.x);
    apart = Math.max(apart, at(rig, FAR_WING, config.tip).x - tip.x);
    const angle = Math.atan2(w.y - e.y, w.x - e.x) - Math.atan2(e.y - s.y, e.x - s.x);
    bend = Math.max(bend, Math.abs(Math.atan2(Math.sin(angle), Math.cos(angle)) + 9.8 * Math.PI / 180));
    for (const p of [s, e, w, tip]) assert.ok(p.x > 0 && p.x < 960 && p.y > 0 && p.y < 720, `in frame ${p.x},${p.y}`);
  }
  assert.ok(high < -200, `raised ${high}`);
  assert.ok(low > 0 && low < 80, `bottom of stroke ${low}`);
  assert.ok(left < 250, `reaches out ${left}`);
  assert.ok(apart > 50, `far wing shows ${apart}`);
  assert.ok(bend > 0.07, `elbow works ${bend}`);
});

test('two beats, then a long glide', () => {
  const rig = gull(config);
  const turn = t => { rig.begin(t, 0); return at(rig, WING, config.tip).turn; };
  const beating = TIMES.filter(t => t < 8.6).map(turn);
  let strokes = 0;
  for (let i = 1; i < beating.length; i++) if (beating[i - 1] > -0.4 && beating[i] <= -0.4) strokes++;
  assert.equal(strokes, 2);
  for (let t = 6.4; t < 8.6; t += 0.1) assert.ok(Math.abs(turn(t)) < 0.05, `gliding at ${t}`);
});

test('the root stays on the body, the head stays rigid, the tail gives', () => {
  const rig = gull(config);
  const eye = [763, 234], beak = [846, 263];
  let flex = 0;
  for (const t of TIMES) {
    rig.begin(t, Math.sin(t));
    for (const p of [config.shoulder, [572, 280], [640, 262]]) {
      assert.ok(dist(at(rig, WING, p), at(rig, BODY, p)) < 2, `attached at ${p}`);
      assert.ok(dist(at(rig, FAR_WING, p), at(rig, BODY, p)) < 4);
    }
    const a = at(rig, BODY, eye), b = at(rig, BODY, beak);
    assert.ok(Math.abs(dist(a, b) - Math.hypot(83, 29) * 0.94) < 1e-9);
    assert.equal(a.turn, b.turn);
    flex = Math.max(flex, Math.abs(at(rig, BODY, [453, 312]).turn - a.turn));
  }
  assert.ok(flex > 0.04);
});

test('no jumps and no folding through itself', () => {
  const rig = gull(config);
  const points = [];
  for (let x = 360; x <= 690; x += 6) for (let y = 20; y <= 280; y += 6) if (rig.role(x, y) === WING) points.push([x, y]);
  let prev = null, jump = 0, flipped = Infinity;
  for (const t of TIMES) {
    rig.begin(t, 0);
    const now = [];
    for (const part of [WING, FAR_WING]) for (const [x, y] of points) {
      const p = at(rig, part, [x, y]), r = at(rig, part, [x + 1, y]), d = at(rig, part, [x, y + 1]);
      now.push(p);
      flipped = Math.min(flipped, (r.x - p.x) * (d.y - p.y) - (r.y - p.y) * (d.x - p.x));
    }
    if (prev) for (let i = 0; i < now.length; i++) jump = Math.max(jump, dist(now[i], prev[i]));
    prev = now;
  }
  assert.ok(flipped > 0.1, `local area ${flipped}`);
  assert.ok(jump < 12, `per frame ${jump}px`);
});

test('any time, any order, same pose, written into the caller\'s object', () => {
  const a = gull(config), b = gull(config), out = { x: 0, y: 0, turn: 0 };
  for (const t of [1234.5, -3, 2.1, 0]) {
    a.begin(t, 0.4);
    b.begin(99, -1); b.begin(t, 0.4);
    assert.equal(a.pose(WING, 420, 60, out), out);
    assert.deepEqual({ ...out }, at(b, WING, [420, 60]));
    assert.ok(Number.isFinite(out.x + out.y + out.turn));
  }
});
