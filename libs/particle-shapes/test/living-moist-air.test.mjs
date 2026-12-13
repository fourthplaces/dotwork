import test from "node:test";
import assert from "node:assert/strict";
import { moistAir, saturationAdjustment, saturationMixing } from "../examples/living-painting/moist-air.js";
import { CLOUD, PERIOD } from "../examples/living-painting/picture-clouds.js";
import { cloudMotion } from "../examples/living-painting/cloud-motion.js";

const DT = 1 / 24;

/** two dense cloud banks, one of them across the period's seam */
function bank() {
  const x = [], y = [];
  for (const [left, top] of [[200, 120], [940, 160]])
    for (let u = 0; u < 180; u += 4) for (let v = 0; v < 90; v += 4) x.push(left + u), y.push(top + v);
  return { roles: new Uint8Array(x.length).fill(CLOUD), x: Float32Array.from(x), y: Float32Array.from(y), count: x.length };
}
const clear = () => moistAir({ roles: new Uint8Array(0), x: new Float32Array(0), y: new Float32Array(0), count: 0 });
const run = (air, steps) => {
  for (let n = 0; n < steps; n++) air.step(DT, n * DT * 8, null, null, 1, n * DT);
};
const read = (air, x, y) => air.sample(x, y, {});

test("phase change goes both ways, conserving water and latent heat", () => {
  const p = 9e4, T = 283, qs = saturationMixing(T, p), L = 2.5e6 / 1004;
  for (const [qv, ql] of [[qs * 1.2, 0], [qs * 0.8, 0.001], [qs * 0.5, 0.0002]]) {
    const a = saturationAdjustment(T, qv, ql, p);
    assert.ok(Math.abs(a.qv + a.ql - qv - ql) < 1e-12);
    assert.ok(Math.abs(a.T + L * a.qv - (T + L * qv)) < 1e-9);
    assert.ok(a.ql >= 0);
    if (qv > qs) assert.ok(a.ql > ql && a.T > T);
    else assert.ok(a.ql < ql && a.T < T);
    if (a.ql > 1e-9) assert.ok(Math.abs(a.qv / saturationMixing(a.T, p) - 1) < 1e-4);
  }
});

test("a warm bubble rises and the air around it sinks", () => {
  const air = clear(), { nx, T } = air.state;
  for (let j = 26; j < 34; j++) for (let i = 46; i < 54; i++) T[j * nx + i] = 2;
  run(air, 72);
  assert.ok(read(air, 500, 300).vy < -1, "upward is negative y");
  assert.ok(read(air, 650, 300).vy > 0, "compensating downdraft");
});

test("clear still air stays still and clear", () => {
  const air = clear();
  run(air, 240);
  for (const [x, y] of [[0, 20], [333, 200], [1000, 400]]) {
    const s = read(air, x, y);
    assert.ok(Math.abs(s.vx) < 1e-6 && Math.abs(s.vy) < 1e-6);
    assert.equal(s.liquid, 0);
    assert.equal(s.initial, 0);
  }
});

test("drawn wind moves the air where it is drawn", () => {
  const air = clear(), wind = { vx: 12, vy: 0, strength: 1 }, none = { vx: 0, vy: 0, strength: 0 };
  for (let n = 0; n < 48; n++) air.step(DT, 0, (x, y) => (Math.hypot(x - 500, y - 240) < 60 ? wind : none), null, 1, n * DT);
  assert.ok(read(air, 500, 240).vx > 2);
});

test("drawn wind does not depend on the gust control", () => {
  const wind = { vx: 12, vy: 0, strength: 1 };
  const drawn = gain => {
    const air = clear();
    for (let n = 0; n < 48; n++) air.step(DT, 0, (x, y) => (Math.hypot(x - 500, y - 240) < 60 ? wind : null), null, gain, n * DT);
    return read(air, 500, 240);
  };
  assert.ok(drawn(0).vx > 2);
  assert.deepEqual(drawn(0), drawn(1));
});

test("heat scales the warmth and pace the shown velocity, both clamped", () => {
  const warmth = config => Array.from(moistAir({ ...bank(), config }).state.T);
  const usual = warmth({});
  assert.ok(usual.some(a => a !== 0));
  assert.deepEqual(warmth({ heat: 1, pace: 12 }), usual);
  assert.ok(warmth({ heat: 0 }).every(a => a === 0));
  assert.deepEqual(warmth({ heat: 9 }), warmth({ heat: 2 }));
  assert.ok(warmth({ heat: 2 }).every((a, c) => Math.abs(a - 2 * usual[c]) < 1e-6));

  for (const [pace, shown] of [[undefined, 2.4], [1, 1.2], [99, 4.4]]) {
    const air = moistAir({ ...bank(), config: { pace } });
    air.state.u.fill(1);
    assert.ok(Math.abs(read(air, 500, 100).vx - shown) < 1e-6);
  }
});

test("only a tenuous edge dab thins further when its water is all but gone", () => {
  const painted = [0.2, 0.6, 1.5];
  let dry = false;
  const air = {
    reset() {},
    step() {},
    sample(x, y, out) {
      out.vx = out.vy = 0;
      out.initial = painted[x];
      out.liquid = dry ? 0 : painted[x];
      return out;
    },
  };
  const motion = cloudMotion({
    roles: new Uint8Array(3).fill(CLOUD),
    x: Float32Array.of(0, 1, 2),
    y: new Float32Array(3),
    count: 3,
    config: { air },
  });
  const opacity = () => painted.map((_, i) => motion.pose(i, {}).opacity);
  motion.begin(0, 0, null, 1, null);
  assert.deepEqual(opacity(), [1, 1, 1]);
  dry = true;
  motion.begin(10, 0, null, 1, null);
  const [edge, middle, core] = opacity();
  assert.ok(edge < 0.5 && edge > 0.3, `edge ${edge}`);
  assert.ok(middle > 0.79 && core > 0.8, `middle ${middle}, core ${core}`);
});

test("the cloud convects unevenly, stays bounded for minutes and resets exactly", () => {
  const air = moistAir(bank()), seam = read(air, 1000, 200);
  assert.ok(seam.initial > 0.5);
  assert.ok(Math.abs(read(air, 1000 - PERIOD, 200).initial - seam.initial) < 1e-6);
  run(air, 240);
  const early = read(air, 290, 160);
  let up = 0, down = 0, changed = 0;
  for (let x = 200; x < 380; x += 10)
    for (let y = 100; y < 230; y += 10) {
      const s = read(air, x, y);
      up = Math.min(up, s.vy);
      down = Math.max(down, s.vy);
      changed = Math.max(changed, Math.abs(s.liquid - s.initial));
    }
  assert.ok(up < -1.5 && down > 0.3, `updraft ${up}, downdraft ${down}`);
  assert.ok(changed > 0.1, `liquid changed by ${changed}`);

  run(air, 3600);
  const { u, v, T, qv, ql } = air.state;
  for (const f of [u, v, T, qv, ql]) assert.ok(f.every(Number.isFinite));
  assert.ok(u.every(a => Math.abs(a) <= 6) && v.every(a => Math.abs(a) <= 6));
  assert.ok(T.every(a => Math.abs(a) <= 4) && ql.every(a => a >= 0 && a <= 0.00401));
  const kept = read(air, 290, 160);
  assert.ok(kept.liquid > 0.2, `dense cloud kept ${kept.liquid}`);
  assert.ok(read(air, 650, 180).liquid < 0.3, "clear sky does not fill up");

  air.reset();
  run(air, 240);
  assert.deepEqual(read(air, 290, 160), early);
});
