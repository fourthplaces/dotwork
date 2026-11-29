// AN ENTITY THAT IS ALIVE KEEPS ITS PAINT.   node --test packages/particle-game/test/entities.test.mjs
// See part 9, "Entities", in docs/engine.md. These were written before the engine could do it, and failed.
//   An entity has a frame, which the engine holds. Paint that is in an entity lives in the entity's frame. Moving an entity
//   lets go of nothing, and nothing jumps.
// One entity, one picture, a fixed amount of paint: the first step, and no more than that.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..'), pg = path.join(root, 'playground/demos/particle-game');
const box = { console, Math, module: undefined }; box.window = box; vm.createContext(box);
vm.runInContext([path.join(pg, 'game.js'), path.join(pg, 'winds.js')].map(f => fs.readFileSync(f, 'utf8').replace(/^'use strict';/, '')).join('\n;\n') + '\n;window.__ = { createGame, WINDS, windsFile };', box);
const { createGame, WINDS, windsFile } = box.__, ribbons = windsFile.settings(WINDS.ribbons);

// A plain entity: a flat patch, said INSIDE the entity (it is one wide and six tenths high, about its own middle).
const patch = { id: 'hull', entity: 'boat', form: 'a', of: 'paint', whole: true, space: 0.02, spot: R => [R(), R()], at: s => [s[0] - 0.5, (s[1] - 0.5) * 0.6, 0] };
const scene = (at, size, takes) => ({ entities: { boat: { at, size, takes } }, shapes: [patch] });
const HERE = [[-0.6, -0.2, 0], 0.3], THERE = [[0.6, 0.3, -0.4], 0.6];
const make = () => createGame({ paint: { color: '#ffffff' } }, { budget: 4000, nearby: 0.08, sight: 0, path: 6, pathFade: 0.85, pickAtOnce: 1500 });
const play = (game, steps, each) => { for (let i = 0; i < steps; i++) { game.step(1 / 60); if (each) each(i); } };
const settled = () => { const g = make(); g.show(scene(...HERE)); play(g, 400); return g; };
// The paint that is in the entity: each particle, with the place it holds.
const paint = g => { const St = g.state, out = []; for (let w = 0; w < St.count; w++) { const p = St.places.PICKW[w]; if (p >= 0) out.push([p, w]); } return out; };
const frame = g => g.state.entities && g.state.entities.boat;
// How it stands: its middle, how wide it is spread, and how far its paint is from the places it holds.
const standing = g => { const P = g.state.particles, W = g.state.places, mine = paint(g); let x = 0, y = 0, off = 0, most = 0;
  for (const [p, w] of mine) { x += P.X[p]; y += P.Y[p]; const d = Math.hypot(P.X[p] - W.WX[w], P.Y[p] - W.WY[w], P.Z[p] - W.WZ[w]); off += d; most = Math.max(most, d); }
  x /= mine.length; y /= mine.length; let wide = 0; for (const [p] of mine) wide += Math.hypot(P.X[p] - x, P.Y[p] - y);
  return { n: mine.length, x, y, wide: wide / mine.length, off: off / mine.length, most }; };

test('the engine holds where an entity is, and takes it where the scene says', () => { const g = settled();
  assert.ok(frame(g), 'the engine has no record of the entity');
  const was = standing(g); assert.ok(Math.abs(was.x - HERE[0][0]) < 0.02 && Math.abs(was.y - HERE[0][1]) < 0.02, `it does not stand where the scene said: its middle is at ${was.x.toFixed(3)}, ${was.y.toFixed(3)}`);
  g.show(scene(...THERE, 2), ribbons); play(g, 150);
  const now = standing(g); assert.ok(Math.abs(now.x - THERE[0][0]) < 0.02 && Math.abs(now.y - THERE[0][1]) < 0.02, `two and a half seconds on it is not where the scene said: its middle is at ${now.x.toFixed(3)}, ${now.y.toFixed(3)}`);
  assert.ok(Math.abs(frame(g).size - THERE[1]) < 1e-6, 'it is not the size the scene said'); });

test('an entity that moves holds together the whole way', () => { const g = settled(), was = standing(g);
  assert.ok(was.n > 300, 'too little paint for the test to show anything: ' + was.n);
  g.show(scene(...THERE, 2), ribbons); let worst = 0, far = 0, thin = Infinity, wide = 0;
  play(g, 240, () => { const s = standing(g), size = frame(g).size; worst = Math.max(worst, s.off / size); far = Math.max(far, s.most / size); thin = Math.min(thin, s.wide / size); wide = Math.max(wide, s.wide / size); });
  assert.ok(far < 1, `some of its paint was ${far.toFixed(2)} of its own size away from its place`);
  assert.ok(worst < 0.1, `its paint was, on the whole, ${worst.toFixed(3)} of its own size away from its places`);
  // (and it is still spread as itself: not shrunk to a dot, not blown wide)
  const meant = was.wide / HERE[1]; assert.ok(thin > 0.8 * meant && wide < 1.25 * meant, `it did not keep its spread: between ${thin.toFixed(3)} and ${wide.toFixed(3)} of its size, where ${meant.toFixed(3)} is itself`); });

test('moving lets go of nothing: the same paint, each in the place it held', () => { const g = settled(), before = paint(g);
  g.show(scene(...THERE, 2), ribbons); play(g, 240); const after = new Map(paint(g));
  assert.equal(after.size, before.length, 'it has another amount of paint');
  for (const [p, w] of before) assert.equal(after.get(p), w, `particle ${p} held place ${w} and now holds ${after.get(p)}`);
  assert.equal(new Set(after.values()).size, after.size, 'two particles hold one place');
  const P = g.state.particles; for (const [p] of before) assert.ok(!(P.LONG[p] > 0) && P.SHOWN[p] >= 1, `particle ${p} was sent on a journey, or let go`); });

test('nothing jumps: not when it sets out, and not when it is sent elsewhere part-way', () => { const g = settled(), P = g.state.particles, mine = paint(g).map(([p]) => p);
  let fx = frame(g).x, fy = frame(g).y, fs = frame(g).size; const px = mine.map(p => P.X[p]), py = mine.map(p => P.Y[p]); let most = 0, carried = 0;
  const each = () => { const f = frame(g), k = f.size / fs;
    for (let i = 0; i < mine.length; i++) { const p = mine[i], wasX = f.x + k * (px[i] - fx), wasY = f.y + k * (py[i] - fy);      // where the entity alone would have taken it
      most = Math.max(most, Math.hypot(P.X[p] - wasX, P.Y[p] - wasY)); px[i] = P.X[p]; py[i] = P.Y[p]; }
    carried = Math.max(carried, Math.hypot(f.x - fx, f.y - fy)); fx = f.x; fy = f.y; fs = f.size; };
  g.show(scene(...THERE, 2), ribbons); play(g, 45, each);
  g.show(scene([0.2, -0.5, 0.3], 0.2, 1.5), ribbons); play(g, 160, each);      // a tap part-way: somewhere else, and smaller
  assert.ok(carried < 0.03, `the entity itself leapt ${carried.toFixed(3)} in one step`);
  assert.ok(most < 0.01, `apart from what the entity carried it, a particle moved ${most.toFixed(4)} in one step`); });

test('moving changes nothing inside: taken back into the entity, its paint does as it does standing still', () => {
  const still = settled(), moved = settled(), where = [[0.5, 0.4, 0], HERE[1]];      // (moved, not grown: how far paint roams is said on the page, and does not grow with the entity)
  still.show(scene(...HERE, 2), ribbons); moved.show(scene(...where, 2), ribbons);
  const A = still.state.particles, B = moved.state.particles, mine = paint(still).map(([p]) => p); let most = 0;
  for (let i = 0; i < 200; i++) { still.step(1 / 60); moved.step(1 / 60); const a = frame(still), b = frame(moved);
    for (const p of mine) most = Math.max(most, Math.hypot((A.X[p] - a.x) - (B.X[p] - b.x), (A.Y[p] - a.y) - (B.Y[p] - b.y))); }
  assert.ok(most < 2e-3, `inside the entity, a particle was ${most.toFixed(5)} from where it is when the entity stands still`); });

test('a moment saved in the middle of a move, put into a fresh game, goes on the same', () => {
  const one = settled(); one.show(scene(...THERE, 2), ribbons); play(one, 50); const saved = one.save();
  const two = make(); two.show(scene(...THERE, 2), ribbons); two.load(saved);
  play(one, 200); play(two, 200);
  assert.deepEqual({ ...frame(two) }, { ...frame(one) }, 'the entity is not in the same place in both');
  for (const k of ['X', 'Y', 'Z', 'VX', 'VY', 'VZ', 'WELL']) assert.deepEqual(two.state.particles[k], one.state.particles[k], `the particles' ${k}`);
  for (const k of ['WX', 'WY', 'WZ']) assert.deepEqual(two.state.places[k], one.state.places[k], `the places' ${k}`); });

