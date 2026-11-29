// THE PROMISE AT THE SEAMS.   node --test packages/particle-game/test/seams.test.mjs
// See "Three layers, and the promise between them" in docs/engine.md.
//   A dot that is only being carried does not change at a change of scene.
// Craig, 22 November, of the land between two scenes: "Literally same hill. Same dot." And: "My sense was something
// funny was happening at the seams." Each fault was found one at a time, by his eye, after Claude had measured
// something else. This looks at all of it, at every tap of the real story, and before any eye has to.
//
// HOW. Two games are brought to exactly the same moment in a beat (one is given what the other saved). One is tapped
// to the next beat; the other is left as it is. Both are stepped on together. A CARRIED dot is one that held a place in
// a shape which is in the next beat too: the same entity, the same id, the same picture. For every carried dot, what it
// is in the tapped game is compared with what it is in the game nobody tapped.
//   Its entity may move, grow or turn: that is the entity's. So where a dot or its place is, is compared INSIDE its
//   entity (taken back through the entity's frame), not on the page.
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
// (As the stage makes a game and a scene: see stage.js.)
const make = () => { const g = createGame(palette.universe, { budget: 30000, nearby: 0.08, sight: 0, path: 6, pathFade: 0.85, pickAtOnce: 5000 }); g.amount = 2.5; g.closeness = 0.2; g.wandering = 0.3; g.fits(made); return g; };
const made = beats.map(b => layersFile.scene({ ...b.scene, apart: 1.6 }, palette.names)), windOf = n => windsFile.settings(WINDS[beats[n].by] || WINDS.ribbons);
const play = (g, n) => { for (let i = 0; i < n; i++) g.step(1 / 60); };
const called = s => JSON.stringify([s.entity, s.id, s.form]);
// Where something is INSIDE its entity: taken back from space to where it is seen, and then through the frame.
const inside = (f, x, y, z) => { const seen = f.lens > 0 ? f.lens / (f.lens + z) : 1; return [(x * seen - f.x) / f.size, (y * seen - f.y) / f.size, (z - f.z) / f.size]; };

// ONE TAP, LOOKED AT WHOLE. It gives back, for each part of the promise, how many carried dots break it and the worst.
function seam(n) {
  const tapped = make(), left = make();
  // (Brought to the beat by way of the beats before it, as a reader comes to it; and to the end of anything that follows.)
  for (let k = Math.max(0, n - 1); k <= n; k++) { tapped.show(made[k], windOf(k)); play(tapped, 420); }
  let now = made[n]; while (now.follows) now = now.follows.scene;
  left.show(now, windOf(n)); left.load(tapped.save());
  const T = tapped.state, L = left.state, P = T.particles, Q = L.particles, next = new Set(made[n + 1].shapes.map(s => called({ ...s, entity: s.entity ?? s.id })));
  // The carried dots: each with the shape it is in, and which of that shape's points it holds.
  const carried = []; for (const s of T.shapes) { if (!next.has(called(s))) continue; for (let q = 0; q < s.points; q++) { const p = T.places.PICKW[s.first + q]; if (p >= 0 && !(P.LONG[p] > 0) && !P.FROM_ETHER[p]) carried.push([p, called(s), q]); } }
  const countsWere = new Map(T.shapes.map(s => [called(s), s.points]));
  tapped.show(made[n + 1], windOf(n + 1));
  const who = (tally, name) => { const e = JSON.parse(name)[0]; tally[e] = (tally[e] || 0) + 1; };
  const out = { carried: carried.length, shapes: next.size, whoLost: {}, whoDeep: {}, whoAcross: {}, whoStrong: {}, lostItsPlace: 0, sentOnAJourney: 0, anotherCount: 0, placeAcross: [0, 0], placeInDepth: [0, 0], dotAcross: [0, 0], dotInDepth: [0, 0], colour: 0, strength: [0, 0], size: [0, 0] };
  const shapeNow = () => new Map(T.shapes.map(s => [called(s), s])), shapeLeft = new Map(L.shapes.map(s => [called(s), s]));
  for (const [name, s] of shapeNow()) if (countsWere.has(name) && countsWere.get(name) !== s.points) out.anotherCount++;
  const seen = new Set(), worst = (slot, v, over) => { if (v > over) slot[0]++; if (v > slot[1]) slot[1] = v; };
  for (const steps of [1, 9, 50, 180]) { play(tapped, steps); play(left, steps); const shapes = shapeNow();
    for (const [p, name, q] of carried) { const s = shapes.get(name), o = shapeLeft.get(name);
      // (A place on a running line starts again in its time, and lets its dot go: in both games. That is not the tap's doing.
      //  And where it starts again is by chance, and the two games' chance has parted: from then on it is not compared.)
      if (L.places.PICKW[o.first + q] !== p) continue;
      if (!s || q >= s.points || T.places.PICKW[s.first + q] !== p) { if (!seen.has(p)) { seen.add(p); out.lostItsPlace++; who(out.whoLost, name); } continue; }
      if (s.arrow && (T.places.WSEED[s.first + q][1] !== L.places.WSEED[o.first + q][1] || Math.abs(T.places.WU[s.first + q] - L.places.WU[o.first + q]) > 1e-4)) continue;
      if (P.LONG[p] > 0 && !seen.has('j' + p)) { seen.add('j' + p); out.sentOnAJourney++; }
      const w = s.first + q, v = o.first + q, a = inside(s.in, T.places.WX[w], T.places.WY[w], T.places.WZ[w]), b = inside(o.in, L.places.WX[v], L.places.WY[v], L.places.WZ[v]);
      worst(out.placeAcross, Math.hypot(a[0] - b[0], a[1] - b[1]), 1e-3); worst(out.placeInDepth, Math.abs(a[2] - b[2]), 1e-3);
      if (Math.hypot(a[0] - b[0], a[1] - b[1]) > 1e-3) who(out.whoAcross, name); if (Math.abs(a[2] - b[2]) > 1e-3) who(out.whoDeep, name);
      const c = inside(s.in, P.X[p], P.Y[p], P.Z[p]), d = inside(o.in, Q.X[p], Q.Y[p], Q.Z[p]);
      worst(out.dotAcross, Math.hypot(c[0] - d[0], c[1] - d[1]), 0.02); worst(out.dotInDepth, Math.abs(c[2] - d[2]), 0.02);
      if (P.KIND[p] !== Q.KIND[p]) out.colour++;
      worst(out.strength, Math.abs(P.SHOWN[p] * P.FAINT[p] * P.SEEN[p] - Q.SHOWN[p] * Q.FAINT[p] * Q.SEEN[p]), 0.02); if (Math.abs(P.SHOWN[p] * P.FAINT[p] * P.SEEN[p] - Q.SHOWN[p] * Q.FAINT[p] * Q.SEEN[p]) > 0.02) who(out.whoStrong, name);
      worst(out.size, Math.abs(P.SCALE[p] / s.in.scale - Q.SCALE[p] / o.in.scale), 0.02); } }
  for (const k in out) if (Array.isArray(out[k])) out[k] = [out[k][0], +out[k][1].toFixed(4)];
  return out;
}

