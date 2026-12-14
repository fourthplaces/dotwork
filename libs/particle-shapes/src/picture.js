/* ============================================================
   A PICTURE: one scene, as dots

   The top layer (held.js) answers: what points are held at a moment, and where is each one. This makes of one scene
   of it a thing that holds dots (dots.js, "WHAT CAN BE ASKED"):

         { n,  at(tick) -> dots with their IDs,  home, place, entity, shape }

   A ROW FOR EVERY PLACE OF EVERY ENTITY, always the same row. A place that holds nothing at a tick (its round is over
   and the next has not begun) is not seen then, and has no ID. A place on a line holds one point after another, and
   each is ANOTHER DOT (the top layer's promise: "what would be a leap is one name ending and another beginning"): the
   ID of the dot in a row is which point of its place that is.

   Each picture has a top layer OF ITS OWN: a top layer holds one scene. So a picture only ever moves as it moves at
   rest, and everything about getting from one picture to another is a change's.

   Two pictures of one book count time alike and number their names by one table. So an entity that is in both in the
   same form has the same rows in the same places, and "the same dot" is exactly that.
   ============================================================ */
import { PROPS, dots, wereOf, sameAt } from './dots.js';
import { numbered } from './names.js';
import { NOT_SAID, toldOver, turnedBy, notLessThanNone } from './told.js';
import { ticksIn } from './clock.js';

// A DOT COMES, AND A DOT GOES. Craig: "there is no fading in, fading out of particles as they
// arrive on the scene and leave the scene. They just appear and then disappear." The top layer
// says how long a point has been and how long it has left. Here the lesser of those becomes HOW
// MUCH OF THE DOT IS HERE: none on the tick it begins and the tick it ends, all of it once it is
// "comes" away from both. It is not the dot's sight: that is how strong its paint is.
const PICTURE_NUMBERS = {
  comes: 0.5 // how long a dot takes to come, and to go, in seconds (Craig's to set by eye)
};

// ONE SCENE OF THE TOP LAYER, AS A PICTURE. It is told:
//   rate     how many ticks make a second (it must be told)
//   names    the table its names are numbered by (names.js): the book's, so that two of its
//            pictures know which of their dots are the same. Left out: a table of its own
//   comes    how long a dot takes to come and to go, in seconds. Left out: what is settled
//   motion   how far its things' motions go, as a share of what each says. Left out: as said
// BOTH MAY BE TURNED WHILE IT PLAYS: set('comes', seconds), set('motion', share). It then says it
// has been retold: at a tick it was asked about, it would now say otherwise.
// And each dot says HOW LONG IT HAS LEFT, in ticks: a change of page sends it on its way only if it
// will last.
function pictureOf(top, told = {}) {
  const how = toldOver(
    { rate: NOT_SAID, names: NOT_SAID, comes: PICTURE_NUMBERS.comes, motion: 1 },
    told,
    'A picture'
  );
  if (!(how.rate > 0)) throw new Error('A picture must be told its rate: how many ticks make a second');
  const idOf = how.names || numbered();
  const who = top.who();
  let n = 0;
  for (const one of who) n += one.points;
  const home = new Int32Array(n),
    place = new Int32Array(n),
    entity = new Int32Array(n),
    shape = new Int32Array(n),
    // (which holding each row is of, by its number: its entity's standing carries it)
    by = new Int32Array(n),
    // (the row the first place of each holding is in: by which holding, counted from 0)
    first = new Int32Array(who.length);
  {
    let at = 0;
    for (const one of who) {
      first[one.id] = at;
      // (each written so that no name can be taken for another, whatever letters it is made of)
      const h = idOf(JSON.stringify(['home', one.name])),
        e = idOf(JSON.stringify(['entity', one.entity])),
        s = idOf(JSON.stringify(['shape', one.entity, one.shape]));
      for (let i = 0; i < one.points; i++) {
        home[at + i] = h;
        place[at + i] = i;
        entity[at + i] = e;
        shape[at + i] = s;
        by[at + i] = one.id;
      }
      at += one.points;
    }
  }
  // WHAT IT IS MADE OF: its top layer; the row the first place of a holding is in, by the number
  // its points carry ("who"); how many ticks make a second; how long a dot takes to come. Its
  // dots at a tick are worked out from this, here ("pictureAt") and on the graphics card
  // (card-scene.js).
  const asComes = seconds =>
      notLessThanNone(seconds, 'A picture is told how long a dot comes, in seconds'),
    asMotion = share => notLessThanNone(share, 'A picture is told its motion, as a share'),
    made = {
      ...{ top, firstRow: first, rate: how.rate, by },
      ...{ comes: asComes(how.comes), motion: asMotion(how.motion) }
    };
  let retold = 0;
  return {
    ...{ n, home, place, entity, shape, made },
    // (same tick, same answer: dots.js)
    ...{ at: sameAt(pictureAt(made, n), () => retold), was: pictureWas(made, n) },
    get retold() {
      return retold;
    },
    touch() {
      retold++;
    },
    // (turned in the record, so that there is one of each: the graphics card reads it there)
    set: turnedBy('A picture', {
      comes(seconds) {
        made.comes = asComes(seconds);
        retold++;
      },
      motion(share) {
        made.motion = asMotion(share);
        retold++;
      }
    })
  };
}