test('a shape that is part of no entity is as it was: on the page, where it says', () => { const g = make();
  g.show({ shapes: [{ ...patch, entity: undefined, at: s => [0.3 + (s[0] - 0.5) * 0.2, 0.1 + (s[1] - 0.5) * 0.1, 0] }] }); play(g, 300);
  const s = standing(g); assert.ok(Math.abs(s.x - 0.3) < 0.02 && Math.abs(s.y - 0.1) < 0.02, `it stands at ${s.x.toFixed(3)}, ${s.y.toFixed(3)}`); });

// AN ENTITY THAT BECOMES ANOTHER PICTURE OF ITSELF, while it moves. The second picture is tall and narrow, and has less
// paint: so some is kept, each going to a spot near its own inside the entity, and some is let go.
const tall = { ...patch, form: 'b', space: 0.008, at: s => [(s[0] - 0.5) * 0.3, (s[1] - 0.5) * 0.9, 0] };
const as = (shape, at, size, takes) => ({ entities: { boat: { at, size, takes } }, shapes: [shape] });
test('an entity that becomes another picture while it moves keeps what it has room for, and none of that takes the wind', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show(as(tall, ...THERE, 2), ribbons); const kept = paint(g).map(([p]) => p), spots = g.state.count, was = new Set(before);
  assert.ok(spots < before.length, 'the second picture was meant to have less paint');
  assert.equal(kept.length, spots, `it has ${spots} spots and kept ${kept.length} of its ${before.length} particles`);
  for (const p of kept) assert.ok(was.has(p), `particle ${p} is in it, and was not before`);
  let far = 0, wind = 0, leap = 0; const px = kept.map(p => P.X[p]), py = kept.map(p => P.Y[p]); let fx = frame(g).x, fy = frame(g).y, fs = frame(g).size;
  play(g, 300, () => { const f = frame(g), k = f.size / fs;
    for (let i = 0; i < kept.length; i++) { const p = kept[i]; if (P.LONG[p] > 0) wind++; far = Math.max(far, Math.hypot(P.X[p] - f.x, P.Y[p] - f.y) / f.size);
      leap = Math.max(leap, Math.hypot(P.X[p] - (f.x + k * (px[i] - fx)), P.Y[p] - (f.y + k * (py[i] - fy)))); px[i] = P.X[p]; py[i] = P.Y[p]; }
    fx = f.x; fy = f.y; fs = f.size; });
  assert.equal(wind, 0, 'paint that stayed in it was sent on a journey');
  assert.ok(far < 0.75, `paint that stayed in it was ${far.toFixed(2)} of its size from its middle`);
  assert.ok(leap < 0.02, `inside the entity, a particle moved ${leap.toFixed(4)} in one step`);
  const s = standing(g); assert.ok(s.off / frame(g).size < 0.1, `five seconds on, its paint is ${(s.off / frame(g).size).toFixed(3)} of its size from its places`); });
test('what is let go when a picture has less room is from all over it, not from one part', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p), f = frame(g);
  const where = new Map(before.map(p => [p, [(P.X[p] - f.x) / f.size, (P.Y[p] - f.y) / f.size]]));
  g.show(as(tall, ...HERE, 2), ribbons); const kept = new Set(paint(g).map(([p]) => p)), gone = before.filter(p => !kept.has(p));
  // (The tall picture is narrow: what was at the wide picture's two ends has farthest to go. But every tenth of its
  //  width must still give some up, and none all of it.)
  const tenths = Array.from({ length: 10 }, () => [0, 0]); for (const p of before) { const t = tenths[Math.max(0, Math.min(9, Math.floor((where.get(p)[0] + 0.5) * 10)))]; t[0]++; if (!kept.has(p)) t[1]++; }
  assert.ok(gone.length > 100, 'too little was let go for the test to show anything');
  tenths.forEach(([all, let_go], n) => assert.ok(let_go > 0.2 * all && let_go < 0.95 * all, `tenth ${n + 1} of its width gave up ${let_go} of its ${all}`)); });
test('an entity that becomes a picture with more room keeps all it has', () => { const g = make(); g.show(as(tall, ...HERE)); play(g, 400); const before = paint(g).map(([p]) => p);
  g.show(as(patch, ...THERE, 2), ribbons); const P = g.state.particles, now = new Set(paint(g).map(([p]) => p));
  for (const p of before) assert.ok(now.has(p) && !(P.LONG[p] > 0), `particle ${p} was let go, or sent on a journey`); });

test('paint an entity no longer needs drifts apart, and does not stand as the picture it was', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show(as(tall, ...HERE, 2), ribbons); const kept = new Set(paint(g).map(([p]) => p)), gone = before.filter(p => !kept.has(p)), at = gone.map(p => [P.X[p], P.Y[p]]);
  play(g, 60); let moved = 0, seen = 0; gone.forEach((p, i) => { if (P.SHOWN[p] > 0 && P.WELL[p] < 0) { seen++; moved += Math.hypot(P.X[p] - at[i][0], P.Y[p] - at[i][1]); } });
  assert.ok(seen > 50, 'too little of it is still loose and seen a second on for the test to show anything: ' + seen);
  assert.ok(moved / seen > 0.1 * HERE[1], `a second on, what was let go has moved ${(moved / seen / HERE[1]).toFixed(3)} of the entity's size from where it stood`); });

// LEAVING AN ENTITY, paint keeps the entity's motion: it does not stop dead where it was let go.
test('paint let go by an entity that is moving goes on with it at first', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show(scene(...THERE, 2), ribbons); play(g, 60);      // half way, and at her fastest
  const f0 = { ...frame(g) }; g.step(1 / 60); const f1 = frame(g), vx = (f1.x - f0.x) * 60, vy = (f1.y - f0.y) * 60;
  g.show(as(tall, ...THERE, 2), ribbons); const kept = new Set(paint(g).map(([p]) => p)), gone = before.filter(p => !kept.has(p));
  assert.ok(gone.length > 100 && Math.hypot(vx, vy) > 0.3, 'the test shows nothing: too little let go, or the entity hardly moving');
  let mx = 0, my = 0; for (const p of gone) { mx += P.VX[p]; my += P.VY[p]; } mx /= gone.length; my /= gone.length;
  assert.ok(Math.hypot(mx - vx, my - vy) < 0.25 * Math.hypot(vx, vy), `the entity was going ${vx.toFixed(2)}, ${vy.toFixed(2)}; what it let go was going ${mx.toFixed(2)}, ${my.toFixed(2)}`); });
// PAINT NOBODY HAS A PLACE FOR DRIFTS APART, whoever let it go: here, an entity that ends, with nothing after it.
test('the paint of an entity that ends, with no place to go, drifts apart too', () => { const g = settled(), P = g.state.particles, mine = paint(g).map(([p]) => p), at = mine.map(p => [P.X[p], P.Y[p]]);
  g.show({ shapes: [] }, ribbons); play(g, 60); let moved = 0, seen = 0; mine.forEach((p, i) => { if (P.SHOWN[p] > 0) { seen++; moved += Math.hypot(P.X[p] - at[i][0], P.Y[p] - at[i][1]); } });
  assert.ok(seen > 50, 'too little of it is still seen a second on: ' + seen);
  assert.ok(moved / seen > 0.1 * HERE[1], `a second on, it has moved ${(moved / seen / HERE[1]).toFixed(3)} of the entity's size from where it stood`); });

// A HAND-OVER. A shape given the id of something else altogether takes that one's paint, and is still itself: the paint
// changes entity, and journeys there by the wind. (A mountain's paint becomes a wave. Craig, 22 November, when for an
// hour it did not: "The mountains are chunking ... the mountain is not a wave entity.")
test('paint handed over from one entity to another journeys there by the wind; paint that stays in its entity does not', () => {
  const mountain = { ...patch, id: 'far', entity: 'mountain' }, wave = { ...tall, id: 'far', entity: 'wave', space: 0.02 };
  const g = make(); g.show({ entities: { mountain: { at: [-0.6, -0.4, 0], size: 0.5 } }, shapes: [mountain] }); play(g, 400);
  const P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show({ entities: { wave: { at: [0.5, 0.5, 0], size: 0.5 } }, shapes: [wave] }, ribbons); const after = new Set(paint(g).map(([p]) => p));
  let kept = 0, wind = 0; for (const p of before) if (after.has(p)) { kept++; if (P.LONG[p] > 0) wind++; }
  assert.ok(kept > 0.9 * before.length, `the wave took ${kept} of the mountain's ${before.length} particles`);
  assert.ok(wind > 0.95 * kept, `${wind} of the ${kept} handed over were sent by the wind`);
  assert.ok(!g.state.entities.mountain && g.state.entities.wave, 'the mountain is still there, or the wave is not');
  play(g, 600); const s = standing(g); assert.ok(Math.abs(s.x - 0.5) < 0.03 && Math.abs(s.y - 0.5) < 0.03, `ten seconds on, the wave's paint is at ${s.x.toFixed(2)}, ${s.y.toFixed(2)}`); });

