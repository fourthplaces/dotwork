// PAINT THAT RUNS ALONG A LINE.   node --test packages/particle-game/test/lines.test.mjs
// Two things found on 21 November, each held here:
//   - paint past the end of a line was put in a row across its start;
//   - every stroke started again at the start of its line, so the start filled with what was painted at the end.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..'), pg = path.join(root, 'playground/demos/particle-game'), ly = path.join(root, 'playground/demos/layers');
const more = eval(fs.readFileSync(path.join(pg, 'tools/check.js'), 'utf8').match(/more = (\[[^\]]+\])/)[1]);
const box = { console, Math, module: undefined }; box.window = box; vm.createContext(box);
vm.runInContext([path.join(pg, 'game.js'), ...more.map(f => path.join(ly, f))].map(f => fs.readFileSync(f, 'utf8').replace(/^'use strict';/, '')).join('\n;\n') +
  '\n;window.__ = { createGame, layersFile, scenes: { boat: BOAT_LAYERS_STARRY, land: landScene(Object.keys(LAND_EMERGENT)), galaxy: GALAXY_LAYERS, maple: MAPLE_LAYERS } };', box);
const { createGame, layersFile, scenes } = box.__, palette = layersFile.share(Object.values(scenes), 64);
const shown = (name, budget = 48000) => { const game = createGame(palette.universe, { budget }); game.amount = 2.5; game.show({ shapes: layersFile.shapes({ ...scenes[name], apart: 1.6 }, palette.names) }); return game; };
const tenths = (St, s) => { const t = new Array(10).fill(0); for (let w = s.first; w < s.first + s.points; w++) t[Math.min(9, Math.floor(St.places.WU[w] * 10))]++; return t; };

test('no line has its paint piled on its first point', () => { for (const name of Object.keys(scenes)) { const St = shown(name).state;
  for (const s of St.shapes) { if (!s.arrow || s.points < 500) continue; let at = 0; for (let w = s.first; w < s.first + s.points; w++) if (St.places.WU[w] === 0) at++;
    assert.ok(at <= 0.01 * s.points, `${name}, ${s.name} (${s.id}): ${at} of its ${s.points} places are exactly at the start of its line`); } } });

test('the galaxy keeps the shape it was painted in while its strokes run', () => { const game = shown('galaxy', 14000), St = game.state, arms = St.shapes.filter(s => s.arrow && s.arrow.run);
  assert.ok(arms.length >= 2, 'the galaxy\'s arms do not say how far their strokes run');
  const painted = arms.map(s => tenths(St, s)); for (let i = 0; i < 45 * 60; i++) game.step(1 / 60);      // longer than a place takes to run a whole arm
  arms.forEach((s, k) => { const now = tenths(St, s), was = painted[k];
    assert.ok(now[0] <= was[0] * 1.1, `${s.id}: the start of the line has filled: ${now[0]} places where ${was[0]} were painted`);
    const smooth = was.map((v, n) => (was[Math.max(0, n - 1)] + v + was[Math.min(9, n + 1)]) / 3);
    for (let n = 1; n < 9; n++) assert.ok(now[n] > 0.6 * smooth[n] && now[n] < 1.6 * smooth[n], `${s.id}: tenth ${n + 1} of the line holds ${now[n]} places; as painted, about ${Math.round(smooth[n])} (now ${now}; painted ${was})`); }); });

// A THING WITH VERSIONS (21 November). One thing, several pictures of it; shown as another, it is the same particles.
test('a thing shown as another version, at another size, in another scene, is the same particles', () => {
  const BIRDS = box.BIRDS || vm.runInContext('BIRDS', box), wings = (angle, pace) => [{ part: 'left', about: [0.451, 0.52], angle, pace }, { part: 'right', about: [0.549, 0.52], angle: -angle, pace }];
  const her = { id: 'her', density: 4, paint: { size: 0.14 }, versions: { resting: { painting: BIRDS.flat, swing: wings(0.3, 0.3), still: true }, flying: { painting: BIRDS.starry, swing: wings(0.6, 1) } } };
  const withHer = (scene, as, size, at) => ({ ...scene, layers: [...scene.layers.filter(l => !/^bird/.test(l.id)), { ...her, as, size, at, depth: 0 }] });
  const a = withHer(scenes.maple, 'resting', 0.12, [0.4, -0.3]), b = withHer(scenes.maple, 'flying', 0.2, [0, -0.6]), c = withHer(scenes.boat, 'flying', 0.1, [0.5, -0.3]);
  const pal = layersFile.share([a, b, c], 64), game = createGame(pal.universe, { budget: 20000 }), St = game.state;
  const hers = () => { const mine = new Set(); for (const s of St.shapes) if (String(s.id).startsWith('her')) for (let w = s.first; w < s.first + s.points; w++) if (St.places.PICKW[w] >= 0) mine.add(St.places.PICKW[w]); return mine; };
  const show = scene => { game.show({ shapes: layersFile.shapes({ ...scene, apart: 1.6 }, pal.names) }); for (let i = 0; i < 120; i++) game.step(1 / 60); return hers(); };
  const first = show(a); assert.ok(first.size > 100, 'she has too few particles to tell: ' + first.size);
  for (const [scene, what] of [[b, 'as another version, larger'], [c, 'in another scene, smaller']]) { const now = show(scene);
    assert.equal(now.size, first.size, `shown ${what}, she has ${now.size} particles where she had ${first.size}`);
    let same = 0; for (const p of now) if (first.has(p)) same++; assert.equal(same, first.size, `shown ${what}, only ${same} of her ${first.size} particles are the ones she had`); }
  assert.throws(() => layersFile.shapes({ ...withHer(scenes.maple, 'swimming', 0.1, [0, 0]), apart: 1.6 }, pal.names), /no version called swimming/); });