// A PICTURE'S DOTS AT A TICK, from what it is made of ("made") and how many rows it has ("n"). It
// gives at(tick): the rows are its own, written over at the next asking.
// THE NUMBER A DOT CARRIES, from which round of its place it is. A ROW WITH NO DOT CARRIES -1, so
// no round may: the first round and those after it carry the even numbers, and the rounds before
// the first (a moment may be before the first) the odd ones. Every round has its own number, and
// none is less than 0. (The graphics card says the same: card-scene.js, "written".)
const namedBy = round => (round < 0 ? -2 * round - 1 : 2 * round);

function pictureAt(made, n) {
  const { top, rate } = made,
    worth = 1 / rate,
    d = dots(n),
    // (the row the first place of each holding is in, by the number its points carry)
    first = made.firstRow;
  // HOW ITS DOTS ARE CARRIED (dots.js, "carried"): for each row, which standing carries it (its
  // holding's); which way each of those is turned; and where the middle of each is at the tick,
  // as the top layer says it then.
  if (top.carried && made.by)
    d.carried = {
      by: made.by,
      turns: top.carried.turns,
      mids: new Float64Array(top.carried.middles.length)
    };
  // (each of the book's colours, as red, green and blue)
  const RED = new Float32Array(top.colours.length),
    GREEN = new Float32Array(top.colours.length),
    BLUE = new Float32Array(top.colours.length);
  top.colours.forEach((colour, c) => {
    [RED[c], GREEN[c], BLUE[c]] = colour.rgb;
  });
  const { X, Y, Z, COLOUR, SIZE, STRONG, BEEN, LEFT, BRUSH } = top.points,
    { WHO, PLACE, ROUND } = top.keys;
  // (for each point the top layer holds now, the row it is kept in)
  const ROW = new Int32Array(n);
  return function at(tick) {
    const comes = made.comes,
      motion = made.motion;
    const count = top.at(tick * worth, motion);
    if (d.carried) d.carried.mids.set(top.carried.middles);
    // (a place that holds nothing says nothing, of any prop: so the answer never depends on what
    // was asked before)
    for (const prop of PROPS) d[prop].fill(0);
    d.id.fill(-1);
    d.left.fill(0);
    d.been.fill(0);
    // (One row of numbers at a time. Written all at once for each point, the same work takes
    // five times as long: measured, 1.1 ms a picture against 0.2.)
    for (let p = 0; p < count; p++) ROW[p] = first[WHO[p]] + PLACE[p];
    for (let p = 0; p < count; p++) d.x[ROW[p]] = X[p];
    for (let p = 0; p < count; p++) d.y[ROW[p]] = Y[p];
    for (let p = 0; p < count; p++) d.z[ROW[p]] = Z[p];
    for (let p = 0; p < count; p++) d.r[ROW[p]] = RED[COLOUR[p]];
    for (let p = 0; p < count; p++) d.g[ROW[p]] = GREEN[COLOUR[p]];
    for (let p = 0; p < count; p++) d.b[ROW[p]] = BLUE[COLOUR[p]];
    for (let p = 0; p < count; p++) d.size[ROW[p]] = SIZE[p];
    for (let p = 0; p < count; p++) d.seen[ROW[p]] = STRONG[p];
    for (let p = 0; p < count; p++) d.id[ROW[p]] = namedBy(ROUND[p]);
    for (let p = 0; p < count; p++) d.left[ROW[p]] = LEFT[p] / worth;
    for (let p = 0; p < count; p++) d.been[ROW[p]] = BEEN[p] / worth;
    // (its brush, in ticks: the top layer says it in seconds, and a brush is whole ticks)
    for (let p = 0; p < count; p++) d.brush[ROW[p]] = ticksIn(BRUSH[p], rate);
    // (how much of the dot is here: none on the tick it begins and the tick it ends, all of it
    // once it is "comes" away from both)
    if (comes > 0)
      for (let p = 0; p < count; p++) {
        const near = (BEEN[p] < LEFT[p] ? BEEN[p] : LEFT[p]) / comes;
        d.here[ROW[p]] = near < 1 ? near : 1;
      }
    else for (let p = 0; p < count; p++) d.here[ROW[p]] = 1;
    return d;
  };
}

// WHERE A PICTURE'S DOTS WERE: its second question (dots.js, "WHAT CAN BE ASKED"). For each row,
// where its dot was so many ticks before a tick ("ago": a row of numbers), its own motion as it
// was then and all that carries it held as at the tick. Only where: across and down. The rows it
// gives are its own, written over at the next asking, and are not the rows "at" gives.
function pictureWas(made, n) {
  const { top, rate } = made,
    worth = 1 / rate,
    was = wereOf(n),
    { x, y } = was,
    { X, Y } = top.points,
    { WHO, PLACE } = top.keys;
  return function at(tick, ago) {
    const count = top.at(
      tick * worth,
      made.motion,
      (who, place) => ago[made.firstRow[who] + place] * worth
    );
    x.fill(0);
    y.fill(0);
    for (let p = 0; p < count; p++) {
      const row = made.firstRow[WHO[p]] + PLACE[p];
      x[row] = X[p];
      y[row] = Y[p];
    }
    return was;
  };
}

export { PICTURE_NUMBERS, pictureOf, pictureAt, pictureWas, namedBy };