// AN ENTITY SETS OUT AND ARRIVES GENTLY, and sent elsewhere part-way it goes on from the speed it has.
// Craig, 22 November: "the transition for the entities from one place to the other is a little bit jerky. Like the
// seagull, it's like a linear transition." (Her arc began and ended at full speed; and a move cut short stopped dead
// and began again from rest.)
test('an entity\'s speed never changes at a stroke: setting out, arriving, on an arc, or sent elsewhere part-way', () => { const g = settled();
  const bird = (at, size, takes) => ({ entities: { boat: { at, size, takes, arc: true } }, shapes: [patch] });
  let fx = frame(g).x, fy = frame(g).y, vx = 0, vy = 0, worst = 0, when = '';
  const each = label => () => { const f = frame(g), nx = (f.x - fx) * 60, ny = (f.y - fy) * 60, change = Math.hypot(nx - vx, ny - vy); if (change > worst) { worst = change; when = label; } vx = nx; vy = ny; fx = f.x; fy = f.y; };
  g.show(bird(...THERE, 2), ribbons); play(g, 50, each('setting out'));
  g.show(bird([0.2, -0.5, 0.3], 0.2, 1.5), ribbons); play(g, 30, each('sent elsewhere part-way')); play(g, 200, each('arriving'));
  assert.ok(worst < 0.08, `its speed changed by ${worst.toFixed(3)} in one step, ${when}`); });

// FOUND BY ASTRA, reviewing, 22 November: paint already being taken back was pushed again at every round of the books,
// so it wandered about the page as it faded. It is pushed once.
test('paint the ether is taking back is set drifting once, and only slows after that', () => { const g = settled(), P = g.state.particles, mine = paint(g).map(([p]) => p);
  g.show({ shapes: [] }, ribbons); play(g, 20); const was = mine.map(p => Math.hypot(P.VX[p], P.VY[p], P.VZ[p])); let faster = 0, seen = 0;
  play(g, 60); mine.forEach((p, i) => { if (P.SHOWN[p] > 0) { seen++; if (Math.hypot(P.VX[p], P.VY[p], P.VZ[p]) > was[i] + 1e-6) faster++; } });
  assert.ok(seen > 50, 'too little of it is still seen: ' + seen); assert.equal(faster, 0, `${faster} of ${seen} were going faster a second later`); });

// ---------------------------------------------------------------------------------------------------------------
// FOUND BY ASTRA, reviewing the entities, 22 November. Each of these was written from what it found, and failed.
// ---------------------------------------------------------------------------------------------------------------
// The books: no particle is held by two places, and each place's particle says it is at that place. How many are held.
const books = g => { const St = g.state, P = St.particles, held = new Map();
  for (let w = 0; w < St.count; w++) { const p = St.places.PICKW[w]; if (p < 0) continue; assert.ok(!held.has(p), `places ${held.get(p)} and ${w} both hold particle ${p}`); held.set(p, w); assert.equal(P.WELL[p], w, `place ${w} holds particle ${p}, which says it is at ${P.WELL[p]}`); }
  for (let p = 0; p < g.CAP; p++) if (P.SHOWN[p] > 0 && P.WELL[p] >= 0) assert.equal(St.places.PICKW[P.WELL[p]], p, `particle ${p} says it is at place ${P.WELL[p]}, which holds ${St.places.PICKW[P.WELL[p]]}`);
  return held.size; };
const inEntity = (g, name) => { const St = g.state, mine = new Set(); for (let w = 0; w < St.count; w++) if (St.shapes[St.places.WSHAPE[w]].entity === name && St.places.PICKW[w] >= 0) mine.add(St.places.PICKW[w]); return mine; };

// 1. ARRIVING. Its journey over, paint was taken into the entity with the entity's motion still in its own speed: for
//    a moment it went twice as fast as the entity, and then was pulled back.
test('paint that arrives in an entity which is moving goes on as it was going: its speed on the page does not leap', () => {
  const mountain = { ...patch, id: 'far', entity: 'mountain' }, wave = { ...patch, id: 'far', entity: 'wave' }, at = (x, z, takes) => ({ entities: { wave: { at: [x, 0.3, z], size: 0.3, takes } }, shapes: [wave] });
  const g = make(); g.show({ entities: { mountain: { at: [-0.6, -0.4, 0], size: 0.3 } }, shapes: [mountain] }); play(g, 400);
  const P = g.state.particles, mine = paint(g).map(([p]) => p);
  g.show(at(-0.9, 0), ribbons); play(g, 2); g.show(at(1.5, 1.2, 12), ribbons);      // handed over to a wave, which then sails off slowly, across and back in depth
  const was = mine.map(p => [P.X[p], P.Y[p], P.Z[p]]), speed = mine.map(() => null), since = mine.map(() => -1); let arrived = 0, worst = 0, going = 0;
  play(g, 12 * 60, () => { const f = frame2(g, 'wave'); mine.forEach((p, i) => { const v = [(P.X[p] - was[i][0]) * 60, (P.Y[p] - was[i][1]) * 60, (P.Z[p] - was[i][2]) * 60];
    if (since[i] < 0 && speed[i] && speed[i].long > 0 && !(P.LONG[p] > 0)) { since[i] = 0; arrived++; }
    if (since[i] >= 0 && since[i]++ < 3) { const change = Math.hypot(v[0] - speed[i].v[0], v[1] - speed[i].v[1], v[2] - speed[i].v[2]); if (change > worst) { worst = change; going = Math.hypot(f.vnow[0], f.vnow[1], f.vnow[2]); } }
    speed[i] = { v, long: P.LONG[p] }; was[i] = [P.X[p], P.Y[p], P.Z[p]]; }); });
  assert.ok(arrived > 100, 'too few arrived while it was moving for the test to show anything: ' + arrived);
  assert.ok(worst < 0.05, `as it arrived, a particle's speed on the page changed by ${worst.toFixed(3)} in one step (the entity was going ${going.toFixed(3)})`); });
// (An entity's frame, with how fast it is going just now, by the one step before.)
const LAST = new Map(), frame2 = (g, name) => { const f = g.state.entities[name], last = LAST.get(g) || f, out = { ...f, vnow: [(f.x - last.x) * 60, (f.y - last.y) * 60, (f.z - last.z) * 60] }; LAST.set(g, { x: f.x, y: f.y, z: f.z }); return out; };

// 2. WHO TAKES WHOSE PAINT, said one way only. An entity that carries on keeps its own paint, whatever its shapes are
//    now called; an id hands paint over only from an entity that is gone. (Paint was sent by its id and by its entity
//    both, and two entities that changed ids between them were each given the same places.)
test('however ids and entities change between two scenes, no place is given to two particles, and each entity keeps its own', () => {
  const s = (id, entity, form) => ({ ...patch, id, entity, form }), where = { A: { at: [-0.6, 0, 0], size: 0.4 }, B: { at: [0.6, 0, 0], size: 0.4 } };
  const g = make(); g.show({ entities: where, shapes: [s('a', 'A', 'same'), s('b', 'B', 'same')] }); play(g, 400);
  const wasA = inEntity(g, 'A'), wasB = inEntity(g, 'B'), all = books(g); assert.equal(all, g.state.count, 'it had not settled');
  g.show({ entities: where, shapes: [s('b', 'A', 'same'), s('a', 'B', 'new')] }, ribbons);      // their ids changed over, and B is another picture
  assert.equal(books(g), all, 'paint was lost, though each has as many places as before');
  for (const p of inEntity(g, 'A')) assert.ok(wasA.has(p), `particle ${p} is now in A and was not`); for (const p of inEntity(g, 'B')) assert.ok(wasB.has(p), `particle ${p} is now in B and was not`);
  play(g, 300); assert.equal(books(g), all, 'five seconds on'); });
test('an entity whose shape is given another id, and is otherwise as it was, keeps its paint and sends none of it anywhere', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show({ entities: { boat: { at: HERE[0], size: HERE[1] } }, shapes: [{ ...patch, id: 'renamed' }] }, ribbons); const now = new Set(paint(g).map(([p]) => p));
  assert.equal(books(g), before.length, 'it kept another amount'); for (const p of before) assert.ok(now.has(p) && !(P.LONG[p] > 0), `particle ${p} was let go, or sent on a journey`); });

// 8. A PLACE NEAR IT is near where it WAS in the picture, not near where its paint happened to be just then.
test('which place a particle is given in an entity\'s new picture does not depend on where the particle has strayed to', () => {
  const one = settled(), saved = one.save(), two = make(); two.show(scene(...HERE)); two.load(saved);
  const P = two.state.particles, strays = paint(two).slice(0, 40).map(([p]) => p); for (const p of strays) { P.X[p] += 0.3; P.Y[p] -= 0.2; }
  one.show(as(tall, ...HERE, 2), ribbons); two.show(as(tall, ...HERE, 2), ribbons);
  assert.deepEqual(two.state.places.PICKW, one.state.places.PICKW, 'paint that had strayed was given other places'); });