// WHICH WAY A THING FACES (21 November). Facing the other way is the same thing turned half round about its own upright:
// every point of it is where it was, mirrored about the thing's middle. Nothing else about it changes.
test('a thing facing the other way is the same thing, mirrored about its own middle', () => {
  const BIRDS = vm.runInContext('BIRDS', box), base = { id: 'her', painting: BIRDS.starry, density: 4, size: 0.2, at: [0.3, -0.2], depth: 0 };
  const scene = faces => ({ wide: 2.4, layers: [{ ...base, ...(faces ? { faces } : {}) }] }), pal = layersFile.share([scene()], 16);
  const places = faces => { const game = createGame(pal.universe, { budget: 4000 }); game.show({ shapes: layersFile.shapes(scene(faces), pal.names) }); const W = game.state.places; return { x: [...W.WX], y: [...W.WY], kind: [...W.WKIND] }; };
  const right = places('right'), none = places(), left = places('left');
  assert.deepEqual(none, right, 'a thing that does not say faces as its picture does: to the right');
  assert.equal(left.x.length, right.x.length); assert.deepEqual(left.kind, right.kind, 'facing the other way changed its colours');
  let worst = 0; for (let n = 0; n < right.x.length; n++) worst = Math.max(worst, Math.abs(left.x[n] - (2 * 0.3 - right.x[n])), Math.abs(left.y[n] - right.y[n]));
  assert.ok(worst < 0.01, 'facing left is not facing right mirrored about its middle: off by as much as ' + worst.toFixed(4)); });

// A THING THAT BECOMES ANOTHER PICTURE (21 November). Its particles take places near them; they do not keep their points.
// A thing that only moves keeps its points.
test('turned to face the other way, a thing\'s particles shift to places near them; moved, they keep their points', () => {
  const side = vm.runInContext('typeof BIRDS_SIDE === "undefined" ? null : BIRDS_SIDE', box); const BIRDS = vm.runInContext('BIRDS', box), painting = side ? side.starry : BIRDS.starry;
  const her = (faces, at) => ({ wide: 2.4, layers: [{ id: 'her', painting, density: 4, size: 0.4, at, depth: 0, faces }] }), pal = layersFile.share([her('right', [0, 0])], 16);
  const game = createGame(pal.universe, { budget: 4000, path: 0 }), St = game.state, P = St.particles;
  const show = scene => game.show({ shapes: layersFile.shapes(scene, pal.names) }), settle = () => { for (let i = 0; i < 240; i++) game.step(1 / 60); };
  const holders = () => { const m = new Map(); for (let w = 0; w < St.count; w++) if (St.places.PICKW[w] >= 0) m.set(St.places.PICKW[w], w); return m; };
  // How far, on average, a particle is from the place it has just been given: as a share of how wide the thing is.
  const farNow = () => { let sum = 0, n = 0; for (const [p, w] of holders()) { sum += Math.hypot(P.X[p] - St.places.WX[w], P.Y[p] - St.places.WY[w]); n++; } return sum / n / (2.4 * 0.4); };
  show(her('right', [0, 0])); settle(); const before = holders(); assert.ok(before.size > 300, 'too few particles to tell: ' + before.size);
  // 1. She only moves: every particle keeps its own point of her.
  show(her('right', [0.5, 0.2])); const moved = holders(); let same = 0; for (const [p, w] of before) if (moved.get(p) === w) same++;
  assert.equal(same, before.size, 'moved, only ' + same + ' of her ' + before.size + ' particles kept their points'); settle();
  // 2. She turns to face left: every particle stays with her, and is given a place near it.
  show(her('left', [0.5, 0.2])); const turned = holders(), far = farNow(); let kept = 0; for (const p of moved.keys()) if (turned.has(p)) kept++;
  assert.equal(kept, moved.size, 'turned, only ' + kept + ' of her ' + moved.size + ' particles stayed with her');
  assert.ok(far < 0.12, 'turned, her particles are given places ' + far.toFixed(3) + ' of her width away on average: they have not shifted, they have crossed over');
  // 3. One of her particles astray, far off, as one still on its way in would be: the rest are paired as well as before.
  settle(); const stray = [...holders().keys()][0]; P.X[stray] += 3; P.Y[stray] -= 2;
  show(her('right', [0.5, 0.2])); const far2 = farNow(), without = (far2 * holders().size - Math.hypot(3, 2) / (2.4 * 0.4)) / (holders().size - 1);
  assert.ok(without < 0.12, 'with one particle astray, the rest are given places ' + without.toFixed(3) + ' of her width away on average: one stray stretched the whole pairing'); });

