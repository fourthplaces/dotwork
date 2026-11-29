// WHAT A THING IS INSIDE HAS A NAME.   node --test packages/particle-game/test/forms.test.mjs
// See "What is the same is left as it is" in docs/engine.md.
//   A shape may say what it is inside ("inside": a name). A thing that is in the next scene too, whose shapes say the
//   same names and have as many points, is left exactly as it stands: only its frame is given somewhere to go.
//   Layers name what they make by what it is made from: everything the layer says but where it stands.
// It was "the very same object": the game left a shape alone only if the scene handed it the identical thing. The same
// thing said twice was made again, and behaved otherwise (a place on a running line began afresh). Astra, reviewing,
// 22 November. And each beat of a story says its layers afresh: so at every tap, every place of the scene was made
// again, nine layers in eleven for nothing. That was the tap that held the picture still.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..'), demos = path.join(root, 'playground/demos');
const box = { console, Math, module: undefined }; box.window = box; vm.createContext(box);
const files = ['particle-game/game.js', 'particle-game/winds.js', 'particle-game/layers.js', ...['paintings', 'paintings-starry', 'paintings-land', 'paintings-hill', 'paintings-galaxy', 'paintings-bird', 'paintings-bird-side', 'paintings-boat-views', 'boat-scene', 'land-scene'].map(n => 'layers/' + n + '.js'), 'spread/cast.js', 'spread/river.js'];
vm.runInContext(files.map(f => fs.readFileSync(path.join(demos, f), 'utf8').replace(/^'use strict';/, '')).join('\n;\n') + '\n;window.__ = { createGame, layersFile, WINDS, windsFile, RIVER };', box);
const { createGame, layersFile, WINDS, windsFile, RIVER } = box.__, beats = RIVER.beats, palette = layersFile.share(beats.map(b => b.scene), 64);
const made = beats.map(b => layersFile.scene({ ...b.scene, apart: 1.6 }, palette.names));
const make = () => { const g = createGame(palette.universe, { budget: 30000, nearby: 0.08, sight: 0, path: 6, pathFade: 0.85, pickAtOnce: 5000 }); g.amount = 2.5; g.closeness = 0.2; g.wandering = 0.3; g.fits(made); return g; };
const play = (g, n) => { for (let i = 0; i < n; i++) g.step(1 / 60); };
const byId = scene => new Map(scene.shapes.map(s => [s.id, s]));
// (A seeded chance, for asking a shape for some of its points.)
const chance = seed => () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;

test('every shape a layer makes says what it is inside', () => { for (const scene of made) for (const s of scene.shapes) assert.equal(typeof s.inside, 'string', `the shape ${s.id} does not say`); });

// The mountains go by: from one valley beat to the next a hill or a tree is said the same but for where it stands.
test('a layer said the same but for where it stands is the same inside, and one that is another picture is not', () => { let same = 0, other = 0;
  for (let n = 1; n < beats.length; n++) { const was = byId(made[n - 1]), saidWas = new Map(beats[n - 1].scene.layers.map(l => [l.id, l]));
    for (const l of beats[n].scene.layers) { const o = saidWas.get(l.id); if (!o) continue; const rest = ({ at, takes, ...more }) => JSON.stringify(more, (k, v) => typeof v === 'function' ? 'fn' : k === 'painting' ? v && v.picture : v);
      const alike = rest(o) === rest(l), alone = ![].concat(l.under || [], l.on || []).length;
      for (const s of made[n].shapes) { if (s.entity !== (l.entity ?? l.id)) continue; const t = was.get(s.id); if (!t) continue;
        if (alike && alone) { same++; assert.equal(s.inside, t.inside, `beat ${n} to ${n + 1}: ${s.id} is said the same but for where it stands, and is named otherwise`); }
        if (l.painting !== o.painting || l.as !== o.as) { other++; assert.notEqual(s.inside, t.inside, `beat ${n} to ${n + 1}: ${s.id} is another picture under the same name`); } } } }
  assert.ok(same > 20 && other > 5, `this looked at only ${same} that are the same and ${other} that are not`); });

