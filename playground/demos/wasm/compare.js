#!/usr/bin/env node
// DO THE TWO SIDES AGREE, and how long does each take?   node compare.js   (with no screen: the rules only, nothing drawn)
const fs = require('fs'), path = require('path');
const { journey } = require('../particle-game/game.js'), { WINDS, windsFile } = require('../particle-game/winds.js'), { javascriptSide, rustSide } = require('./sides.js');
let seed = 11; const chance = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const fill = (sides, n, wind) => { const order = windsFile.order(wind);
  for (let p = 0; p < n; p++) { const still = chance() < 0.4, speed = still ? 0 : 0.05 + chance() * 0.6, turn = chance() * 6.283, x = chance() * 2.4 - 1.2, y = chance() * 1.6 - 0.8, tx = chance() * 2.4 - 1.2, ty = chance() * 1.6 - 0.8;
    const v = [x, y, Math.cos(turn) * speed, Math.sin(turn) * speed, speed, tx, ty, (chance() + chance() - 1) * wind.chance], takes = journey.seconds(6, chance(), Math.hypot(tx - x, ty - y)), wait = order ? order(x, y, tx, ty, chance()) : 0;
    for (const s of sides) { s.inp.set(v, p * 8); s.time[p * 2] = takes; s.time[p * 2 + 1] = wait; } } };
const wasm = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(path.join(__dirname, 'journey.wasm'))));
// 1. THE SAME NUMBERS?
{ const n = 20000; let worst = 0;
  for (const id of ['ribbons', 'rising']) { const sides = [javascriptSide(n, journey, windsFile), rustSide(n, wasm)]; fill(sides, n, WINDS[id]); for (const s of sides) s.routes(WINDS[id]);
    for (let p = 0; p < n * 2; p++) worst = Math.max(worst, Math.abs(sides[0].time[p] - sides[1].time[p]));
    for (let now = 0; now <= 9; now += 0.37) { for (const s of sides) s.step(now, 0.85); for (let k = 0; k < n * 3; k++) worst = Math.max(worst, Math.abs(sides[0].out[k] - sides[1].out[k])); } }
  console.log(`The two sides agree to within ${worst.toExponential(1)} (the scene is 2.4 wide; a pixel is about 0.002).`); if (!(worst < 1e-4)) { console.error('THEY DO NOT AGREE.'); process.exit(1); } }
// 2. HOW LONG?
console.log('\nparticles   side                    routes (once a change)   a step (every picture)');
for (const n of [50000, 200000, 1000000]) { const sides = [javascriptSide(n, journey, windsFile), rustSide(n, wasm)]; fill(sides, n, WINDS.ribbons);
  for (const s of sides) { let t = performance.now(); s.routes(WINDS.ribbons); const once = performance.now() - t;
    for (let i = 0; i < 20; i++) s.step(i * 0.1, 0.85);      // (let it warm up first)
    const each = []; for (let i = 0; i < 60; i++) { t = performance.now(); s.step(0.5 + i * 0.09, 0.85); each.push(performance.now() - t); } each.sort((a, b) => a - b);
    console.log(String(n).padStart(9) + '   ' + s.name.padEnd(22) + (once.toFixed(1) + ' ms').padStart(12) + ' '.repeat(14) + (each[30].toFixed(2) + ' ms').padStart(10)); } }
