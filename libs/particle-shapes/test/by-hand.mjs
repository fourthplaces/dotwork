// PICTURES MADE BY HAND, for the tests: small things that hold dots, written out so that a test
// can say exactly what should become of each one. And a few things that many tests share.
import {
  dots,
  numbered,
  riverBetween
} from '../src/index.js';
import { sameChance as lcg } from './same-chance.mjs';

// ---- PICTURES MADE BY HAND: each a list of dots, with whose they are. ----
// "drift": how far across all of it goes in a tick.
// A dot: { x, y, home, place, entity, red, seen, holds, point, xAt, ends }.
//   holds(tick)  whether its place holds anything then
//   point(tick)  which point of that place it is then (a place on a line holds one after another)
//   xAt(tick)    where it is then
//   ends         the tick its point is over (until then it says how long it has left)
// (one table of names for every picture made by hand here, as a book has one)
const idOf = numbered();
const made = (list, drift = 0) => {
  const n = list.length,
    d = dots(n),
    WAS = { x: new Float32Array(n), y: new Float32Array(n) };
  return {
    n,
    home: Int32Array.from(list, v => (v.home === undefined ? -1 : idOf(v.home))),
    place: Int32Array.from(list, v => v.place ?? 0),
    entity: Int32Array.from(list, v => (v.entity === undefined ? -1 : idOf(v.entity))),
    // (which shape of its entity each row is of, if any row says)
    shape: list.some(v => v.shape !== undefined)
      ? Int32Array.from(list, v => v.shape ?? 0)
      : undefined,
    at(tick) {
      for (let i = 0; i < n; i++) {
        const v = list[i],
          holds = !v.holds || v.holds(tick);
        d.id[i] = !holds ? -1 : v.point ? v.point(tick) : 0;
        d.x[i] = !holds ? 0 : v.xAt ? v.xAt(tick) : v.x + drift * tick;
        d.y[i] = holds ? v.y : 0;
        d.z[i] = 0;
        d.r[i] = v.red ?? 200;
        d.g[i] = 100;
        d.b[i] = 50;
        d.size[i] = 1;
        d.seen[i] = holds ? v.seen ?? 1 : 0;
        d.left[i] = !holds ? 0 : v.ends !== undefined && tick < v.ends ? v.ends - tick : Infinity;
      }
      return d;
    },
    // (where each row's dot was, so long before a tick: a thing made by hand has nothing that
    // carries its dots, so that is simply where the row was then)
    was(tick, ago) {
      for (let i = 0; i < n; i++) {
        const v = list[i],
          then = tick - ago[i];
        WAS.x[i] = v.xAt ? v.xAt(then) : v.x + drift * then;
        WAS.y[i] = v.y;
      }
      return WAS;
    }
  };
};
const row = (x, y, home, place, entity = home, more = {}) => ({
  x,
  y,
  home,
  place,
  entity,
  ...more
});
const how = (more = {}) => ({ ticks: 100, ease: 'linear', ...more });
const rows = (c, tick) => {
  const d = c.at(tick),
    out = [];
  for (let i = 0; i < c.n; i++)
    out.push({
      i,
      x: d.x[i],
      y: d.y[i],
      seen: d.seen[i],
      id: d.id[i],
      from: c.fromRow[i],
      to: c.toRow[i],
      kind: c.kindOf(i)
    });
  return out;
};
const inSight = (c, tick) => {
  const d = c.at(tick),
    out = [];
  for (let i = 0; i < c.n; i++)
    if (d.seen[i] > 1e-6) out.push([d.x[i], d.y[i], d.seen[i]].map(n => n.toFixed(4)).join(' '));
  return out.sort();
};
const far = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
const cloud = (n, seed, home, cx = 0, half = 1, more = () => ({})) => {
  const R = lcg(seed);
  return Array.from({ length: n }, (_, i) =>
    row(cx + (R() * 2 - 1) * half, (R() * 2 - 1) * half, home, i, home, more(i))
  );
};
const count = c => ({ ...c.count });
// A boat of six places, here and there: the same entity, the same places, somewhere else.
const boatHere = Array.from({ length: 6 }, (_, i) => row(i * 0.1, 0, 'boat|one', i, 'boat')),
  boatThere = Array.from({ length: 6 }, (_, i) =>
    row(i * 0.1 + 0.5, 0.3, 'boat|one', i, 'boat')
  ).reverse();