// A THING THAT STANDS ON ANOTHER (22 November). On a river that lies back, a boat is as far off as the river is where the
// boat's foot is: in front of all the river behind it, and behind the river that is nearer us.
test('a thing standing on a layer that lies back is in front of what is behind it there, wherever on it it stands', () => {
  const BIRDS = vm.runInContext('BIRDS', box), land = scenes.land, river = land.layers.find(l => l.id === 'river'); assert.ok(river && river.lies, 'the land has no river that lies back');
  for (const y of [0.25, 0.5, 0.75]) { const thing = { id: 'thing', painting: BIRDS.starry, density: 4, size: 0.2, at: [0.05, y], on: 'river' };
    const scene = { ...land, apart: 1.6, layers: [...land.layers, thing] }, pal = layersFile.share([scene], 64), game = createGame(pal.universe, { budget: 30000 }); game.show({ shapes: layersFile.shapes(scene, pal.names) });
    const St = game.state, W = St.places, of = id => { const out = []; for (const s of St.shapes) if (String(s.id).split('~')[0] === id) for (let w = s.first; w < s.first + s.points; w++) out.push(w); return out; };
    const mine = of('thing'), water = of('river'); assert.ok(mine.length > 50 && water.length > 500);
    // (on the page, a place is at its position less what its depth has made of it: the same measure the layers use)
    const page = w => W.WY[w] * 4.2 / (4.2 + W.WZ[w]), depth = mine.reduce((sum, w) => sum + W.WZ[w], 0) / mine.length, foot = Math.max(...mine.map(page));
    let behind = 0, hidden = 0; for (const w of water) if (page(w) < foot - 0.03) { behind++; if (W.WZ[w] < depth) hidden++; }
    assert.ok(behind > 20, 'no river behind the thing at ' + y); assert.ok(hidden <= 0.02 * behind, `standing at ${y}, ${hidden} of the ${behind} places of the river behind it are nearer us than it is, and would be painted over it`); } });

// FOUND BY ASTRA, reviewing, 22 November. A layer's shapes are built at the size the layer is GOING to, and said inside
// its frame. Whatever in them was measured on the page (how much a wing's tip lags, how far a stroke slides) was then
// another share of the layer at another size: so told to grow, a layer changed inside at once, before its frame had
// grown at all. Now an entity that says its own size ("paint": { size }) has every length inside it as a share of it.
test('a layer told to grow is the same inside at the moment it is told', () => {
  const BIRDS = vm.runInContext('BIRDS', box), bird = size => ({ wide: 2.4, layers: [{ id: 'her', density: 4, paint: { size: 0.2 }, painting: BIRDS.starry, size, at: [0, 0], depth: 0,
    swing: [{ part: 'left', about: [0.451, 0.52], angle: 0.6, pace: 1, lag: 0.25 }, { part: 'right', about: [0.549, 0.52], angle: -0.6, pace: 1, lag: 0.25 }] }] });
  const small = bird(0.1), large = bird(0.3), pal = layersFile.share([small, large], 64), game = createGame(pal.universe, { budget: 10000 }), St = game.state;
  game.show(layersFile.scene(small, pal.names)); for (let i = 0; i < 90; i++) game.step(1 / 60);
  const x = St.places.WX.slice(), y = St.places.WY.slice(), size = St.entities.her.size; game.show(layersFile.scene(large, pal.names));
  assert.equal(St.entities.her.size, size, 'her frame grew at once'); assert.ok(Math.abs(St.entities.her.tscale - 0.3 / 0.2) < 1e-9 && Math.abs(St.entities.her.scale - 0.1 / 0.2) < 1e-9, 'the game is not told what share of her own size she is shown at'); let most = 0; for (let w = 0; w < St.count; w++) most = Math.max(most, Math.hypot(St.places.WX[w] - x[w], St.places.WY[w] - y[w]));
  assert.ok(most < 0.002 * size / 0.1, `with no time gone by, a place in her leapt ${most.toFixed(4)} (she is ${(size * 2.4).toFixed(2)} wide)`); });