// The name must be true: what is named alike must BE alike, point for point, or the game would leave standing what should move.
test('shapes with the same name are the same inside, point for point', () => { const seen = new Map(); let pairs = 0, worst = 0;
  for (const scene of made) for (const s of scene.shapes) { const t = seen.get(s.inside); if (!t) { seen.set(s.inside, s); continue; } if (t === s) continue; pairs++;
    for (const when of [0, 1.7]) { const R = chance(7), Q = chance(7); for (let q = 0; q < 60; q++) { const a = s.at(s.spot(R, q), when, [when, when * 0.7]), b = t.at(t.spot(Q, q), when, [when, when * 0.7]);
      for (let k = 0; k < 4; k++) worst = Math.max(worst, Math.abs((a[k] || 0) - (b[k] || 0))); } } }
  assert.ok(worst < 1e-9, `two shapes named alike are ${worst} apart at some point`); });
test('a layer that makes way for another is not named alike when either has moved', () => { let looked = 0;
  for (let n = 1; n < beats.length; n++) { const was = byId(made[n - 1]), saidWas = new Map(beats[n - 1].scene.layers.map(l => [l.id, l]));
    for (const l of beats[n].scene.layers) { const o = saidWas.get(l.id); if (!o || !l.under || JSON.stringify(o.at) === JSON.stringify(l.at)) continue;
      for (const s of made[n].shapes) if (s.entity === (l.entity ?? l.id) && was.has(s.id)) { looked++; assert.notEqual(s.inside, was.get(s.id).inside, `beat ${n} to ${n + 1}: ${s.id} stands elsewhere by the river and is named as before`); } } }
  assert.ok(looked > 5, 'no layer that makes way for another moved: this tests nothing'); });
// (What is kept about a painting's lines is true only while the lines are as they were: so once given, they are fixed.)
test('lines once given to a layer cannot be changed after', () => { let looked = 0;
  for (const b of beats) for (const l of b.scene.layers) if (l.arrows && l.arrows.length) { looked++; assert.ok(Object.isFrozen(l.arrows) && Object.isFrozen(l.arrows[0]), `the lines of ${l.id} may still be changed`); }
  assert.ok(looked > 5); });

// (Astra, 22 November: a layer that lies back, set down elsewhere, was named as before and was not the same inside by
//  0.07: where it stands goes into how its depth is seen. So only a layer that stands upright is named without its place.)
{ const hill = beats[0].scene.layers.find(l => l.lies && !l.under) || { ...beats[0].scene.layers.find(l => l.lies), under: undefined }, tree = beats[0].scene.layers.find(l => !l.lies && !l.under && !l.on && l.id !== 'sky');
  const alone = (l, at) => layersFile.scene({ wide: beats[0].scene.wide, layers: [{ ...l, id: 'one', entity: undefined, at }] }, palette.names).shapes;
  const apart = (a, b) => { let worst = 0; a.forEach((s, n) => { const t = b[n], R = chance(3), Q = chance(3); for (let q = 0; q < 80; q++) { const u = s.at(s.spot(R, q), 0, [0, 0]), v = t.at(t.spot(Q, q), 0, [0, 0]); for (let k = 0; k < 4; k++) worst = Math.max(worst, Math.abs((u[k] || 0) - (v[k] || 0))); } }); return worst; };
  test('a layer that lies back, set down elsewhere, is not named as it was', () => { const a = alone(hill, [0, 0]), b = alone(hill, [1, 0]); assert.ok(a.length && a.length === b.length);
    a.forEach((s, n) => { if (s.inside === b[n].inside) assert.ok(apart([s], [b[n]]) < 1e-9, `${s.id} is named alike in two places and is ${apart([s], [b[n]])} apart inside`); });
    assert.ok(a.every((s, n) => s.inside !== b[n].inside), 'it is named alike in two places'); });
  test('a layer that stands upright, set down elsewhere, is named as it was, and is the same inside', () => { const a = alone(tree, [0, 0]), b = alone(tree, [1, 0.3]); assert.ok(a.length && a.every((s, n) => s.inside === b[n].inside), 'it is named otherwise'); assert.ok(apart(a, b) < 1e-9, 'it is ' + apart(a, b) + ' apart inside'); }); }