// (the pacing Craig judged for the book's page turn: the gull book's own, "changes": "page")
const paced = { least: 0.3, most: 0.7, far: 2.2, uneven: 0.3, gusts: 0.5 };
const her = n => Array.from({ length: n }, (_, i) => i);
const first = [
  ...her(8).map(i => row(-1 + (i % 4) * 0.05, (i >> 2) * 0.05, 'her|side', i, 'her')),
  ...her(3).map(i => row(1, i * 0.1, 'sun|one', i, 'sun'))
];
const second = [
  ...her(5).map(i => row(0.4 + (i % 4) * 0.2, 0.5 + (i >> 2) * 0.2, 'her|front', i, 'her')),
  ...her(4).map(i => row(-1, -0.5 + i * 0.1, 'moon|one', i, 'moon'))
];
// For the rivers: a blob of dots about some spots; and two of them, with the river between.
const blob = (n, seed, spots) => {
  const R = lcg(seed),
    d = dots(n);
  for (let i = 0; i < n; i++) {
    const [cx, cy, r] = spots[i % spots.length],
      a = R() * 6.2832,
      f = Math.sqrt(R()) * r;
    d.x[i] = cx + Math.cos(a) * f;
    d.y[i] = cy + Math.sin(a) * f;
    d.seen[i] = 1;
    d.size[i] = 2;
    d.r[i] = 200;
  }
  return d;
};
const fromDots = blob(600, 5, [
    [-0.9, -0.5, 0.25],
    [-0.8, 0.5, 0.2],
    [-0.4, 0, 0.2]
  ]),
  toDots = blob(600, 8, [
    [0.9, -0.4, 0.2],
    [0.8, 0.5, 0.25],
    [0.5, 0.05, 0.15]
  ]),
  theRiver = riverBetween(fromDots, toDots, 3);
const asPicture = d => ({
  n: d.n,
  at: () => d,
  was: () => d,
  home: new Int32Array(d.n).fill(-1),
  place: new Int32Array(d.n),
  entity: new Int32Array(d.n).fill(-1)
});
// Craig: "it's all going into the middle ... it looks
// like basically the same thing. It's not really that random. It should kind of squirrel around any
// parts at any point of the page. So, can I see a bunch of paths? Maybe we can play around with a
// few." A BUNCH OF RIVERS TO LOOK AT. Each is only settings: how many streams there are, and what
// course a stream takes.
const everywhere = (n, seed) => {
    const R = lcg(seed),
      d = dots(n);
    for (let i = 0; i < n; i++) {
      d.x[i] = (R() * 2 - 1) * 1.15;
      d.y[i] = (R() * 2 - 1) * 0.85;
      d.seen[i] = 1;
      d.size[i] = 2;
    }
    return d;
  },
  fieldA = everywhere(900, 31),
  fieldB = everywhere(900, 47);
// Craig: "I almost want to see one swirl around the screen. I mean, wind
// kind of has many different dynamic patterns ... this looks like it's kind of stuck with a
// specific pattern. So one might take a really long path. One might take a really short path. One
// might dance a little bit before it makes it to its journey. Like going on a little fun ride."
// "Like some swirlies."
const turned = b => {
  let sum = 0,
    last = null;
  for (let k = 1; k < b.points.length; k++) {
    const a = Math.atan2(b.points[k][1] - b.points[k - 1][1], b.points[k][0] - b.points[k - 1][0]);
    if (last !== null) {
      let d = a - last;
      while (d > Math.PI) d -= 2 * Math.PI;
      while (d < -Math.PI) d += 2 * Math.PI;
      sum += d;
    }
    last = a;
  }
  return Math.abs(sum) / (2 * Math.PI);
};
const longOf = b => {
  let sum = 0;
  for (let k = 1; k < b.points.length; k++)
    sum += Math.hypot(b.points[k][0] - b.points[k - 1][0], b.points[k][1] - b.points[k - 1][1]);
  return sum;
};
// A river that is one level line: every way through it runs along that line.
const level = () => ({
  route: (x, y, tx, ty) => [
    [x, 0],
    [tx, 0]
  ],
  riverAt: (x, y) => (y > 0.5 ? 1 : 0)
});
const column = (x, home, ys) => ys.map((y, i) => row(x, y, home, i, home));
// When each dot of a change sets out, and how long it takes.
const times = c =>
  Array.from({ length: c.n }, (_, i) => ({
    kind: c.kindOf(i),
    from: c.fromRow[i],
    wait: c.way.wait[i],
    takes: c.way.takes[i]
  })).filter(v => v.kind === 'became');
// What a change is told when both its scenes drift.
const windy = () => ({ ticks: 300, river: (from, to) => riverBetween(from, to, 5), paces: paced });
// A place that holds one point until tick 50, and another after, somewhere else.
const again = { point: tick => (tick < 50 ? 0 : 1), xAt: tick => (tick < 50 ? -1 : 0.9), ends: 50 };

export {
  made,
  lcg,
  row,
  how,
  rows,
  inSight,
  far,
  cloud,
  count,
  boatHere,
  boatThere,
  paced,
  her,
  first,
  second,
  fromDots,
  toDots,
  theRiver,
  asPicture,
  fieldA,
  fieldB,
  turned,
  longOf,
  level,
  column,
  times,
  windy,
  again
};
