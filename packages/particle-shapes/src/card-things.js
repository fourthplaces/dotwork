/* ============================================================
   A THING MADE OF THINGS, ON THE CARD

   What things.js says, said again for the card: it holds dots by holding its children, their rows laid end to end.
   It has one sheet, and EACH CHILD WRITES ITS OWN ROWS INTO IT, from the row its first row is in. Nothing is
   worked out twice and nothing is copied: a page of the book costs a pass for each of its shapes, as it would if
   it were one scene. It decides nothing.
   ============================================================ */
import { listed } from './made.js';

// THINGS ON A CARD. "kit": what a pass is made with (sheets.js). It gives things(thing, of): a
// thing made of things on the card, from one of the engine (things.js); "of" gives a thing on
// the card (card.js), and its children are asked of it. It writes its rows where it is told, as
// a scene on the card does (sheets.js, "writing"): by having each child write its own.
function thingsOn(kit) {
  const { writing } = kit;

  function things(thing, of) {
    const { things: children, firstRow } = listed('things', thing.made, 'A thing made of things'),
      on = children.map(child => of(child));
    return writing({
      n: thing.n,
      rows: on.flatMap((child, k) =>
        child.rows.map(({ first, n }) => ({ first: firstRow[k] + first, n }))
      ),
      // (its children are things on the card of their own, and are given back by themselves)
      letGo() {},
      told: tick => on.flatMap(child => child.told(tick)),
      write(given, base, tick, way) {
        on.forEach((child, k) => child.write(given, base + firstRow[k], tick, way));
      }
    });
  }

  return things;
}

export { thingsOn };