test('lines given already half fixed are fixed all the way down', () => { const l = beats[0].scene.layers.find(l => l.arrows && l.arrows.length && l.arrows[0].path), lines = Object.freeze(l.arrows.map(a => ({ ...a, path: a.path.map(p => [...p]) })));
  layersFile.scene({ wide: beats[0].scene.wide, layers: [{ ...l, id: 'two', under: undefined, on: undefined, arrows: lines }] }, palette.names); assert.ok(Object.isFrozen(lines[0]) && Object.isFrozen(lines[0].path) && Object.isFrozen(lines[0].path[0]), 'a line inside it may still be moved'); });

// THE GAME: what is named alike is left as it stands.
const stoodAt = n => { const g = make(); g.show(made[n - 1], windsFile.settings(WINDS.rising)); play(g, 240); g.show(made[n], windsFile.settings(WINDS[beats[n].by] || WINDS.ribbons));
  // (those that may rightly be made again: the boat and the gull, who are another picture or another size; and the hills, which make way for the river and have moved by it)
  const may = g.state.shapes.filter(s => /^(boat|her|hill_)/.test(s.entity)).reduce((sum, s) => sum + s.points, 0); return { ...g.tally(), may }; };
test('at a tap in the valley or on the sea, all but the boat, the gull and the hills by the river is left as it stands', () => { for (const n of [1, 2, 3, 4, 5, 7]) { const t = stoodAt(n);
  assert.ok(t.stood >= t.points - t.may, `tap ${n} to ${n + 1}: ${t.stood} of ${t.points} places stood, and ${t.may} are the boat's, the gull's and the hills'`); assert.ok(t.stood > 0.3 * t.points); } });
test('at the tap from the valley to the sea, where all is another picture, none do', () => { const t = stoodAt(6); assert.ok(t.stood < 0.05 * t.points, `${t.stood} of ${t.points} places stood`); });

// The same thing SAID TWICE is the same thing: a copy behaves as the object it was copied from.
{ const stream = more => ({ id: 'water', entity: 'boat', form: 'a', of: 'paint', whole: true, space: 0.01, arrow: { speed: 0.05 }, spot: R => [R(), R()], at: s => [s[0] - 0.5, (s[1] - 0.5) * 0.2, 0], ...more });
  const small = () => createGame({ paint: { color: '#ffffff' } }, { budget: 4000, nearby: 0.08, sight: 0, path: 6 });
  const along = g => [...g.state.places.WU], shown = (first, second) => { const g = small(); g.show({ shapes: [first] }); play(g, 200); const was = along(g); g.show({ shapes: [second] }); return { was, now: along(g), stood: g.tally().stood, points: g.tally().points }; };
  test('a shape that says what it is inside, said again as a copy, is left as it stands', () => { const one = stream({ inside: 'the stream' }), r = shown(one, { ...one });
    assert.equal(r.stood, r.points); assert.deepEqual(r.now, r.was); });
  test('... and so is the very same object: there is one rule, not two', () => { const one = stream({ inside: 'the stream' }), r = shown(one, one); assert.equal(r.stood, r.points); assert.deepEqual(r.now, r.was); });
  test('a shape that does not say what it is inside is made again, the same object or a copy', () => { const one = stream({ form: undefined }), a = shown(one, one), b = shown(one, { ...one });
    assert.equal(a.stood, 0); assert.equal(b.stood, 0); assert.deepEqual(a.now, b.now); });
  test('named alike but with another count of points, it is made again', () => { const one = stream({ inside: 'the stream' }), r = shown(one, { ...one, space: 0.02 }); assert.equal(r.stood, 0); }); }
