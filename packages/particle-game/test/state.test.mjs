// NOTHING IS HIDDEN: the state is all the game remembers.   node --test packages/particle-game/test/state.test.mjs
// One game is played into the middle of a change of scene and saved. A second game, newly made, is shown the same scene
// and given what was saved. Both are then played on. If anything the game depends on were kept outside its state, the
// second would not have it, and the two would part. They must stay the same to the last digit.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..'), pg = path.join(root, 'playground/demos/particle-game'), ly = path.join(root, 'playground/demos/layers');
const more = eval(fs.readFileSync(path.join(pg, 'tools/check.js'), 'utf8').match(/more = (\[[^\]]+\])/)[1]);
const box = { console, Math, module: undefined }; box.window = box; vm.createContext(box);
vm.runInContext([path.join(pg, 'game.js'), path.join(pg, 'winds.js'), ...more.map(f => path.join(ly, f))].map(f => fs.readFileSync(f, 'utf8').replace(/^'use strict';/, '')).join('\n;\n') +
  '\n;window.__ = { createGame, layersFile, WINDS, windsFile, scenes: [BOAT_LAYERS, landScene(Object.keys(LAND_EMERGENT)), GALAXY_LAYERS] };', box);
const { createGame, layersFile, WINDS, windsFile, scenes } = box.__, palette = layersFile.share(scenes, 64);
// (As a page does that knows its scenes: it says them all first, so how much paint each thing has is settled once.)
const make = () => { const g = createGame(palette.universe, { budget: 12000, nearby: 0.08, sight: 0, path: 6, pathFade: 0.85, pickAtOnce: 1500 }); g.fits(scenes.map(s => ({ shapes: shapes(s) }))); return g; };
const shapes = scene => layersFile.shapes(scene, palette.names), by = id => windsFile.settings(WINDS[id]);
const play = (game, steps) => { for (let i = 0; i < steps; i++) game.step(1 / 60); };
const same = (a, b, when) => { const A = a.state, B = b.state;
  for (const k of ['time', 'swung', 'tick', 'seed', 'stale', 'picking', 'count']) assert.equal(A[k], B[k], `${when}: ${k}`);
  for (const k in A.particles) assert.deepEqual(A.particles[k], B.particles[k], `${when}: the particles' ${k}`);
  for (const k in A.places) if (k !== 'WSEED') assert.deepEqual(A.places[k], B.places[k], `${when}: the places' ${k}`); };

for (const [wind, steps] of [['ribbons', 3], ['rising', 70], ['two_eddies', 200]]) test(`a game saved ${steps} steps into a change by ${wind}, and loaded into another, goes on the same`, () => {
  const one = make(); one.show({ shapes: shapes(scenes[0]) }); play(one, 150);
  one.show({ shapes: shapes(scenes[1]) }, by(wind)); play(one, steps);
  const saved = one.save();
  const two = make(); two.show({ shapes: shapes(scenes[1]) }, by(wind)); two.load(saved);
  same(one, two, 'as loaded');
  play(one, 240); play(two, 240); same(one, two, 'four seconds on');
  // ... and through another change, begun from there in both.
  one.show({ shapes: shapes(scenes[2]) }, by('swirl')); two.show({ shapes: shapes(scenes[2]) }, by('swirl')); play(one, 180); play(two, 180); same(one, two, 'three seconds into the next change');
});
test('the same game played twice is the same', () => { const run = () => { const g = make(); g.show({ shapes: shapes(scenes[0]) }); play(g, 100); g.show({ shapes: shapes(scenes[1]) }, by('rising')); play(g, 200); return g; }; same(run(), run(), 'at the end'); });
test('a wind is not written into the page\'s settings', () => { const g = make(), pages = g.numbers, before = JSON.stringify(pages, (k, v) => typeof v === 'function' ? 'a function' : v);
  g.show({ shapes: shapes(scenes[0]) }, by('rising'));
  assert.equal(JSON.stringify(pages, (k, v) => typeof v === 'function' ? 'a function' : v), before, 'the page\'s settings were changed by the wind');
  assert.equal(typeof g.numbers.pathWait, 'function', 'the change does not have its wind\'s order'); assert.equal(g.numbers.budget, 12000, 'the change does not have the page\'s settings under the wind\'s'); });

// FOUND BY ASTRA, reviewing, 21 November. Each was a way the claim above was not true.
test('a shape shown twice has the same painted dot at every point', () => { const g = make(), s = shapes(scenes[2]);
  g.show({ shapes: s }); const first = g.state.places.WSEED.map(spot => spot[1]); g.show({ shapes: s }); const second = g.state.places.WSEED.map(spot => spot[1]);
  assert.deepEqual(second, first, 'the same shapes, shown again, gave their points other dots'); });
test('what is saved carries its wind, and will not go into another scene', () => {
  const one = make(); one.show({ shapes: shapes(scenes[0]) }); play(one, 120); one.show({ shapes: shapes(scenes[1]) }, by('rising')); play(one, 60); const saved = one.save();
  const two = make(); two.show({ shapes: shapes(scenes[1]) }, by('swirl')); two.load(saved);      // shown by ANOTHER wind: what is saved must bring its own
  play(one, 200); play(two, 200); same(one, two, 'after loading into a game shown by another wind');
  const three = make(); three.show({ shapes: shapes(scenes[2]) }); assert.throws(() => three.load(saved), /another scene/); });
test('a step of no time changes nothing', () => { const g = make(); g.show({ shapes: shapes(scenes[0]) }); play(g, 90); const before = g.save(); g.step(0); g.step(-1); g.step(NaN); const after = g.save();
  for (const k in before.particles) assert.deepEqual(after.particles[k], before.particles[k], k); assert.equal(after.time, before.time); });
// (Every room is taken only if a scene has exactly as many places as the game has rooms. Counts are rounded down, so a
//  thinned scene comes to a little under: here two things that may not be thinned each want exactly all of it.)
test('with no room to spare, no place is given a particle another place holds', () => { const field = (id, space) => ({ id, of: 'paint', whole: true, space, spot: R => [R(), R()], at: s => [s[0] - 0.5 + (id === 'b' ? 0.6 : -0.6), s[1] - 0.5, 0] });
  const small = budget => createGame({ paint: { color: '#ffffff' } }, { budget, spare: 0, nearby: 0.08, path: 6 }), one = (() => { const g = small(100000); g.show({ shapes: [field('a', 1)] }); return 1 / g.state.shapes[0].wanted; })();
  const g = small(600), St = g.state, alive = () => { let n = 0; for (let p = 0; p < g.CAP; p++) if (St.particles.SHOWN[p] > 0) n++; return n; }; let most = 0;
  g.show({ shapes: [field('a', 600 * one)] }); play(g, 200); g.show({ shapes: [field('b', 600 * one)] }, by('ribbons')); for (let i = 0; i < 600; i++) { g.step(1 / 60); if (i % 10 === 0) most = Math.max(most, alive()); }
  assert.equal(most, g.CAP, 'the test did not fill every room, so it shows nothing: there were at most ' + most + ' particles in ' + g.CAP + ' rooms');
  const held = new Map(), shown = alive();
  for (let w = 0; w < St.count; w++) { const p = St.places.PICKW[w]; if (p < 0) continue; assert.ok(!held.has(p), `places ${held.get(p)} and ${w} both hold particle ${p}`); held.set(p, w); assert.equal(St.particles.WELL[p], w, `place ${w} holds particle ${p}, which says it is at ${St.particles.WELL[p]}`); }
  assert.ok(shown <= g.CAP); });
