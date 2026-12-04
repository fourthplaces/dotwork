/* ============================================================
   WHAT IS SHOWN: the fourth owner

   Craig's record names four owners (docs/particle-ledger.md, 2.1): the drawing, the dots moving, the scene that holds
   them, and THE STORY'S TIMING. This is that one. It owns:

     WHAT IS SHOWN AT A TICK     a scene of the book; from a tap, the change from it; and when that is let go, the scene
                                 it came to
     WHEN A CHANGE IS LET GO     a stroke's length after its window: so the strokes are its own, and what it gives
                                 at a tick is their answer. Who works them out, it is told: the processor
                                 (strokes.js), or the graphics card (card-strokes.js, by way of a painter)

   Each turn is made in the manner said for it (turn.js; the nearest said holds), by the book's rate.

   WHAT IT KEEPS. One thing: what was tapped (every turn made, each with the tick it was made at, where it went, its
   one chance and what the show was told then). What is shown at a tick is worked out from that and from the tick,
   and from nothing else: so it may be asked about any tick, in any order, a tick back or a tick on, however far.

   A TAP IS THE RECORD; A CHANGE IS ONLY HELD. A change is a great deal (a line for every dot), and it is a sum of
   what it set out from, where it goes, its chance and its tick: the same told, the same change. So a few are held,
   those last asked for, and one let go is made again when a tick asks for it. ("I should be able to define at any
   point where the frames stand so I can ... animate back in time or forward in time.")

   It has no clock. Whoever shows it says which tick it is (clock.js has the sums for that).
   ============================================================ */
import { PLAIN, riverNamed, pageTurn } from './turn.js';
import { leavingAt } from './change-at.js';
import { createStrokes } from './strokes.js';
import { NOT_SAID, toldOver, turnedBy, notLessThanNone } from './told.js';
import { STREAK, ticksIn } from './clock.js';

// AND HOW LONG A STROKE IS: the show's to be told, since it settles when a change is let go. In
// SECONDS, as a change's window is: a tick is one picture of whatever screen is showing it, and a
// stroke told in ticks was twice as long on a screen of 60 pictures a second as on one of 120.
// The book's rate makes it ticks, for the strokes. (Not told: as long as any streak nobody says,
// clock.js.)
const SHOWN = { stroke: STREAK };
// How many changes are held besides those the one asked for is made of: the ones last asked for.
const CHANGES_HELD = 2;