// PAINT THAT RUNS IN AN ENTITY. A short straight stream across it, running at a speed said on the page.
// (Its speed is said in the entity's own measure, as its points are.)
const stream = { id: 'water', entity: 'boat', form: 'a', of: 'paint', whole: true, space: 0.01, arrow: { speed: 0.05 }, spot: R => [R(), R()], at: s => [s[0] - 0.5, (s[1] - 0.5) * 0.1, 0] };
const running = (at, size, takes) => ({ entities: { boat: { at, size, takes } }, shapes: [stream] });
// 8. SHOWN AGAIN, a scene's lines went back to where they began: every place on them leapt to its first spot.
test('a scene shown again does not send its running lines back to their start', () => { const g = make(), sc = running([0, 0, 0], 1); g.show(sc); play(g, 200);
  const W = () => g.state.places, u = W().WU.slice(), x = W().WX.slice(), end = W().WEND.slice(), held = W().PICKW.slice();
  g.show(sc, ribbons); assert.deepEqual(W().WU, u, 'how far along its line each place is'); assert.deepEqual(W().WX, x, 'where each place is'); assert.deepEqual(W().WEND, end, 'where each starts again'); assert.deepEqual(W().PICKW, held, 'who holds each');
  g.show(running([0, 0, 0], 1), ribbons); assert.deepEqual(W().WU, u, 'the same scene, written out afresh: how far along its line each place is'); });
// 7. WHAT RUNS IN AN ENTITY RUNS INSIDE IT: at the speed asked in the entity's own measure, whatever size the entity is
//    on the page, and while it grows. (How much line there is at a place was measured on the page, and kept for six
//    steps: while an entity grew, its paint ran by the size it had been, faster than was asked.)
test('paint that runs in an entity which is growing runs at the speed asked, inside it', () => { const g = make(); g.show(running([0, 0, 0], 1)); play(g, 120);
  g.show(running([0, 0, 0], 10, 2), ribbons); const W = g.state.places; let was = W.WU.slice(), least = Infinity, most = 0;
  play(g, 110, () => { for (let w = 0; w < g.state.count; w++) { const du = W.WU[w] - was[w]; if (du > 0) { const speed = du * 60 / 0.05; least = Math.min(least, speed); most = Math.max(most, speed); } } was = W.WU.slice(); });      // (its line is one long, inside it)
  assert.ok(frame(g).size > 9, 'it did not grow'); assert.ok(least > 0.99 && most < 1.01, `it ran at between ${least.toFixed(3)} and ${most.toFixed(3)} of the speed asked`); });
// 5. A MOMENT SAVED while such an entity grows. How long its line is was measured when the scene was shown, at the size
//    the entity then had, and kept in the shape: so it was not in what was saved, and the two games ran on differently.
test('a moment saved while an entity with running paint grows, put into a fresh game, goes on the same', () => {
  const one = make(); one.show(running([0, 0, 0], 1)); play(one, 120); one.show(running([0, 0, 0], 10, 4), ribbons); play(one, 30); const saved = one.save();
  const two = make(); two.show(running([0, 0, 0], 10, 4), ribbons); two.load(saved); play(one, 120); play(two, 120);
  for (const k of ['X', 'Y', 'Z', 'VX', 'WELL']) assert.deepEqual(two.state.particles[k], one.state.particles[k], `the particles' ${k}`);
  for (const k of ['WX', 'WU', 'WEND']) assert.deepEqual(two.state.places[k], one.state.places[k], `the places' ${k}`); });
test('what is saved will not go into a scene whose shapes are other entities, or other pictures', () => { const g = settled(), saved = g.save();
  const other = make(); other.show({ entities: { ship: { at: HERE[0], size: HERE[1] } }, shapes: [{ ...patch, entity: 'ship' }] }); assert.throws(() => other.load(saved), /another scene/);
  const turned = make(); turned.show({ entities: { boat: { at: HERE[0], size: HERE[1] } }, shapes: [{ ...patch, form: 'b' }] }); assert.throws(() => turned.load(saved), /another scene/); });
// 10. PAINT ON ITS WAY IN, from the ether, to an entity that is moving. Its place moves on the page, and what slows it
//     is measured against that. (It was measured against the place's motion INSIDE the entity, as if the entity stood
//     still: so the faster the entity went, the farther behind its new paint hung, and it did not arrive until she slowed.)
test('paint the ether gives to an entity that is moving reaches it while it moves', () => { const g = make(); g.show(as(tall, [-1, 0, 0], 0.4)); play(g, 400); const old = new Set(paint(g).map(([p]) => p));
  g.show(as(patch, [1.4, 0, 0.6], 0.4, 8), ribbons); const P = g.state.particles; play(g, 240);      // half way, at her fastest, and four seconds for it to come
  const f0 = { ...frame(g) }; g.step(1 / 60); const going = Math.hypot(frame(g).x - f0.x, frame(g).z - f0.z) * 60; assert.ok(going > 0.3, 'the entity is hardly moving: ' + going);
  let given = 0, arrived = 0, behind = 0; for (const [p, w] of paint(g)) if (!old.has(p)) { given++; if (!P.FROM_ETHER[p]) arrived++; behind = Math.max(behind, Math.hypot(P.X[p] - g.state.places.WX[w], P.Y[p] - g.state.places.WY[w], P.Z[p] - g.state.places.WZ[w])); }
  assert.ok(given > 150, 'too little was given for the test to show anything: ' + given);
  assert.ok(arrived > 0.95 * given, `${arrived} of the ${given} it was given have arrived; the farthest is ${behind.toFixed(3)} from its place`); });

// AN ENTITY SHOWN AT A SHARE OF ITS OWN SIZE IS THAT SHARE IN EVERY WAY ("scale", which a scene may say for it).
// Craig, 22 November: "if the dots are to scale, then I think that would make a lot of sense." How far its paint
// settles and roams from its spots, and how big its dabs are drawn, go by it: as if it were that much farther off.
const scaled = (scale, takes) => ({ entities: { boat: { at: HERE[0], size: HERE[1], scale, takes } }, shapes: [patch] });
const loose = g => { const P = g.state.particles, W = g.state.places; let off = 0, n = 0; for (const [p, w] of paint(g)) { off += Math.hypot(P.X[p] - W.WX[w], P.Y[p] - W.WY[w], P.Z[p] - W.WZ[w]); n++; } return off / n; };
test('paint in an entity shown at half its own size settles and roams half as far from its spots, and is half the size', () => {
  const whole = make(); whole.show(scaled(1)); play(whole, 500); const half = make(); half.show(scaled(0.5)); play(half, 500);
  const ratio = loose(half) / loose(whole); assert.ok(ratio > 0.45 && ratio < 0.55, `at half its size its paint is ${ratio.toFixed(3)} as far from its spots`);
  for (const [p] of paint(half)) assert.equal(half.particles.SCALE[p], 0.5); for (const [p] of paint(whole)) assert.equal(whole.particles.SCALE[p], 1); });
test('told to be another share of its size, an entity comes to it over its move, and its paint with it; what it lets go keeps the size it had', () => { const g = make(); g.show(scaled(1)); play(g, 300);
  g.show(scaled(0.4, 2), ribbons); assert.equal(frame(g).scale, 1, 'it changed at once'); const mine = paint(g).map(([p]) => p); let last = 1, most = 0;
  play(g, 150, () => { const k = frame(g).scale; assert.ok(k <= last + 1e-9, 'it went back'); most = Math.max(most, last - k); last = k; for (const p of mine) assert.ok(Math.abs(g.particles.SCALE[p] - k) < 1e-6, 'its paint is another share than it is'); });
  assert.ok(Math.abs(last - 0.4) < 1e-6, 'two and a half seconds on it is ' + last); assert.ok(most < 0.02, `it changed by ${most.toFixed(3)} in one step`);
  g.show({ shapes: [] }, ribbons); play(g, 30); let seen = 0; for (const p of mine) if (g.state.particles.SHOWN[p] > 0) { seen++; assert.ok(Math.abs(g.particles.SCALE[p] - 0.4) < 1e-6, 'let go, it became another size'); } assert.ok(seen > 50); });

// A SCENE MAY SAY WHAT FOLLOWS IT, AND WHEN ("follows": { scene, after: seconds }). The game shows that scene then, of
// itself. So a thing's picture can change in the course of a move, not only when someone asks: a boat comes round a
// bend through the views between. Craig, 22 November: "If it can move, sway, or change shapes, that would be awesome."
// Nothing else is new: the scene that follows is shown as any scene is.
const turning = (takes = 2) => { const last = as(patch, ...THERE, takes), mid = { ...as(tall, ...THERE, takes), follows: { scene: last, after: 0.5 } }; return { ...as(patch, ...THERE, takes), follows: { scene: mid, after: 0.5 } }; };
const formOf = g => g.state.shapes[0].form + ':' + g.state.count;
test('a scene that says what follows it is followed by it, in time, while its entity goes on with its move', () => { const g = settled(), P = g.state.particles, before = paint(g).map(([p]) => p);
  g.show(turning(), ribbons); const seen = [formOf(g)], when = [], always = new Set(before); let fx = frame(g).x, vx = 0, leap = 0, wind = 0;
  play(g, 150, i => { const f = frame(g), nx = (f.x - fx) * 60; if (i > 0) leap = Math.max(leap, Math.abs(nx - vx)); vx = nx; fx = f.x; if (formOf(g) !== seen[seen.length - 1]) { seen.push(formOf(g)); when.push(+((i + 1) / 60).toFixed(2)); }
    const now = new Set(paint(g).map(([p]) => p)); for (const p of [...always]) if (!now.has(p)) always.delete(p); for (const p of always) if (P.LONG[p] > 0) wind++; });      // (what was in it all the way: what it let go, and took back, may come back by the wind)
  assert.equal(seen.length, 3, 'it was these pictures in turn: ' + seen.join(', ')); assert.deepEqual(when, [0.5, 1], 'when it changed');
  assert.ok(leap < 0.08, `the entity's speed changed by ${leap.toFixed(3)} in one step: it did not go on with its move`);
  assert.ok(always.size > 0.3 * before.length, 'too little stayed in it all the way: ' + always.size); assert.equal(wind, 0, 'paint that stayed in it was sent on a journey'); assert.ok(Math.abs(frame(g).x - THERE[0][0]) < 1e-6, 'it did not arrive');
  const now = new Set(paint(g).map(([p]) => p)); let kept = 0; for (const p of before) if (now.has(p)) kept++; assert.ok(kept > 0.3 * before.length, `it is ${kept} of the ${before.length} particles it was`); });
