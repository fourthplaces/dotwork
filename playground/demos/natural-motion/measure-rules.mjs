// THE CHANGE BY THE RULES, MEASURED on this page's own book, by the engine's own sums (no screen):
//   node measure-rules.mjs "boat, near" "gull, lifting" ['{"reuses":0}': words laid over the book's]
// Each line it prints is one of Craig's rules for a change of scene, by its number in docs/particle-ledger.md. What
// the page had on a "rules" panel on 29 November was read off this, with
// '{"shows":0.4,"rests":1,"reach":0.2,"drift":0.08,"onward":0.12,"duration":6}' laid over (the page is a wind now: make-book.mjs).
import { readInNode } from '../described-shapes/read.js';
import { bookOf } from '../../../packages/particle-shapes/src/index.js';
import { pageTurn, PLAIN } from '../../../packages/particle-shapes/src/turn.js';
import { PAGE } from '../../../packages/particle-shapes/src/page.js';
const written = await readInNode('natural-motion/book.json'),
  RATE = 60, book = bookOf(written, { rate: RATE, budget: 12000 }),
  [fromName, toName, extra = '{}'] = process.argv.slice(2),
  rules = { ...PLAIN, ...book.manner('swirl'), ...JSON.parse(extra) },
  TAP = 600, from = book.picture(book.named(fromName)), to = book.picture(book.named(toName)),
  turn = pageTurn(from, to, { ...rules, rate: RATE, comes: book.comes, stroke: 0.1, chance: 7 }, TAP),
  c = turn.change, n = c.n, kinds = [...Array(n).keys()].map(i => c.kindOf(i)), W = c.lasts,
  snap = tick => { const d = c.at(tick); return { x: Float32Array.from(d.x), y: Float32Array.from(d.y), seen: Float32Array.from(d.seen) }; },
  pic = (p, tick) => { const d = p.at(tick); return { x: Float32Array.from(d.x), y: Float32Array.from(d.y), seen: Float32Array.from(d.seen) }; };
console.log(fromName, '->', toName, JSON.stringify({ duration: rules.duration, shows: rules.shows, rests: rules.rests, reuses: rules.reuses, reach: rules.reach, drift: rules.drift, onward: rules.onward }));
console.log('window', W, 'ticks;', JSON.stringify(c.count));
// 6.1 the same is not touched
{ let worst = 0, count = 0;
  for (const t of [1, 30, 90, 180, 270, W - 1]) { const now = snap(TAP + t), q = pic(to, TAP + t);
    for (let i = 0; i < n; i++) if (kinds[i] === 'same') { count++; const b = c.toRow[i];
      worst = Math.max(worst, Math.hypot(now.x[i] - q.x[b], now.y[i] - q.y[b]), Math.abs(now.seen[i] - q.seen[b])); } }
  console.log('6.1 same: ' + c.count.same + ' dots; the farthest any is from where the new scene alone has it, or differs in sight: ' + worst.toExponential(2)); }
// 6.8 one length
{ const timed = [...Array(n).keys()].filter(i => ['became', 'goes', 'comes'].includes(kinds[i]) && !(c.made.grown && c.made.grown[i]));
  const waits = new Set(timed.map(i => c.made.wait[i])), takes = new Set(timed.map(i => c.made.takes[i])), rests = new Set(timed.map(i => c.made.rests[i]));
  console.log('6.8 one length: ' + timed.length + ' dots leave or arrive; waits ' + [...waits] + ', takes ' + [...takes] + ', rests ' + [...rests]); }
// 5.2 only so far
{ const a = pic(from, TAP), b = pic(to, TAP); let most = 0, sum = 0, k = 0;
  for (let i = 0; i < n; i++) if (kinds[i] === 'became') { const d = Math.hypot(b.x[c.toRow[i]] - a.x[c.fromRow[i]], b.y[c.toRow[i]] - a.y[c.fromRow[i]]); most = Math.max(most, d); sum += d; k++; }
  console.log('5.2 so far: ' + k + ' dots used again; farthest ' + (most / PAGE.wide).toFixed(3) + ' of the page, mean ' + (k ? sum / k / PAGE.wide : 0).toFixed(3) + ' (page is ' + PAGE.wide + ' wide)'); }
// 5.18 never both plainly seen and on its way; 6.4 nothing overshoots (a going dot never comes back; a coming dot never passes its place)
{ const rest = Math.max(...c.made.rests); let plain = 0, looked = 0, back = 0;
  let before = snap(TAP);
  const p0 = pic(from, TAP);
  for (let t = 1; t <= W; t += 2) { const now = snap(TAP + t), p = pic(from, TAP + t), q = pic(to, TAP + t);
    for (let i = 0; i < n; i++) { const k = kinds[i]; if (k !== 'goes' && k !== 'comes' && k !== 'became') continue;
      const a = c.fromRow[i], b = c.toRow[i];
      const offA = a >= 0 ? Math.hypot(now.x[i] - p.x[a], now.y[i] - p.y[a]) : Infinity, offB = b >= 0 ? Math.hypot(now.x[i] - q.x[b], now.y[i] - q.y[b]) : Infinity;
      const onItsWay = Math.min(offA, offB) > 0.004 * PAGE.wide; looked++;
      if (onItsWay && now.seen[i] > rules.shows + 1e-3) plain++; }
    before = now; }
  console.log('5.18 never both: of ' + looked + ' looks at a dot that leaves or arrives, ' + plain + ' found it more than ' + rules.shows + ' seen while off its place (rest ' + rest + ' ticks)'); }
// 6.2 heading kept: a going dot that was moving is carried on the way it was heading (what the change adds to where its place has it)
{ const B = 4, a1 = pic(from, TAP), w = from.was(TAP, new Float32Array(from.n ?? n).fill(B)), a0 = { x: Float32Array.from(w.x), y: Float32Array.from(w.y) }, dr = c.made.drift;
  let n1 = 0, sum = 0, within10 = 0, still = 0, worst = 1;
  for (let i = 0; i < n; i++) { if (kinds[i] !== 'goes') continue; const a = c.fromRow[i];
    const hx = a1.x[a] - a0.x[a], hy = a1.y[a] - a0.y[a], h = Math.hypot(hx, hy);
    if (h < 0.0006 * PAGE.wide) { still++; continue; }
    const dx = dr.x[i], dy = dr.y[i], d = Math.hypot(dx, dy); if (!(d > 0)) continue;
    const cos = (hx * dx + hy * dy) / (h * d); n1++; sum += cos; worst = Math.min(worst, cos); if (cos > Math.cos(Math.PI / 18)) within10++; }
  console.log('6.2 heading: ' + n1 + ' going dots were moving at the tap (' + still + ' stood); ' + within10 + ' are carried on within 10 degrees of the way they were heading; mean cosine ' + (n1 ? sum / n1 : 0).toFixed(3) + ', worst ' + worst.toFixed(3)); }
