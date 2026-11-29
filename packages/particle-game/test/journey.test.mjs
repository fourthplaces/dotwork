// THE JOURNEY, tested alone: no engine, no scene, no screen.   node --test packages/particle-game/test/journey.test.mjs
// It is a pure function, so it can be asked directly whether the rules of a change of scene hold.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const { journey } = require('../../../playground/demos/particle-game/game.js');
const { WINDS_LIST, windsFile } = require('../../../playground/demos/particle-game/winds.js');

let seed = 7; const chance = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const near = (a, b, by, what) => assert.ok(Math.abs(a - b) <= by, `${what}: ${a} is not within ${by} of ${b}`);
// A journey drawn by chance: where from, which way and how fast it was going, where to, and how its place is moving.
const one = wind => { const lines = windsFile.lines(wind), R = new Float32Array(journey.ROOM), speed = chance() < 0.5 ? 0 : 0.05 + chance() * 0.6, turn = chance() * 6.283, place = chance() < 0.5 ? 0 : 0.02 + chance() * 0.3, turn2 = chance() * 6.283;
  const j = { R, lines, x: chance() * 2.4 - 1.2, y: chance() * 1.6 - 0.8, z: chance() - 0.5, hx: Math.cos(turn) * speed, hy: Math.sin(turn) * speed, hz: speed * (chance() - 0.5), speed, tx: chance() * 2.4 - 1.2, ty: chance() * 1.6 - 0.8, tz: chance() - 0.5, vx: Math.cos(turn2) * place, vy: Math.sin(turn2) * place, place, draw: (chance() + chance() - 1) * (wind.chance ?? 1) };
  j.asked = journey.seconds(6, chance(), Math.hypot(j.tx - j.x, j.ty - j.y));
  j.takes = journey.route(R, 0, j.x, j.y, j.z, j.hx, j.hy, j.hz, speed, j.tx, j.ty, lines, wind.apart, wind.hold, j.draw, j.asked);
  j.at = u => [...journey.at(R, 0, journey.along(u, R[13]), j.tx, j.ty, j.tz, new Float64Array(3))];
  // (and where it is at a time, in seconds, when its place is moving: its place is told afresh, wherever it has got to)
  j.when = s => [...journey.at(R, 0, journey.along(Math.min(1, s / j.takes), R[13]), j.tx + j.vx * (s - j.takes), j.ty + j.vy * (s - j.takes), j.tz, new Float64Array(3))];
  return j; };
const each = run => { for (const wind of WINDS_LIST) for (let n = 0; n < 400; n++) run(one(wind), wind); };

test('it begins where the particle is', () => each(j => { const [x, y, z] = j.at(0); near(x, j.x, 1e-5, 'x'); near(y, j.y, 1e-5, 'y'); near(z, j.z, 1e-5, 'z'); }));
test('it ends at its place', () => each(j => { const [x, y, z] = j.at(1); near(x, j.tx, 2e-4, 'x'); near(y, j.ty, 2e-4, 'y'); near(z, j.tz, 1e-5, 'z'); }));
test('it sets out the way it was going, at the speed it had', () => each(j => {
  if (!(j.speed > 0.05)) return; const h = 1e-3, a = j.at(0), b = j.at(h), vx = (b[0] - a[0]) / (h * j.takes), vy = (b[1] - a[1]) / (h * j.takes), v = Math.hypot(vx, vy);
  assert.ok((vx * j.hx + vy * j.hy) / (v * j.speed) > 0.98, 'it sets out another way than it was going');
  near(v, j.speed, j.speed * 0.08 + 0.01, 'its speed as it sets out'); }));
test('one that was still sets out from rest', () => each(j => { if (j.speed) return; const b = j.at(1e-3), a = j.at(0); near(Math.hypot(b[0] - a[0], b[1] - a[1]) / (1e-3 * j.takes), 0, 0.02, 'its speed as it sets out'); }));
test('it comes to rest at its place', () => each(j => { const h = 1e-3, a = j.at(1 - h), b = j.at(1); near(Math.hypot(b[0] - a[0], b[1] - a[1]) / (h * j.takes), 0, 0.02, 'its speed as it arrives'); }));
// IN DEPTH TOO (Astra, reviewing, 22 November: across the page a journey began and ended gently, but in depth it went at
// one even speed from first to last, and so began and ended at a stroke).
test('in depth it sets out as it was going, or from rest, and comes to rest at its place', () => each(j => {
  const h = 1e-3, a = j.at(0), b = j.at(h), c = j.at(1 - h), d = j.at(1);
  near((b[2] - a[2]) / (h * j.takes), j.speed > 0.05 ? j.hz : 0, 0.08 * Math.abs(j.hz) + 0.02, 'its speed in depth as it sets out');
  near((d[2] - c[2]) / (h * j.takes), 0, 0.02, 'its speed in depth as it arrives'); }));
// (Astra, reviewing, 21 November: the route used to end with a step the way its place was going, as well as its end
//  moving with its place. Toward a place going at 0.2 a particle arrived at 0.4. The test then held its place still while
//  telling the route how fast it was going, and so could not see it.)
test('beside a place that moves, it arrives going as its place goes: not faster', () => each(j => {
  if (!(j.place > 0.05)) return; const h = 1e-3 * j.takes, a = j.when(j.takes - h), b = j.when(j.takes), vx = (b[0] - a[0]) / h, vy = (b[1] - a[1]) / h;
  near(vx, j.vx, 0.03 * j.place + 0.005, 'how fast it arrives, across'); near(vy, j.vy, 0.03 * j.place + 0.005, 'how fast it arrives, up and down'); }));
test('it never doubles back, when its place is ahead of it', () => each(j => {
  const far = Math.hypot(j.tx - j.x, j.ty - j.y) / 7, ahead = ((j.tx - j.x) * j.hx + (j.ty - j.y) * j.hy) / (j.speed || 1); if (!(j.speed > 0.05) || j.place || ahead <= far) return;
  let last = -Infinity; for (let u = 0; u <= 1.0001; u += 0.01) { const [x, y] = j.at(Math.min(1, u)), on = ((x - j.x) * j.hx + (y - j.y) * j.hy) / j.speed; assert.ok(on >= last - 1e-4, `at ${u.toFixed(2)} it has gone back, from ${last} to ${on}`); last = on; } }));
test('the wind never draws it aside by more than two fifths of the way', () => each(j => {
  const whole = Math.max(0.035, Math.hypot(j.tx - j.x, j.ty - j.y)), ux = (j.tx - j.x) / whole, uy = (j.ty - j.y) / whole; if (j.speed || j.place) return;
  for (let u = 0; u <= 1; u += 0.02) { const [x, y] = j.at(u); assert.ok(Math.abs(-(x - j.x) * uy + (y - j.y) * ux) <= whole * 0.4 + 1e-4, 'drawn too far aside'); } }));
test('it is never slower than asked, and sets out at no more than twice the even pace', () => each(j => { assert.ok(j.takes <= j.asked + 1e-6); assert.ok(j.R[13] <= 2 && j.R[13] >= 0); }));
test('the same things in give the same thing out', () => each((j, wind) => {
  const R = new Float32Array(journey.ROOM); assert.equal(journey.route(R, 0, j.x, j.y, j.z, j.hx, j.hy, j.hz, j.speed, j.tx, j.ty, j.lines, wind.apart, wind.hold, j.draw, j.asked), j.takes); assert.deepEqual([...R], [...j.R]); }));
// (How much of it is seen on its way is no longer the journey's to say: being seen is one thing, the game's. See
//  "seenToward" in game.js and the tests of leaving in entities.test.mjs.)