test('asked for something else part-way, what was to follow does not come', () => { const g = settled(); g.show(turning(), ribbons); play(g, 20); g.show(scene(...HERE, 1), ribbons); const was = formOf(g); play(g, 120); assert.equal(formOf(g), was); });
test('a moment saved between a scene and the one that follows it, put into a fresh game, goes on the same', () => {
  const one = settled(); one.show(turning(), ribbons); play(one, 20); const saved = one.save();
  const two = make(); two.show(turning(), ribbons); play(two, 3); two.load(saved); play(one, 100); play(two, 100);      // (the fresh game is three steps out before it is given the moment)
  assert.equal(formOf(two), formOf(one)); for (const k of ['X', 'Y', 'VX', 'WELL']) assert.deepEqual(two.state.particles[k], one.state.particles[k], `the particles' ${k}`); assert.deepEqual({ ...frame(two) }, { ...frame(one) }); });
// (What was to follow is part of the moment. It was not: only WHEN it was to come was saved. A moment put back into the
//  game it was saved in, after that game had played on to the end of the turn, stayed as it was for good. The test above
//  did not see it, having shown the turn afresh before loading. Astra, reviewing, 22 November.)
test('a saved moment keeps what was to follow it', () => { const g = settled(); g.show(turning(), ribbons); play(g, 20); const saved = g.save(), was = formOf(g);
  play(g, 100); assert.equal(formOf(g), was, 'the turn has not come back to the picture it began as: this tests nothing'); g.load(saved); play(g, 15);
  assert.notEqual(formOf(g), was, 'put back a third of a second into the turn, and a quarter of a second on, it has not gone on to the next picture'); });

// WHAT IS THE SAME IN THE NEXT SCENE IS LEFT AS IT STANDS. A shape that says what it is inside ("inside"), and says the
// same in the next scene, in an entity that is just as it was, keeps its places as they are: nothing about them is
// worked out again. (See test/forms.test.mjs, where the rule is held; this holds that the places are not touched.)
//   (To change one thing's picture the whole scene was made again, every place of it: three pictures lost, each time.
//    And a place that was moving was stopped for a step, since how fast it moves is told from where it was.)
test('a shape that is the same in the next scene keeps its places as they are, and they are not stopped for a step', () => {
  const water = { ...stream, entity: 'river', inside: 'the water' }, both = hull => ({ entities: { boat: { at: HERE[0], size: HERE[1] }, river: { at: [0.3, 0.5, 0], size: 1 } }, shapes: [water, hull] });
  const g = make(); g.show(both(patch)); play(g, 200); const W = g.state.places, s = g.state.shapes.find(s => s.id === 'water'), rows = k => W[k].slice(s.first * (W[k].length / g.state.count), (s.first + s.points) * (W[k].length / g.state.count));
  const before = Object.fromEntries(['WX', 'WY', 'WU', 'WEND', 'WVX', 'WOFF', 'WROAM', 'WKIND', 'PICKW'].map(k => [k, rows(k)])); assert.ok(before.WVX.some(v => v !== 0), 'the water is not running');
  g.show(both(tall), ribbons); const W2 = g.state.places, s2 = g.state.shapes.find(s => s.id === 'water'), rows2 = k => W2[k].slice(s2.first * (W2[k].length / g.state.count), (s2.first + s2.points) * (W2[k].length / g.state.count));
  for (const k in before) assert.deepEqual(rows2(k), before[k], `the water's ${k}`); books(g);
  // ... and written out afresh, it is the same thing still.
  g.show({ ...both(tall), shapes: [{ ...water }, tall] }, ribbons); const W3 = g.state.places; assert.deepEqual(W3.WU.slice(0, s2.points), before.WU, 'written out afresh: how far along its line each place is'); });

// HOW MUCH PAINT A THING HAS IS ITS OWN. See "counted" in game.js. Craig, 22 November: "Yes, its own."
{ const field = (id, space, more) => ({ id, of: 'paint', space, spot: R => [R(), R()], at: s => [s[0] - 0.5, s[1] - 0.5, 0], ...more });
  const pointsOf = (g, id) => g.state.shapes.find(s => s.id === id).points, alone = { shapes: [field('sky', 0.5)] }, crowded = { shapes: [field('sky', 0.5), field('sea', 40)] };
  test('a thing has as many places whatever else is in the scene with it, when the scenes are said first', () => { const g = make();
    assert.ok(g.fits([alone, crowded]) < 1, 'the two scenes fit as they are: this tests nothing');
    g.show(alone); const first = pointsOf(g, 'sky'); g.show(crowded); assert.equal(pointsOf(g, 'sky'), first); assert.ok(g.state.count <= 4000, 'more places than there are particles');
    g.show(alone); assert.equal(pointsOf(g, 'sky'), first); });
  test('a scene that does not fit lowers the share for everything after, and nothing raises it', () => { const g = make();
    g.show(alone); const full = pointsOf(g, 'sky'); g.show(crowded); const thinned = pointsOf(g, 'sky'); assert.ok(thinned < full); assert.ok(g.state.count <= 4000);
    g.show(alone); assert.equal(pointsOf(g, 'sky'), thinned, 'alone again, it has another count'); });
  test('what may not be thinned and is more than there is, is refused', () => { const g = make();
    assert.throws(() => g.show({ shapes: [field('all', 4000, { whole: true })] }), /may not be thinned/); assert.throws(() => g.fits([{ shapes: [field('all', 4000, { whole: true })] }]), /may not be thinned/); }); }

// A STROKE IS SAID ONCE, BY THE DOTS. See "stroke" in game.js: where a moving dot has just been, for a drawing to lay
// its dab along. (How long a time that is, is not yet the same at every rate of stepping: see there.)
test('a moving dot has a stroke back along where it has been, no longer than it may be', () => { const g = make(); g.show(scene(...HERE)); play(g, 400); g.show(scene(...THERE, 3), ribbons);
  const [p] = paint(g)[0], P = g.particles, track = []; for (let i = 0; i < 90; i++) { g.step(1 / 60); track.push([P.X[p], P.Y[p], P.Z[p]]); }
  const long = g.stroke(p, Infinity), end = [...g.strokeAt.slice(3, 6)], was = track[track.length - 20], straight = Math.hypot(P.X[p] - was[0], P.Y[p] - was[1], P.Z[p] - was[2]);
  assert.ok(straight > 0.01, 'it has hardly moved: this tests nothing');
  assert.ok(Math.hypot(end[0] - was[0], end[1] - was[1], end[2] - was[2]) < 1e-6, 'its stroke does not end where it was nineteen steps ago'); assert.ok(long >= straight - 1e-6 && long < straight * 1.05, `its stroke is ${long} long and it came ${straight}`);
  assert.ok(Math.abs(g.stroke(p, long / 3) - long / 3) < 1e-6, 'it is not held to the length it may be'); });