// THE SAME HILL, THE SAME DOTS. Craig, 22 November, of the land going by: "I'm talking about the landscape as hills are
// transitioning from one scene to the next. Literally same hill. Same dot." And: "There's SOMETHING there that doesn't
// justify a flash. It just smells a bit funny."
// A hill sinks behind the river where the river's paint is ("under"). Which of its dabs are there was worked out for
// where the hill was GOING, while it was still where it was: so at the tap hundreds of its places leapt in depth, by
// most of a unit, and its dots chased them, changing size and darkness as they went.
// Now it is asked of where each dab is, at that moment. So: at the tap nothing leaps; and when the hill has arrived,
// its places are where a hill shown there from the first has them.
test('a hill that slides past the river is the same hill: no place of it leaps at the tap, and it arrives as a hill shown there', () => {
  const land = scenes.land, slid = { ...land, layers: land.layers.map(l => /^hill_/.test(l.id) ? { ...l, at: [l.at[0] - 0.25, l.at[1]] } : l) }, pal = layersFile.share([land, slid], 64);
  const made = sc => layersFile.scene({ ...sc, apart: 1.6 }, pal.names), game = createGame(pal.universe, { budget: 12000 }), St = game.state, play = (g, n) => { for (let i = 0; i < n; i++) g.step(1 / 60); };
  const hills = g => g.state.shapes.filter(s => /^hill_/.test(String(s.id)));
  game.show(made(land)); play(game, 200); const rows = s => ['WX', 'WY', 'WZ'].map(k => St.places[k].slice(s.first, s.first + s.points)), was = new Map(hills(game).map(s => [s.id, rows(s)]));
  game.show(made(slid)); let leapt = 0, most = 0, n = 0, aside = 0, widest = 0;
  for (const s of hills(game)) { const [x, y, z] = was.get(s.id); for (let q = 0; q < s.points; q++) { n++; const d = Math.abs(St.places.WZ[s.first + q] - z[q]), across = Math.hypot(St.places.WX[s.first + q] - x[q], St.places.WY[s.first + q] - y[q]); if (d > 0.05) leapt++; most = Math.max(most, d); if (across > 0.001) aside++; widest = Math.max(widest, across); } }
  assert.ok(n > 2000, 'too few places on the hills for the test to show anything: ' + n);
  assert.equal(leapt, 0, `at the tap ${leapt} of the hills' ${n} places leapt in depth, by as much as ${most.toFixed(2)}`);
  // (ACROSS THE PAGE TOO. A hill lies back, and each of its points was spread out by how deep that point is, while its
  //  frame was placed by one depth for the whole of it: so where it was GOING changed the shape of its inside, and at
  //  the tap nearly every place of it leapt sideways. Found by Astra, 22 November; this test looked only at depth.)
  assert.equal(aside, 0, `at the tap ${aside} of the hills' ${n} places leapt across the page, by as much as ${widest.toFixed(3)}`);
  // ... and on the way they change side of the river one at a time, as each comes to its edge: never many in one step.
  let together = 0; for (let i = 0; i < 300; i++) { const z = St.places.WZ.slice(); game.step(1 / 60); let now = 0; for (const s of hills(game)) for (let w = s.first; w < s.first + s.points; w++) if (Math.abs(St.places.WZ[w] - z[w]) > 0.05) now++; together = Math.max(together, now); }
  assert.ok(together < 0.02 * n, `in one step, ${together} of the hills' ${n} places changed depth together`);
  const fresh = createGame(pal.universe, { budget: 12000 }); fresh.show(made(slid)); play(fresh, 500); play(game, 200); let off = 0, far = 0;
  for (const s of hills(game)) { const t = fresh.state.shapes.find(x => x.id === s.id); for (let q = 0; q < Math.min(s.points, t.points); q++) if (Math.abs(St.places.WZ[s.first + q] - fresh.state.places.WZ[t.first + q]) > 0.05) off++; far++; }
  assert.ok(off < 0.01 * n, `arrived, ${off} of its places are at another depth than those of a hill shown there from the first`); });