// THE BOOK, SHOWN. "book": its pictures (book.js). Its rate, and how long a dot takes to come and
// go, are the book's: the show reads them of it and changes nothing of it. It is told:
//   page      the page shown before anything is tapped
//   chance    every turn's chance, if all are to be the same turn; or, in its place:
//   random    where each turn's chance is taken from (turn.js); told neither, from the machine
//   stroke    how many seconds long a stroke is
//   strokes   who works its strokes out: a maker of strokes. Told "tail", how many ticks long
//             a stroke is, it gives a thing that is asked at(thing, tick) for the way each
//             dot came; says how long a stroke is ("tail", in ticks, which may be set); and
//             lets go of what it keeps when it is told ("letGo"). Not told: the engine's own,
//             on the processor (strokes.js). On the graphics card, a painter's (painter.js)
//   and any of what was judged. (Of those, how long a turn takes, "duration", is the show's for
//   a page of which the book says none: where the book says the duration of the move to a page,
//   that holds.)
function createShow(book, told = {}) {
  const how = toldOver(
    // (a plain turn; over it the manner the book says for every scene; over that, what it is told)
    { ...PLAIN, ...SHOWN, page: 0, chance: NOT_SAID, random: NOT_SAID, strokes: createStrokes },
    { ...book.ownChange, ...told },
    'A show'
  );
  riverNamed(how.river);
  if (!(how.page >= 0 && how.page < book.count))
    throw new Error('The book has no page ' + how.page + ': it has ' + book.count);
  // HOW FAR BACK IS KEPT: as far as any stroke reaches. That is the stroke of paint that travels
  // (what a show is told, "stroke"), or the longest brush the book's own paint has, whichever is
  // more. Nobody tells it: a short brush on one thing must not cut another's stroke short.
  // (in whole ticks, by the one sum that makes seconds ticks: clock.js)
  const ticks = seconds => ticksIn(seconds, book.rate),
    farthest = () => ticks(Math.max(how.stroke, book.brushMost || 0)),
    // (a stroke is a whole number of ticks, and not less than none: said in seconds)
    wholeTicks = seconds =>
      ticks(notLessThanNone(seconds, 'A show is told how long a stroke is, in seconds')) / book.rate;
  how.stroke = wholeTicks(how.stroke);
  const strokes = how.strokes({ tail: farthest() }),
    judged = Object.keys(PLAIN),
    mayTurn = [...judged, ...Object.keys(SHOWN)],
    // WHAT WAS TAPPED: every turn, with the tick it was made at, the page it goes to and the page
    // it left; the earliest first.
    turns = [],
    // THE CHANGES HELD: of a turn, what a page turn made of it. The one last asked for is last.
    held = new Map();

  const lastAt = tick => {
    let found = null;
    for (const turn of turns) if (turn.tick <= tick) found = turn;
    return found;
  };
  // A TURN'S CHANGE: held, or made again. From the change of the turn before, if it set out from
  // that ("under"), and so on down; else from the scene it left. By its own chance, and as the
  // show was told when it was tapped ("told").
  function changeOf(turn) {
    let made = held.get(turn);
    held.delete(turn);
    if (!made) {
      const from = turn.under ? changeOf(turn.under) : book.picture(turn.left);
      made = pageTurn(from, book.picture(turn.page), { ...turn.told, random: NOT_SAID }, turn.tick);
    }
    held.set(turn, made);
    return made.change;
  }
  // (what a change is made of is held with it; of the rest, only those last asked for)
  function letGoBut(turn) {
    const needed = new Set();
    for (let one = turn; one; one = one.under) needed.add(one);
    let spare = [...held.keys()].filter(one => !needed.has(one)).length - CHANGES_HELD;
    for (const one of [...held.keys()]) if (spare > 0 && !needed.has(one) && spare--) held.delete(one);
  }
  // A CHANGE IS LET GO WHEN NO STROKE LOOKS BACK INTO IT: not at the end of its window, but a
  // stroke's length after. (A stroke looks back so many ticks, and the scene come to can only say
  // where its own dots were then, not where a travelling one was.)
  // (The one place that says how long that is: change-at.js. A turn keeps how long its change
  // lasts, so that one long over is not made again only to be asked.)
  const going = (turn, tick) => leavingAt(turn, tick, strokes.tail);
  // WHAT IS SHOWN AT A TICK. Before the first turn: the page the show was made on.
  function shown(tick) {
    const turn = lastAt(tick);
    if (!turn) return book.picture(how.page);
    if (!going(turn, tick)) return book.picture(turn.page);
    const change = changeOf(turn);
    letGoBut(turn);
    return change;
  }
  const page = tick => {
    const turn = lastAt(tick);
    return turn ? turn.page : how.page;
  };
  // A TAP: to a page, at a tick. Tapped while a change is still going, the next sets out from that
  // change, which goes on under it. Tapped at a tick before turns already made (stepped back, and
  // tapped there), those are gone. Nothing, if it is already going to that page.
  // (to a page by its number; or to a scene by its name, from wherever it is)
  // IN WHAT MANNER, the nearest said holds, word by word: a plain turn; the book's own manner;
  // what the show was told; over those what that scene says (said.js); over that, what is said
  // with this tap ("manner": one the book has named, or its words).
  function tap(to, tick, manner) {
    if (typeof to === 'string') to = book.named(to);
    // (or to a state said here and now: a scene of the book with what stands otherwise. book.js)
    else if (to && typeof to === 'object') to = book.state(to);
    // (the book's scenes do not go round: what comes after the last is for whoever taps to say)
    if (!(Number.isInteger(to) && to >= 0 && to < book.count))
      throw new Error('The book has no scene ' + to + ': it has ' + book.count + ', counted from 0');
    if (to === page(tick)) return null;
    while (turns.length && turns[turns.length - 1].tick > tick) held.delete(turns.pop());
    const before = lastAt(tick),
      told = {
        ...Object.fromEntries(judged.map(name => [name, how[name]])),
        ...book.change(to),
        ...(manner === undefined ? {} : book.manner(manner)),
        rate: book.rate,
        comes: book.comes,
        stroke: how.stroke
      },
      turn = {
        tick,
        page: to,
        left: page(tick),
        // (the turn whose change it sets out from, if that is still going)
        under: before && going(before, tick) ? before : null,
        told,
        // (its change: held, or made again. Asked for, it is the one held last)
        get change() {
          return changeOf(turn);
        }
      },
      made = pageTurn(
        turn.under ? changeOf(turn.under) : book.picture(turn.left),
        book.picture(to),
        { ...told, chance: how.chance, random: how.random },
        tick
      );
    // (its one chance is kept, and it is all of it: turn.js. And when its change began and how
    // long it lasts, as the change's own record says them: "tap", "lasts")
    told.chance = made.chance;
    Object.assign(turn, { chance: made.chance, went: made.went, tap: tick, lasts: made.change.lasts });
    held.set(turn, made);
    turns.push(turn);
    letGoBut(turn);
    return turn;
  }
  // WHAT IT WAS TOLD MAY BE TURNED WHILE IT PLAYS, by name. Most of it is heard at the next tap.
  // Heard at once: how long a stroke is; and the ease, which the change now going takes too (and
  // so says it has been retold).
  // WHAT MAY BE TURNED WHILE IT PLAYS: what was judged, and how long a stroke is. Each is kept as
  // it is told, for the turns to come; and these are looked over, or heard at once:
  const kept = name => value => (how[name] = value),
    set = turnedBy('A show', {
      ...Object.fromEntries(mayTurn.map(name => [name, kept(name)])),
      duration(seconds) {
        how.duration = notLessThanNone(seconds, 'A show is told how long a turn takes, in seconds');
      },
      river(name) {
        riverNamed(name);
        how.river = name;
      },
      stroke(seconds) {
        // (a stroke is a whole number of ticks)
        how.stroke = wholeTicks(seconds);
        strokes.set('tail', farthest());
        // (and every turn hears it: it is the brush of their travelling paint. A change that
        // is held is told now; one made again is told as its turn was)
        for (const turn of turns) turn.told.stroke = how.stroke;
        for (const made of held.values()) made.change.set('brush', ticks(how.stroke));
      },
      ease(value) {
        // (the turn last made hears it, and looks it over; a turn to come is told it)
        const last = turns[turns.length - 1];
        if (last) {
          last.told.ease = value;
          last.change.set('ease', value);
        }
        how.ease = value;
      }
    });
  return {
    // the dots to paint at a tick, each with the way it came (strokes.js)
    at: tick => strokes.at(shown(tick), tick),
    shown,
    page,
    // (the state it is showing or going to at a tick, by its name)
    state: tick => book.names[page(tick)],
    // the turn last made at or before a tick; and that turn, if its change is what is shown then
    last: lastAt,
    turning: tick => {
      const turn = lastAt(tick);
      return turn && going(turn, tick) ? turn : null;
    },
    tap,
    // (it is done with: what its strokes keep is given back. On a graphics card that is room on
    // the card, and the changes only this show needed.)
    letGo: () => strokes.letGo(),
    set,
    get settings() {
      return Object.fromEntries(mayTurn.map(name => [name, how[name]]));
    },
    // (how many turns were tapped: all of them; and how many changes are held now)
    get taps() {
      return turns.length;
    },
    get kept() {
      return held.size;
    }
  };
}

export { createShow };