// ASTRA'S FIFTH REVIEW, 22 November: each of these was a thing he made the engine do.
{ const field = (id, space, more) => ({ id, of: 'paint', space, spot: R => [R(), R()], at: s => [s[0] - 0.5, s[1] - 0.5, 0], ...more });
  const tiny = budget => createGame({ paint: { color: '#ffffff' } }, { budget, nearby: 0.08, sight: 0, path: 6 });
  // (how much space wants one particle, as the game counts it)
  const one = (() => { const g = tiny(100000); g.show({ shapes: [field('a', 1)] }); return 1 / g.state.shapes[0].wanted; })();
  const pointsOf = (g, id) => g.state.shapes.find(s => s.id === id).points;
  test('counts are whole and settled before the first picture: two that each want 100.5 of 201', () => { const g = tiny(201), alone = { shapes: [field('a', 100.5 * one)] }, both = { shapes: [field('a', 100.5 * one), field('b', 100.5 * one)] };
    g.fits([alone, both]); const share = g.state.share; g.show(alone); const first = pointsOf(g, 'a'); g.show(both); assert.equal(pointsOf(g, 'a'), first); assert.ok(g.state.count <= 201, g.state.count + ' places');
    g.show(alone); assert.equal(pointsOf(g, 'a'), first); assert.equal(g.state.share, share, 'the share was changed by showing a scene it had been told of'); });
  test('a hundred shapes that each want one, of sixty: no more places than particles', () => { const g = tiny(60); g.show({ shapes: Array.from({ length: 100 }, (_, n) => field('s' + n, one)) }); assert.ok(g.state.count <= 60, g.state.count + ' places'); });
  test('a scene that is refused changes nothing: the game goes on as it was', () => { const g = tiny(400); g.show({ shapes: [field('a', 50 * one), field('b', 50 * one)] }); for (let i = 0; i < 30; i++) g.step(1 / 60);
    const was = { ids: g.state.shapes.map(s => s.id).join(), count: g.state.count, share: g.state.share, wx: [...g.state.places.WX] };
    assert.throws(() => g.show({ shapes: [field('big', 4000 * one, { whole: true })] }), /may not be thinned/);
    assert.deepEqual({ ids: g.state.shapes.map(s => s.id).join(), count: g.state.count, share: g.state.share, wx: [...g.state.places.WX] }, was); for (let i = 0; i < 30; i++) g.step(1 / 60); });
  test('what cannot be turned while it plays is refused, and what can is', () => { const g = tiny(400);
    assert.throws(() => g.tune({ budget: 9000 }), /when the game is made/); assert.throws(() => g.tune({ spare: 9 }), /when the game is made/); assert.throws(() => g.tune({ nothingOfTheKind: 1 }), /no number called/);
    g.tune({ follow: 0.9, fadeSeconds: 7 }); assert.equal(g.numbers.follow, 0.9); assert.equal(g.numbers.fadeSeconds, 7); });
  test('a moment saved under other dials goes on the same in a fresh game', () => { const scene = { shapes: [field('a', 60 * one, { density: 1 })] }, steps = g => { for (let i = 0; i < 40; i++) g.step(1 / 60); };
    const a = tiny(400); a.thickness = 0.5; a.amount = 2; a.show(scene); steps(a); const saved = a.save(), b = tiny(400); b.show(scene); b.load(saved); steps(a); steps(b);
    for (const k of ['X', 'Y', 'FAINT', 'SHOWN', 'WELL']) assert.deepEqual(b.state.particles[k], a.state.particles[k], `the particles' ${k}`); });
  test('a saved moment will not go into a scene whose shapes are other inside', () => { const a = tiny(400); a.show({ shapes: [field('a', 60 * one, { inside: 'one thing' })] }); const saved = a.save();
    const b = tiny(400); b.show({ shapes: [field('a', 60 * one, { inside: 'another' })] }); assert.throws(() => b.load(saved), /another scene/); }); }

// ASTRA, ON THE FLASH, 22 November. Craig saw the boat flash part-way through a turn, and the picture flash at the sea.
// Claude measured pictures held still and took that for all of it. Astra found two things in the picture itself.
{ const three = () => createGame({ red: { color: '#ff0000' }, blue: { color: '#0000ff' }, green: { color: '#00ff00' } }, { budget: 2000, nearby: 0.08, sight: 0, path: 6 });
  const as = (of, form, more) => ({ shapes: [{ id: 'hull', entity: 'boat', form, of, whole: true, space: 0.02, spot: R => [R(), R()], at: s => [s[0] - 0.5, (s[1] - 0.5) * 0.6, 0], ...more }] });
  const dots = g => { const out = [], St = g.state; for (let w = 0; w < St.count; w++) { const p = St.places.PICKW[w]; if (p >= 0) out.push(p); } return out; }, kind = (g, name) => g.kindCalled(name);
  const turning = steps => { const g = three(); g.show(as('red', 'a')); for (let i = 0; i < 300; i++) g.step(1 / 60); g.show(as('blue', 'b')); for (let i = 0; i < steps; i++) g.step(1 / 60); return g; };
  // (A dot turning from one colour to another is drawn as some of each: as much of the old as TURN says, evened at the ends.)
  // A turn takes 1.2 seconds, and a boat's pictures come a second apart: so most of her dots are asked a third colour
  // while still turning to the second. Each kept the colour it BEGAN from, and began again: 6,000 dots that were all
  // but blue were red again in one picture.
  test('asked another colour when all but turned, a dot starts from the colour it has all but become', () => { const g = turning(60), P = g.state.particles, mine = dots(g);
    assert.ok(mine.length > 50 && mine.every(p => P.TURN[p] > 0 && P.TURN[p] < 0.3), 'they are not all but turned: this tests nothing'); g.show(as('green', 'c'));
    for (const p of dots(g)) { assert.equal(P.KIND[p], kind(g, 'green')); assert.equal(P.WAS[p], kind(g, 'blue'), 'it starts again from red, which it had all but left'); assert.equal(P.TURN[p], 1); } });
  test('asked another colour when it has hardly begun to turn, a dot starts from the colour it still nearly is', () => { const g = turning(6), P = g.state.particles; g.show(as('green', 'c'));
    for (const p of dots(g)) { assert.equal(P.KIND[p], kind(g, 'green')); assert.equal(P.WAS[p], kind(g, 'red')); assert.equal(P.TURN[p], 1); } });
  test('asked to be again the colour it was turning from, a dot turns round where it is', () => { const g = turning(40), P = g.state.particles, was = new Map(dots(g).map(p => [p, P.TURN[p]])); g.show(as('red', 'a'));
    for (const p of dots(g)) { if (!was.has(p)) continue; assert.equal(P.KIND[p], kind(g, 'red')); assert.equal(P.WAS[p], kind(g, 'blue')); assert.ok(Math.abs(P.TURN[p] - (1 - was.get(p))) < 1e-6, 'it does not show what it showed'); } });
  // (The sky is denser over the sea, so less faint: 7,665 dots that stayed in it went from 0.78 to full in one step.)
  test('a thing the next scene says is denser does not change its strength at a stroke', () => { const g = three(); g.show(as('red', 'a', { density: 0.3, whole: false, space: 0.2 })); for (let i = 0; i < 300; i++) g.step(1 / 60);
    const P = g.state.particles, mine = dots(g), was = mine.map(p => P.FAINT[p]); assert.ok(was[0] < 0.9, 'it is not faint: this tests nothing'); g.show(as('red', 'a', { density: 1, whole: false, space: 0.2 })); g.step(1 / 60);
    mine.forEach((p, n) => assert.ok(Math.abs(P.FAINT[p] - was[n]) < 0.08, `a dot went from ${was[n].toFixed(2)} to ${P.FAINT[p].toFixed(2)} in one step`)); for (let i = 0; i < 90; i++) g.step(1 / 60);
    mine.forEach(p => { if (P.WELL[p] >= 0) assert.ok(P.FAINT[p] > 0.99, 'a second and a half on it is not yet as strong as the scene says'); }); });
  // (A moment keeps what its shapes measured when it was saved, not what they would measure under dials turned since.)
  test('a moment saved after a dial was turned, and before the next scene, goes on the same', () => { const scene = as('red', 'a', { density: 1, whole: false, space: 0.2 }), steps = g => { for (let i = 0; i < 40; i++) g.step(1 / 60); };
    const a = three(); a.show(scene); steps(a); a.thickness = 0.5; a.amount = 2; const saved = a.save(), b = three(); b.show(scene); b.load(saved); steps(a); steps(b);
    for (const k of ['X', 'Y', 'FAINT', 'SHOWN', 'WELL']) assert.deepEqual(b.state.particles[k], a.state.particles[k], `the particles' ${k}`); }); }

// PAINT NOBODY HAS A PLACE FOR, THAT WAS MOVING, GOES ON THE WAY IT WAS GOING. Craig, 22 November: "we had a rule that
// the path of the pills or the dots should continue to follow the path that they were on when moving to the next screen.
// But when it transitions over to the next screen, they kind of just explode."
//   Paint with nowhere to go is taken back by the ether, and drifts apart as it fades, "kinda like dust" (Craig, the
//   same day, of paint left standing as an outline). Each was given a push by chance for that, and the push was several
//   times a stroke's own speed: so a stroke with nowhere to go flew off any way at all. Paint that was at rest still
//   drifts apart. Paint that was moving keeps the way it was going, and slows, and fades.
test('paint that was moving, and that nobody has a place for, goes on the way it was going', () => { const g = make(); g.show({ shapes: [{ ...stream, space: 0.03 }] }); play(g, 300);
  const P = g.state.particles, was = new Map(); for (const [p] of paint(g)) { const x = P.X[p], y = P.Y[p]; was.set(p, [x, y]); } play(g, 6);
  const going = new Map(); for (const [p, [x, y]] of was) { const vx = (P.X[p] - x) / 0.1, vy = (P.Y[p] - y) / 0.1; if (Math.hypot(vx, vy) > 0.03 && P.WELL[p] >= 0) going.set(p, [vx, vy, P.X[p], P.Y[p]]); }
  assert.ok(going.size > 100, 'few of them are moving: this tests nothing');
  g.show({ shapes: [{ id: 'dot', entity: 'elsewhere', of: 'paint', whole: true, space: 0.0005, spot: R => [R(), R()], at: s => [0.9 + s[0] * 0.02, 0.6 + s[1] * 0.02, 0] }] }, ribbons); play(g, 12);
  let sent = 0, kept = 0; for (const [p, [vx, vy, x, y]] of going) { if (!(P.SHOWN[p] > 0) || P.WELL[p] >= 0 || P.LONG[p] > 0) continue; sent++; const dx = P.X[p] - x, dy = P.Y[p] - y, cos = (dx * vx + dy * vy) / (Math.hypot(dx, dy) * Math.hypot(vx, vy) || 1); if (cos > Math.cos(Math.PI / 4)) kept++; }
  assert.ok(sent > 100, 'few of them were left with no place: this tests nothing (' + sent + ')'); assert.ok(kept > 0.9 * sent, `of ${sent} with nowhere to go, only ${kept} went on within an eighth of a turn of the way they were going`); });