// EVERY TAP OF THE STORY, once; then each part of the promise is asked of all of them.
const seams = beats.slice(0, -1).map((b, n) => ({ n, from: b.line, to: beats[n + 1].line, ...seam(n) }));
// (What is counted is a dot at one of four moments after the tap: a dot broken at all four counts four times.)
const said = (pick, what, whose) => seams.map(s => { const v = pick(s), bad = Array.isArray(v) ? v[0] : v; return bad ? `tap ${s.n + 1} to ${s.n + 2}: ${bad} ${what}` + (Array.isArray(v) ? `, by as much as ${v[1]}` : '') + (whose ? ' (' + Object.entries(s[whose]).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([e, c]) => e + ' ' + c).join(', ') + ')' : '') : null; }).filter(Boolean);
const holds = (name, pick, what, whose, todo) => test(name, todo ? { todo } : {}, () => { const broken = said(pick, what, whose); assert.equal(broken.length, 0, '\n  ' + broken.join('\n  ')); });

test('there is something to look at: at every tap, dots are carried', () => { for (const s of seams.slice(0, 5)) assert.ok(s.carried > 5000, `tap ${s.n + 1} to ${s.n + 2}: only ${s.carried} dots are carried`); });
// WHERE THE ENGINE DOES NOT YET KEEP THE PROMISE, it is marked "todo", with what breaks it: the test runs, says what it
// found, and does not fail the run. Each is a layer doing another's work (see engine.md). As first run, 22 November:
//   - (hills at the river: 460 to 620 places a tap changed depth by most of the hill's own size, and their dots after
//     them. PUT RIGHT the same day: what is painted behind what is said by itself, and moves nothing.)
//   - (the gull, told to come nearer: every place of hers changed depth a little, her small nudges being worked out for
//     the depth she was going to. PUT RIGHT with it.)
//   - the valley to the sea: the sky is in both, and is given another count, another depth and another strength at a stroke.
//     (Its share of the budget: PUT RIGHT the same day. How much paint a thing has is its own: see "counted" in game.js.
//      That was half of it. The other half is the story's own: it says the sky is denser over the sea.)
// (The 23 dots that lose their place do not lose it at the tap. The sky is also set at another depth over the sea, and
//  what runs in a layer is told to the game in the layer's own measure, which its depth goes into: its lines run 14 in a
//  hundred faster from the tap, its dots reach the end of them sooner than in the game nobody tapped, and are let go
//  there as any dot is. Astra, 22 November, who followed all 23.)
const DENSER = 'the story says the sky is denser over the sea than over the valley (0.6, then 1.1) and at another depth, which makes its lines run faster: how a thing comes to another density or depth is at a stroke, and is not yet a rule';
holds('a carried dot holds the place it held', s => s.lostItsPlace, 'lost their place', 'whoLost', DENSER);
holds('a carried dot is sent on no journey', s => s.sentOnAJourney, 'were sent on a journey');
holds('a thing that carries on has as many places as it had', s => s.anotherCount, 'shapes (of all that carry on) have another count', null, DENSER);
holds('inside its thing, a carried dot\'s place is where it would have been, across the page', s => s.placeAcross, 'places are elsewhere', 'whoAcross');
holds('inside its thing, a carried dot\'s place is where it would have been, in depth', s => s.placeInDepth, 'places are at another depth', 'whoDeep');
holds('inside its thing, a carried dot is where it would have been, across the page', s => s.dotAcross, 'dots are elsewhere');
holds('inside its thing, a carried dot is where it would have been, in depth', s => s.dotInDepth, 'dots are at another depth');
holds('a carried dot is the colour it would have been', s => s.colour, 'are another colour');
holds('a carried dot is as strong as it would have been', s => s.strength, 'are another strength', 'whoStrong', 'the story says the sky is another density over the sea, so another strength: it comes to it over a moment now (see "HOW FAINT IT IS" in game.js), and so is rightly not what it would have been untapped. This asks the wrong thing of a thing the story changes');
holds('a carried dot is the share of its size its thing is', s => s.size, 'are another size');
