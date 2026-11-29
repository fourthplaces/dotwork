/* ============================================================
   A CHANGE, DRAWN STILL

   Its river, and the whole way of some of the dots that go by it. Where a dot is at every tick comes from the tick
   alone, so its whole way can be asked for at once: to look at what a way is, not at how it moves.

   It reads of a change only what a change says (dots.js, "A CHANGE ALSO SAYS").
   ============================================================ */
import { sizedTo } from './canvas.js';
import { TAU } from './page.js';
import { toldOver } from './told.js';

// HOW IT IS DRAWN, which a page may say otherwise, by name:
//   many, steps    the ways of about how many dots, each as how many steps
//   way            how wide a way's line is, how much of it is seen, and how big the ring where it
//                  begins (0: none)
//   river          whether it is drawn over the ways or under them; and how wide, and how much
//                  seen, a stream is, a river or a delta into it, and a smaller one into that
const WAYS_LOOK = {
  many: 500,
  steps: 48,
  way: { wide: 1, seen: 0.7, starts: 2.5 },
  river: { over: false, wide: [9, 5, 2.5], seen: [0.25, 0.25, 0.25] }
};
// "c": the change to draw; nothing: the canvas is only wiped.
function drawWays(canvas, c, told = {}) {
  const look = toldOver(WAYS_LOOK, told, 'A change drawn still');
  look.way = toldOver(WAYS_LOOK.way, told.way, 'How a way is drawn');
  look.river = toldOver(WAYS_LOOK.river, told.river, 'How a river is drawn');
  const { dpr, w, h, unit } = sizedTo(canvas),
    pen = canvas.getContext('2d');
  pen.clearRect(0, 0, w, h);
  if (!c) return;
  const X = x => w / 2 + x * unit,
    Y = y => h / 2 + y * unit,
    T = look.steps,
    rows = [];
  for (let i = 0; i < c.n; i++) if (c.kindOf(i) === 'became') rows.push(i);
  const step = Math.max(1, Math.floor(rows.length / look.many)),
    some = rows.filter((_, k) => k % step === 0),
    lines = some.map(() => []);
  for (let k = 0; k <= T; k++) {
    const d = c.at(c.began + Math.round((c.lasts * k) / T));
    some.forEach((i, j) => lines[j].push([X(d.x[i]), Y(d.y[i]), d.r[i], d.g[i], d.b[i]]));
  }
  const river = () => {
    if (!c.river) return;
    pen.lineCap = 'round';
    for (const b of c.river.branches) {
      const level = Math.min(2, b.level);
      pen.strokeStyle = 'rgba(236,235,230,' + look.river.seen[level] + ')';
      pen.lineWidth = look.river.wide[level] * dpr;
      pen.beginPath();
      b.points.forEach((q, k) => (k ? pen.lineTo(X(q[0]), Y(q[1])) : pen.moveTo(X(q[0]), Y(q[1]))));
      pen.stroke();
    }
  };
  if (!look.river.over) river();
  // (each way in the colour of the place it comes to)
  pen.lineWidth = look.way.wide * dpr;
  for (const line of lines) {
    const end = line[T];
    pen.strokeStyle =
      'rgba(' + (end[2] | 0) + ',' + (end[3] | 0) + ',' + (end[4] | 0) + ',' + look.way.seen + ')';
    pen.beginPath();
    pen.moveTo(line[0][0], line[0][1]);
    for (let k = 1; k <= T; k++) pen.lineTo(line[k][0], line[k][1]);
    pen.stroke();
    if (look.way.starts) {
      pen.beginPath();
      pen.arc(line[0][0], line[0][1], look.way.starts * dpr, 0, TAU);
      pen.stroke();
    }
  }
  if (look.river.over) river();
}

export { drawWays };