// PAINT ON ITS WAY IS SEEN AGAIN ONLY WHEN IT IS IN ITS PLACE. Craig, 22 November: "I think the colors should only fade
// in when they're actually in position. Not as they are transitioning in. Otherwise, it looks a little too chaotic."
// And again: "Fading out, and then once they fade into position, they should fade in ... Since it's all faded out, we
// can be a little bit more quick about this."
//   (A dot on a journey came back to sight over the last third of its way, while still travelling. And new paint from
//    the ether, put close by its place, was seen as it neared: half seen at once, on its way in.)
{ const far = { shapes: [{ ...patch, entity: 'elsewhere', at: s => [s[0] - 0.5 + 1.1, (s[1] - 0.5) * 0.6 + 0.5, 0] }] }, here = { shapes: [{ ...patch, at: s => [s[0] - 0.5 - 0.9, (s[1] - 0.5) * 0.6 - 0.4, 0] }] };
  test('a dot on a journey that is wholly lost to sight stays so until it has arrived, and then comes up where it is', () => { const g = make(); g.tune({ pathFade: 1 }); g.show(here); play(g, 400); g.show(far, { ...ribbons, pathFade: 1 });
    const P = g.state.particles, on = []; for (let p = 0; p < g.CAP; p++) if (P.SHOWN[p] > 0 && P.LONG[p] > 0) on.push(p); assert.ok(on.length > 100, 'few are on a journey: this tests nothing');
    const ended = new Map(); let seenOnTheWay = 0, checked = 0;
    for (let i = 0; i < 900; i++) { g.step(1 / 60); for (const p of on) { if (P.LONG[p] > 0) { if (P.GONE[p] > 0.45 * P.LONG[p]) { checked++; if (P.SEEN[p] > 0.06) seenOnTheWay++; } } else if (!ended.has(p)) ended.set(p, i); } }
    assert.ok(checked > 1000); assert.equal(seenOnTheWay, 0, `${seenOnTheWay} times a dot past the middle of its way was seen`);
    assert.ok(ended.size > 0.9 * on.length, 'few arrived'); for (const p of ended.keys()) if (P.WELL[p] >= 0) assert.ok(P.SEEN[p] > 0.9, 'one that arrived is not seen'); });
  // Craig, 24 November, of the storybook: "I would love the transitions to feel more like wind; right now they're too
  // fast. And I can't really see what's going on." So paint is no longer wholly lost to sight on its way (the stage's
  // settled "fade" is 0.6). What he said on the 22nd still holds: it is seen in full only where it arrives.
  test('a dot on a journey that is partly lost to sight is seen that much on its way, no more and no less, and comes up in full only where it arrives', () => { const g = make(); g.tune({ pathFade: 0.6 }); g.show(here); play(g, 400); g.show(far, { ...ribbons, pathFade: 0.6 });
    const P = g.state.particles, on = []; for (let p = 0; p < g.CAP; p++) if (P.SHOWN[p] > 0 && P.LONG[p] > 0) on.push(p); assert.ok(on.length > 100, 'few are on a journey: this tests nothing');
    const ended = new Map(); let tooSeen = 0, unseen = 0, checked = 0;
    for (let i = 0; i < 900; i++) { g.step(1 / 60); for (const p of on) { if (P.LONG[p] > 0) { if (P.GONE[p] > 0.45 * P.LONG[p]) { checked++; if (P.SEEN[p] > 0.46) tooSeen++; if (P.SEEN[p] < 0.34) unseen++; } } else if (!ended.has(p)) ended.set(p, i); } }
    assert.ok(checked > 1000); assert.equal(tooSeen, 0, `${tooSeen} times a dot past the middle of its way was seen more than the journey leaves of it`); assert.equal(unseen, 0, `${unseen} times a dot past the middle of its way was seen less than the journey leaves of it`);
    assert.ok(ended.size > 0.9 * on.length, 'few arrived'); for (const p of ended.keys()) if (P.WELL[p] >= 0) assert.ok(P.SEEN[p] > 0.9, 'one that arrived is not seen'); });
  test('new paint from the ether is not seen until it is in its place', () => { const g = make(); g.show(here); let early = 0, n = 0; const P = g.state.particles;
    for (let i = 0; i < 300; i++) { g.step(1 / 60); for (let p = 0; p < g.CAP; p++) if (P.SHOWN[p] > 0 && P.FROM_ETHER[p]) { n++; if (P.SEEN[p] > 0.02) early++; } }
    assert.ok(n > 500, 'none came from the ether: this tests nothing'); assert.equal(early, 0, `${early} times one was seen before it had arrived`);
    for (const [p] of paint(g)) assert.ok(P.SEEN[p] > 0.9, 'five seconds on, one that is in its place is not seen'); });
  test('a wind\'s waits are a share of the journey: a quicker journey is a quicker change all through', () => { const rising = windsFile.settings(WINDS.rising), longest = seconds => { const g = make(); g.show(here); play(g, 400); g.show(far, { ...rising, path: seconds }); const P = g.state.particles; let most = 0; for (let p = 0; p < g.CAP; p++) if (P.SHOWN[p] > 0 && P.LONG[p] > 0) most = Math.max(most, -P.GONE[p]); return most; };
    const slow = longest(6), quick = longest(2); assert.ok(slow > 1, 'this wind has no waits: this tests nothing'); assert.ok(Math.abs(slow / quick - 3) < 0.4, `with a journey a third as long, the longest wait is ${(slow / quick).toFixed(2)} times shorter`); }); }

// ARRIVAL IS CERTAIN. New paint is put by its place, unseen, and comes up once it is there. "There" was "within a
// twentieth of a unit of where it settles", and for a place that is moving, or one that holds its paint loosely, a dot
// may never be that near: it was never seen. In the book, 180 of 26,052 on one page, 142 of them the valley's twinkling
// stars. Now it has arrived when it is that near, OR has had long enough to be ("settles" seconds): whichever is first.
// (Contract 2.5 in docs/particle-contracts.md: "A dot counts as arrived when it is in its place, and that always happens.")
test('new paint always comes into sight: on a place that moves, and one that holds it loosely', () => { const g = make();
  const loose = { id: 'stars', of: 'paint', density: 0.08, space: 0.5, arrow: { speed: 0.12 }, spot: R => [R(), R()], at: s => [s[0] * 1.6 - 0.8, (s[1] - 0.5) * 0.8, 0] };
  g.show({ shapes: [loose] }); play(g, 240); const P = g.state.particles, held = paint(g).filter(([p]) => P.TIME[p] > 1.5);
  assert.ok(held.length > 100, 'few hold a place: this tests nothing (' + held.length + ')');
  const unseen = held.filter(([p]) => P.SEEN[p] < 0.9 || P.FROM_ETHER[p]).length; assert.equal(unseen, 0, `${unseen} of ${held.length} that have held a place a second and a half are not seen`); });

// HOW PAINT GOES, WHEN NOBODY HAS A PLACE FOR IT, IS SAID BY THE CHANGE. Craig, 23 November: "When an entity dies, it kind
// of pops, and I'm wondering if we can play around with other kinds of transitions outward ... a clean way of doing
// this with our engine. Because I think we have different transition types, right?"
//   Measured first, the boat leaving the book: 2,060 of her 7,550 dots had no place in the next page. Each was pushed
//   by chance, and then stayed in sight for up to four seconds, when all the paint that had somewhere to go was out of
//   sight in six tenths of one. That is the pop, and what lingers after it.
//   A wind says how paint journeys. Now it may also say how paint with nowhere to go goes ("away"): how hard each is
//   pushed by chance, which way all of it is sent, and how long it is in going.
{ const gone = { shapes: [{ id: 'dot', entity: 'elsewhere', of: 'paint', whole: true, space: 0.0005, spot: R => [R(), R()], at: s => [0.9 + s[0] * 0.02, 0.6 + s[1] * 0.02, 0] }] };
  const leaving = away => { const g = make(); g.show(scene(...HERE)); play(g, 400); const P = g.state.particles, mine = paint(g).map(([p]) => p), was = mine.map(p => [P.X[p], P.Y[p]]);
    g.show(gone, windsFile.settings({ ...WINDS.ribbons, away })); return { g, P, mine, was }; };
  const left = (t, at) => { play(t.g, at); const out = []; t.mine.forEach((p, i) => { if (t.P.GOING[p] && t.P.SHOWN[p] > 0) out.push([t.P.X[p] - t.was[i][0], t.P.Y[p] - t.was[i][1], t.P.SHOWN[p], Math.hypot(t.P.VX[p], t.P.VY[p])]); }); return out; };
  test('with no push, paint with nowhere to go is not moved at all: it goes out where it is', () => { const t = leaving({ push: 0, seconds: 0.5 }), now = left(t, 6); assert.ok(now.length > 200, 'few had nowhere to go: this tests nothing');
    for (const [dx, dy, , speed] of now) { assert.ok(Math.hypot(dx, dy) < 0.004 && speed < 0.02, 'one was moved'); } });
  test('it is gone in about the time the change says, however that is', () => { for (const seconds of [0.4, 2]) { const t = leaving({ push: 0, seconds });
    assert.ok(left(t, Math.round(seconds * 60 * 0.25)).length > 200, 'gone almost at once'); assert.equal(left(t, Math.round(seconds * 60 * 2)).length, 0, `still in sight twice ${seconds} seconds on`); } });
  test('sent one way, all of it goes that way', () => { const t = leaving({ push: 0, toward: [0, -0.4], seconds: 1.5 }), now = left(t, 30); assert.ok(now.length > 200);
    for (const [dx, dy] of now) assert.ok(dy < -0.05 && Math.abs(dx) < 0.01, `one went ${dx.toFixed(3)} across and ${dy.toFixed(3)} down`); });
  test('a wind that says nothing of it leaves it as the game has it; and a way may be asked for by its name', () => { const plain = windsFile.settings(WINDS.ribbons); assert.equal(plain.drift, undefined); assert.equal(plain.fadeSeconds, undefined);
    const named = windsFile.settings(WINDS.ribbons, { away: 'rise' }); assert.ok(named.driftY < 0 && named.fadeSeconds > 0); assert.throws(() => windsFile.settings(WINDS.ribbons, { away: 'no such way' }), /no way of going called/); }); }

