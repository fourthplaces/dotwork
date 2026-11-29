/* ============================================================
   A THING MADE OF THINGS

   The formula, line 1 (docs/particle-blocks.md, 0): a tree of things. A thing is a set of particles, and it may
   hold things. Craig: "Isn't that just a thing that is? ... Call a page a thing." "Don't bother splitting, trying
   to create a seam where one doesn't really exist."

   This holds dots by holding its CHILDREN, in the order they are painted: their rows laid end to end. Asked
   either question (dots.js, "WHAT CAN BE ASKED") it asks each child and says what they say. IT DECIDES NOTHING.

   A child is anything that holds dots: a picture (picture.js), another of these, a change (change.js). So a page
   of the book is one (book.js); and a change may be held by a page, at any thing.
   ============================================================ */
import { PROPS, dots, wereOf, sameAt } from './dots.js';

// (whose a row is: said only if every child says it)
const WHOSE = ['home', 'place', 'entity', 'shape'],
  ROWS = [...PROPS, 'id', 'left', 'been'];

// HOW THE DOTS OF SOME THINGS ARE CARRIED, AS ONE: each child's standings after the last one's.
// (Which standing carries a row, and which way each is turned, are settled once; where the
// middle of each is, is written at every tick.)
function carriedBy(all, children, first, n) {
  const by = new Int32Array(n).fill(-1);
  let count = 0;
  all.forEach(({ carried }, k) => {
    for (let i = 0; i < children[k].n; i++)
      by[first[k] + i] = carried.by[i] < 0 ? -1 : count + carried.by[i];
    count += carried.mids.length / 3;
  });
  const turns = new Float64Array(count * 5);
  let at = 0;
  for (const { carried } of all) {
    turns.set(carried.turns, at);
    at += carried.turns.length;
  }
  return { by, turns, mids: new Float64Array(count * 3) };
}

// A THING MADE OF SOME THINGS ("children": each a thing that holds dots, in the order they are
// painted). What it is made of ("made"): its children ("things"), and the row the first row of
// each is in ("firstRow": a list, by which child, counted from 0).
function thingsOf(children) {
  const first = [];
  let n = 0;
  for (const child of children) {
    first.push(n);
    n += child.n;
  }
  const whose = {};
  for (const word of WHOSE)
    if (children.every(child => child[word])) {
      whose[word] = new Int32Array(n);
      children.forEach((child, k) => whose[word].set(child[word].subarray(0, child.n), first[k]));
    }
  const d = dots(n),
    was = wereOf(n),
    retold = () => {
      let all = 0;
      for (const child of children) all += child.retold || 0;
      return all;
    };
  return {
    n,
    ...whose,
    made: { things: children, firstRow: first },
    // (it would now say another thing whenever a child would)
    get retold() {
      return retold();
    },
    // (same tick, same answer: dots.js)
    at: sameAt(tick => {
      const all = children.map(child => child.at(tick));
      all.forEach((its, k) => {
        for (const row of ROWS) d[row].set(its[row].subarray(0, children[k].n), first[k]);
      });
      // HOW ITS DOTS ARE CARRIED (dots.js, "carried"), if every child says how its own are: their
      // standings laid end to end, as their rows are.
      if (all.every(its => its.carried)) {
        if (!d.carried) d.carried = carriedBy(all, children, first, n);
        let at = 0;
        for (const { carried } of all) {
          d.carried.mids.set(carried.mids, at);
          at += carried.mids.length;
        }
      }
      return d;
    }, retold),
    // (each child is asked of its own rows, with its own rows of "ago")
    was(tick, ago) {
      children.forEach((child, k) => {
        const its = child.was(tick, ago.subarray(first[k], first[k] + child.n));
        was.x.set(its.x.subarray(0, child.n), first[k]);
        was.y.set(its.y.subarray(0, child.n), first[k]);
      });
      return was;
    }
  };
}

export { thingsOf };
