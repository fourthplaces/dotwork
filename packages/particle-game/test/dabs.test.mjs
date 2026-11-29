// WHAT IS TO BE PAINTED IS SAID ONCE.   node --test packages/particle-game/test/dabs.test.mjs
// See dabs.js. Every seen particle becomes one dab, in the order to paint them; whoever paints only paints.
//   There were two drawings that each decided how a particle looks, and they did not agree. Astra, 23 November, asked
//   how the engine should be made one system: "The first step I would actually build is shared dab preparation."
// These hold that both painters are given the very same dabs, that they paint all of them and nothing else, and that
// painting changes nothing in the game. (That the card is told what it was told before the preparation was moved was
// checked once, byte for byte, on 78 pictures of the book: 638,620 dabs.)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..'), pg = path.join(root, 'playground/demos/particle-game');
const box = { console, Math, module: undefined }; box.window = box; box.devicePixelRatio = 2; vm.createContext(box);
vm.runInContext(['game.js', 'winds.js', 'dabs.js', 'draw-card.js'].map(f => fs.readFileSync(path.join(pg, f), 'utf8').replace(/^'use strict';/, '')).join('\n;\n') + '\n;window.__ = { createGame, WINDS, windsFile, createDabs, createDabView, createCardView };', box);
const { createGame, WINDS, windsFile, createDabs, createDabView, createCardView } = box.__, ribbons = windsFile.settings(WINDS.ribbons);
const universe = { red: { color: '#ff2010' }, blue: { color: '#1040ff' } };
const field = (id, of, x, more) => ({ id, of, space: 0.06, spot: R => [R(), R()], at: s => [s[0] - 0.5 + x, (s[1] - 0.5) * 0.6, 0], ...more });
// A game part-way through a change: some paint in place, some running along a line, some on a journey, some turning colour.
const midChange = () => { const g = createGame(universe, { budget: 3000, nearby: 0.08, sight: 0, path: 2, pathFade: 0.6 });
  g.show({ shapes: [field('a', 'red', -0.5), field('run', 'blue', 0.5, { arrow: { speed: 0.3 } })] }); for (let i = 0; i < 300; i++) g.step(1 / 60);
  g.show({ shapes: [field('a', 'blue', 0.6), field('run', 'red', -0.4, { arrow: { speed: 0.3 } })] }, ribbons); for (let i = 0; i < 25; i++) g.step(1 / 60); return g; };
// A graphics card and a browser's canvas that only remember what they were asked to paint.
const card = () => { let given = null; const gl = new Proxy({}, { get: (_, k) => k === 'isContextLost' ? () => false : k === 'getShaderParameter' || k === 'getProgramParameter' ? () => true : k === 'bufferSubData' ? (t, o, F, from, n) => { given = new Uint8Array(F.buffer.slice(0, n * 4)); } : typeof k === 'string' && k === k.toUpperCase() ? 1 : () => ({}) });
  return { canvas: { getContext: () => gl, addEventListener() {}, clientWidth: 400, clientHeight: 300, width: 0, height: 0 }, given: () => given }; };
const page = () => { const strokes = []; let colour = '', wide = 0, open = []; const ctx = { setTransform() {}, fillRect() {}, beginPath() { open = []; }, moveTo(x, y) { open.push([x, y]); }, quadraticCurveTo(a, b, x, y) { open[open.length - 1].push(a, b, x, y); }, stroke() { for (const d of open) strokes.push([colour, wide, ...d]); open = []; },
    set strokeStyle(v) { colour = v; }, get strokeStyle() { return colour; }, set lineWidth(v) { wide = v; }, set fillStyle(v) {}, set globalAlpha(v) {}, set lineCap(v) {}, set lineJoin(v) {} };
  return { canvas: { getContext: () => ctx, clientWidth: 400, clientHeight: 300, width: 0, height: 0 }, strokes }; };
const print = g => { let h = 2166136261; const St = g.state; for (const k in St.particles) { const a = St.particles[k]; for (let i = 0; i < a.length; i += 7) h = Math.imul(h ^ Math.round(a[i] * 1e6), 16777619) >>> 0; } return h + ':' + St.time + ':' + St.seed; };

test('there is something to paint: dots at rest, strokes, and dabs of a turning colour', () => { const g = midChange(), d = createDabs(g, universe); d.view.width = 400; d.view.height = 300; d.view.dpr = 2;
  const n = d.prepare(800, 600); assert.ok(n > 1500, 'only ' + n + ' dabs'); let long = 0; for (let k = 0; k < n; k++) { const o = k * 8; if (Math.hypot(d.F[o + 4] - d.F[o], d.F[o + 5] - d.F[o + 1]) > 6) long++; } assert.ok(long > 100, 'only ' + long + ' are drawn out into strokes'); });
test('the graphics card is given exactly the dabs that were prepared, in their order', () => { const g = midChange(), c = card(), view = createCardView(c.canvas, g, universe); view.resize(); view.draw();
  const d = createDabs(g, universe); Object.assign(d.view, view.view); const n = d.prepare(c.canvas.width, c.canvas.height), given = c.given();
  assert.equal(given.length, n * 32); assert.deepEqual(given, new Uint8Array(d.bytes.slice(0, n * 32))); });
test('the browser strokes every one of the same dabs, in the same order, in the same colours', () => { const g = midChange(), p = page(), view = createDabView(p.canvas, g, universe); view.resize(); view.draw();
  const d = createDabs(g, universe); Object.assign(d.view, view.view); const n = d.prepare(p.canvas.width, p.canvas.height); assert.equal(p.strokes.length, n);
  for (let k = 0; k < n; k++) { const o = k * 8, c = d.U[o + 7] & 0xffffff, s = p.strokes[k]; assert.equal(s[0], 'rgb(' + (c & 255) + ',' + (c >> 8 & 255) + ',' + (c >> 16 & 255) + ')', 'dab ' + k + ' is another colour');
    assert.ok(Math.abs(s[1] - 2 * d.F[o + 6]) <= 0.5, 'dab ' + k + ' is another width'); for (let i = 0; i < 6; i++) assert.equal(s[2 + i], d.F[o + i], 'dab ' + k + ' is elsewhere'); } });
test('painting changes nothing in the game, and the same game gives the same dabs twice', () => { const g = midChange(), was = print(g), c = card(), p = page(), a = createCardView(c.canvas, g, universe), b = createDabView(p.canvas, g, universe);
  a.resize(); b.resize(); a.draw(); const first = c.given(); b.draw(); a.draw(); assert.equal(print(g), was, 'the game is not as it was'); assert.deepEqual(c.given(), first); });