// PAINT LEAVES AS IT WAS, AND ARRIVES AS IT WILL BE. Craig, 23 November, of the boat leaving: "it looks like the particle
// sizes change ... they should just fade out. Like particles should not get smaller than they actually are. Or split
// apart even further."
//   Measured: the boat's dots are drawn at 0.571 of their size. The 5,383 of them given places in the tree grew to 0.655
//   in a tenth of a second and 0.88 in six tenths, still in sight; and 107 that were given places close by were full
//   size in one step. Paint took the size, the faintness and the colour of the thing it was going to from the moment
//   it set out, most of it in the first quarter of the way. Now it keeps what it had until it has left, and takes the
//   rest while it is out of sight.
{ const two = () => createGame({ red: { color: '#ff0000' }, blue: { color: '#0000ff' } }, { budget: 3000, nearby: 0.08, sight: 0, path: 2, pathFade: 1 });
  const thing = (entity, of, x, scale, density) => ({ entities: { [entity]: { at: [x, 0, 0], size: 0.4, scale } }, shapes: [{ id: 'paint', entity, form: entity, of, whole: true, density, space: 0.02, spot: R => [R(), R()], at: s => [s[0] - 0.5, (s[1] - 0.5) * 0.6, 0] }] });
  const went = near => { const g = two(); g.show(thing('small', 'red', -0.8, 0.5, 1)); for (let i = 0; i < 300; i++) g.step(1 / 60); const P = g.state.particles, mine = []; for (let w = 0; w < g.state.count; w++) if (g.state.places.PICKW[w] >= 0) mine.push(g.state.places.PICKW[w]);
    const was = mine.map(p => [P.SCALE[p], P.FAINT[p], P.KIND[p]]); g.show(thing('large', 'blue', near ? -0.78 : 0.8, 1, 0.3), ribbons); return { g, P, mine, was }; };
  test('on its way to another thing, paint keeps its size, its strength and its colour for as long as it is seen', () => { const t = went(false), { g, P, mine, was } = t; let looked = 0, most = [0, 0], turned = 0, arrived = 0;
    for (let i = 0; i < 400; i++) { g.step(1 / 60); mine.forEach((p, n) => { if (!(P.LONG[p] > 0)) { if (P.WELL[p] >= 0) arrived++; return; } if (P.SEEN[p] < 0.25) return; looked++; most[0] = Math.max(most[0], Math.abs(P.SCALE[p] - was[n][0])); most[1] = Math.max(most[1], Math.abs(P.FAINT[p] - was[n][1])); if (P.TURN[p] < 0.97) turned++; }); }
    assert.ok(looked > 500 && arrived > 0, 'too little was looked at (' + looked + '): this tests nothing'); assert.ok(most[0] < 0.03, `still in sight, one was ${most[0].toFixed(3)} another size`); assert.ok(most[1] < 0.03, `still in sight, one was ${most[1].toFixed(3)} another strength`); assert.equal(turned, 0, `still in sight, ${turned} times one had begun to turn colour`);
    for (const p of mine) if (P.WELL[p] >= 0 && !(P.LONG[p] > 0)) { assert.ok(Math.abs(P.SCALE[p] - 1) < 0.02, 'arrived, one is not the size of the thing it is in'); assert.equal(P.TURN[p], 0); } });
  test('given a place close by, with no journey to make, paint comes to its new size over a moment and not at a stroke', () => { const t = went(true), { g, P, mine } = t; let most = 0, last = mine.map(p => P.SCALE[p]), still = 0;
    for (let i = 0; i < 60; i++) { g.step(1 / 60); mine.forEach((p, n) => { if (P.LONG[p] > 0 || P.WELL[p] < 0) return; still++; most = Math.max(most, Math.abs(P.SCALE[p] - last[n])); last[n] = P.SCALE[p]; }); }
    assert.ok(still > 1000, 'none stayed without a journey: this tests nothing'); assert.ok(most < 0.12, `one changed size by ${most.toFixed(3)} in one step`); for (const p of mine) if (P.WELL[p] >= 0 && !(P.LONG[p] > 0)) assert.ok(Math.abs(P.SCALE[p] - 1) < 0.02); }); }

// LEAVING IS ONE THING. Craig, 23 November: "One condition is moving one particle to another point. Another condition is
// moving a particle to no point." A move has two ends, and either may be nothing. Paint that comes FROM a point leaves
// it: it goes out of sight there. Paint that goes TO a point arrives: it comes up there. With both, it travels between,
// unseen. So paint that is to be used again and paint that nobody has a place for go out of sight the same way, by the
// same clock; and paint that has travelled and paint new from the ether come up the same way.
//   (They were two. Paint on a journey went out of sight by how far along its way it was, through one number; paint
//    with nowhere to go, by seconds, through another.)
{ const half = { shapes: [{ id: 'few', entity: 'elsewhere', of: 'paint', whole: true, space: 0.008, spot: R => [R(), R()], at: s => [0.7 + s[0] * 0.3, 0.3 + s[1] * 0.2, 0] }] };
  const goes = (leaves, away) => { const g = make(); g.tune({ pathFade: 1, pathLeaves: leaves }); g.show(scene(...HERE)); play(g, 400); const P = g.state.particles, mine = paint(g).map(([p]) => p); g.show(half, windsFile.settings({ ...WINDS.ribbons, fade: 1, away })); return { g, P, mine }; };
  test('paint to be used again and paint with nowhere to go are out of sight at the same moment', () => { for (const leaves of [0.3, 0.8]) { const { g, P, mine } = goes(leaves, { push: 0 }); let reused = 0, spare = 0;
    for (let i = 1; i <= Math.round(leaves * 60) + 6; i++) { g.step(1 / 60); const a = [], b = []; for (const p of mine) { if (P.GOING[p]) b.push(P.SHOWN[p] * P.SEEN[p]); else if (P.LONG[p] > 0) a.push(P.SHOWN[p] * P.SEEN[p]); }
      reused = a.length; spare = Math.max(spare, b.length); const mean = l => l.reduce((x, y) => x + y, 0) / (l.length || 1); if (a.length && b.length) assert.ok(Math.abs(mean(a) - mean(b)) < 0.06, `${(i / 60).toFixed(2)} s on: paint to be used again is seen ${mean(a).toFixed(2)}, paint with nowhere to go ${mean(b).toFixed(2)}`); }
    assert.ok(reused > 100 && spare > 100, `there were ${reused} to be used again and ${spare} with nowhere to go: this tests nothing`);
    for (const p of mine) if (P.LONG[p] > 0) assert.ok(P.SEEN[p] < 0.02, 'one to be used again is still in sight after the time for leaving'); assert.equal(mine.filter(p => P.GOING[p] && P.SHOWN[p] > 0).length, 0, 'one with nowhere to go is still there'); } });
  test('a way of going may still take its own time: dust is slow', () => { const { g, P, mine } = goes(0.3, { push: 0.27, seconds: 2.5 }); play(g, 60); assert.ok(mine.filter(p => P.GOING[p] && P.SHOWN[p] * P.SEEN[p] > 0.3).length > 100, 'a second on, the dust is gone'); });
  test('how much of a dot is seen never changes at a stroke, whatever becomes of it', () => { const { g, P, mine } = goes(0.3, { push: 0 }); let last = mine.map(p => P.SHOWN[p] * P.SEEN[p]), most = 0;
    for (let i = 0; i < 240; i++) { g.step(1 / 60); mine.forEach((p, n) => { const now = P.SHOWN[p] * P.SEEN[p]; most = Math.max(most, Math.abs(now - last[n])); last[n] = now; }); } assert.ok(most < 0.12, `one changed by ${most.toFixed(2)} in one step`); }); }
