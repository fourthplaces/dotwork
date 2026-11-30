/* ============================================================
   THE LINE: how a dot gets from one dot to another

   Craig: "dot needs to get from A -> B. There is a path defined there, I suspect, and then a step function."
   "that's all a property of 'transition this A dot to B dot'. X, Y, Z, Color are all transition props."

   A line takes an A dot to a B dot, prop by prop:

         value at this tick  =  A's value + (B's value - A's value) x ease( how far through its time it is )

   EVERY PROP GOES THROUGH THAT ONE LINE. Nothing here knows that x is a place and r is a colour. A dot that appears
   is one whose A dot is not seen; one that disappears, whose B dot is not seen. Which A dot goes to which B dot is
   decided before this is asked anything: here it is the first to the first, the second to the second.

   It is worked out from the tick and nothing else, so one tick back is only a smaller number.

   AN END THAT MOVES. Craig: "A B that moves". An end need not stand still: it is anything that holds dots (dots.js,
   "WHAT CAN BE ASKED"). The line is given each end as that end is at this tick. So a dot leaves as its A dot was going,
   and arrives as its B dot is going. And a line is such a thing too: so it may be an end, and one may set out from
   another still going.
   ============================================================ */
import { PROPS, WERE, dots, wereOf, sameAt } from './dots.js';
import { easeOf } from './ease.js';
import { turnedBy } from './told.js';
import { turned, turnBetween } from './standing.js';


// A DOT CARRIED ROUND A WHIRL (Craig, 29 November: "Wondering if the animations are also by force
// as well? Like swirl"). A whirl is not a path drawn for a dot to keep to. It is what water does
// round a drain, and air round a low: WHAT GOES ROUND KEEPS ITS TURNING, so the nearer the middle
// it is, the quicker it goes round: as one over the square of how far out it is. A dot goes from
// its A end to its B end so:
//     how far out it is     goes straight from the one to the other
//     how far round it is   it sweeps so far in all ("sweep": settled at the tap, turn.js), and
//                           of that, at any moment, its share is how much turning it has done:
//                           the sum of one over the square of how far out it was. For a dot that
//                           goes evenly out or in, that sum comes to (share x out at B) / (out now).
// So it is worked out from how far along a dot is and nothing else. Its two ends are as they are
// now: if they have moved round since the tap, the sweep is that much more or less, so that it
// lands on its place ("off": never as much as half a turn).
//   "whirl": where its middle is (x, y), and the least a dot counts as being out ("least": at the
//   very middle, one over the square would be without end).
// Written into "into": across and down.
function whirledAt(whirl, ax, ay, bx, by, sweep, share, into) {
  const [vax, vay, vbx, vby] = [ax - whirl.x, ay - whirl.y, bx - whirl.x, by - whirl.y],
    [ra, rb] = [Math.hypot(vax, vay), Math.hypot(vbx, vby)],
    [c, s] = [Math.cos(sweep), Math.sin(sweep)],
    // WHICH WAY ITS A END IS FROM THE MIDDLE (one long). At the very middle it is no way: then as
    // if it had been where its B end is, before the sweep.
    [ux, uy] =
      ra > 0
        ? [vax / ra, vay / ra]
        : rb > 0
          ? [(vbx * c + vby * s) / rb, (vby * c - vbx * s) / rb]
          : [1, 0],
    // (and that, swept: how far round from there its B end is, is how far off the sweep is)
    [wx, wy] = [ux * c - uy * s, ux * s + uy * c],
    off = rb > 0 ? Math.atan2(wx * vby - wy * vbx, wx * vbx + wy * vby) : 0,
    [fa, fb] = [Math.max(ra, whirl.least), Math.max(rb, whirl.least)],
    round = (sweep + off) * ((share * fb) / (fa + (fb - fa) * share)),
    out = ra + (rb - ra) * share,
    [rc, rs] = [Math.cos(round), Math.sin(round)];
  into[0] = whirl.x + out * (ux * rc - uy * rs);
  into[1] = whirl.y + out * (ux * rs + uy * rc);
  return into;
}

// A WAY: how the dots go.
//   ticks   how many ticks a dot takes to get from its A dot to its B dot
//   ease    one of the eases by name, or four numbers, or a function of its own. Left out: easeInOut
//   wait    how many ticks a dot waits before it sets out: one number for all, or one for each dot.
//           Left out: none
//   takes   how many ticks each dot takes, if they are not all to take "ticks": one for each dot.
//           (Craig: "within ... those 3 seconds, some transitions may be faster than others.")
//   rests   how many ticks a dot rests at each end of its own time: one number, or one for each.
//           For that long after it is due it is still where it was, and for as many at the end it
//           is already where it is going; it goes in between. Left out: none
//   back    for each dot, yes or no: it goes its way AS A DOT THAT GOES THE OTHER WAY, PLAYED
//           BACKWARDS: its ease from the other end. (Craig: "Arriving would mirror the decay
//           element ... One function. Mirrored.") Left out: none does

// (Every word of a way, for refusing one it has not: a slip would send a dot nowhere, unsaid.)
const WAY_SAYS = ['ticks', 'ease', 'wait', 'takes', 'rests', 'back'];
// A WAY AS IT WAS TOLD, looked over: the same thing is handed back, since whoever told it may turn
// what is in it while the line goes.
const lookedOver = way => {
  for (const word in way)
    if (!WAY_SAYS.includes(word)) throw new Error('A way has nothing called ' + word);
  if (!(way.ticks >= 0)) throw new Error('A way must say its ticks: how long a dot takes');
  return way;
};

// HOW MANY TICKS THE WHOLE OF A WAY TAKES: until the last dot has arrived. (Worked out from the way as
// it is now.)
const ticksOf = way => {
  const ticks = Math.max(1, way.ticks),
    wait = way.wait,
    takes = way.takes,
    each = wait && typeof wait !== 'number';
  if (!takes && !each) return ticks + (wait || 0);
  let most = 0;
  for (let i = 0, n = (takes || wait).length; i < n; i++)
    most = Math.max(most, (takes ? takes[i] : ticks) + (each ? wait[i] || 0 : wait || 0));
  return most;
};

// THE LEAST TIME A DOT'S OWN GOING MAY TAKE, in ticks, once its rests are taken off: so that how far
// along it is, is never a share of nothing. (The graphics card is told it too: card-change.js.)
const SOONEST = 1e-6;
// THE AIR TAKES HOLD OF A DOT AS IT LEAVES, AND LETS IT GO AS IT LANDS: over this much of its way
// at the start it comes to push it fully, and over this much at the end it stops. So a dot sets
// out from exactly where it was and lands exactly on its place, and at neither end is it moved
// suddenly. (The graphics card is told them too.)
const AIR_TAKES = 0.3,
  AIR_LETS_GO = 0.4,
  // (and of how many waves the air may be made, at the most: the card keeps room for so many)
  AIR_WAVES_MOST = 12;
// THE EASE OF A WAY: easeInOut, if it says none.
const easeOfWay = way => easeOf(way.ease ?? 'easeInOut');

// A LINE FROM ONE THING TO ANOTHER, setting out at the tick "began".
//
// ITS WAY MAY BE TURNED WHILE IT GOES: set('way', way). Then it would say otherwise about every tick it has been
// asked about. So it says how often it has been RETOLD ("retold"): a number that is another one
// whenever its way is, or an end it set out from has been. Whoever keeps what it said, so as not to
// ask twice, lets go of that when the number moves. (An end that says nothing of it always says the
// same.)
//
// IT MAY BE DRAWN ASIDE: A PATH. The one line, used on itself: from A toward a dot V1, from V1
// toward a dot V2, ... from the last of them to B; and the line again between each two of those;
// and again, until one dot is left. That is a curve from A to B that is drawn toward each V in
// turn. It never goes outside them: nothing overshoots. Each V is said as how far ASIDE of the
// straight way it stands, so that the path moves with its ends. EACH PROP HAS A PATH OF ITS OWN
// ("asides": for each prop that has one, the places it is drawn toward, in turn; each a row for
// every dot). A place to be drawn toward, and a look to wear on the way (less seen, smaller), are
// different things: they need not be the same number of places. It is worked out in one go; tests
// hold that it is the same as the line on the line on the line.
//
// THE TWO ENDS OF A LINE are given as ONE thing ("ends"), which says both ends at once, row for
// row. It is what a line is made of, and this is all a line asks of it:
//   n              how many rows
//   at(tick)       { a, b, drawn }: the dots of each end at that tick; and "drawn" (it may be
//                  nothing), for each dot, whether it is still drawn aside. One that is not goes
//                  the straight way.
//   was(tick, ago) { a, b, drawn }: where each end's dots were (dots.js, the second question)
//                  And "round" (it may be nothing): the rows whose thing is turned another way
//                  at B than at A, and what carries each at either end. Such a dot does not
//                  go the straight way: it is carried round ("rounded", below).
//   own            (it may say none) for each dot, whether its way along the line is its own
//   retold         (it may say none) a number that is another one whenever it would say otherwise
// (Two things that hold dots, row for row, are such ends: playground/demos/transition-room/lines.js.)
//
// THE AIR IT GOES THROUGH MAY BE STIRRED ("air": it may be nothing. change.js, "airOf", says what
// it is): then a dot that is drawn aside is pushed aside by the air too, across and down, by where
// it is and when.
// AND SOME OF ITS DOTS MAY BE CARRIED ROUND A WHIRL ("whirl": it may be nothing): where its
// middle is, and for each dot how far round it sweeps ("sweep": none, and it goes as any dot).
function lineOf(ends, way, began, asides = {}, air = null, whirl = null) {
  lookedOver(way);
  const n = ends.n,
    mine = dots(n),
    SHARE = new Float32Array(n),
    // (where its dots were, when that is asked)
    WAS = wereOf(n);
  for (const p in asides) if (!PROPS.includes(p)) throw new Error('A dot has no prop called ' + p);
  // (for each number of places some prop has: the weights of the line used on itself that many
  // times over, which are how many ways there are to choose. Props drawn toward as many places as
  // each other have the same weights.)
  const weighed = new Map(),
    pathOf = {};
  for (const p of PROPS) {
    const rows = asides[p];
    if (!rows || !rows.length) continue;
    const K = rows.length;
    let w = weighed.get(K);
    if (!w) {
      const ways = [];
      let c = 1;
      for (let j = 1; j <= K; j++) {
        c = (c * (K + 2 - j)) / j;
        ways.push(c);
      }
      weighed.set(
        K,
        (w = { K, ways, W: rows.map(() => new Float32Array(n)), down: new Float64Array(K + 2) })
      );
    }
    pathOf[p] = { rows, W: w.W };
  }
  // (which dots are drawn aside at all: most are not, and nothing is worked out for them)
  const bent = [];
  for (let i = 0; i < n; i++) {
    let any = false;
    for (const p in pathOf) {
      for (const row of pathOf[p].rows)
        if (row[i]) {
          any = true;
          break;
        }
      if (any) break;
    }
    if (any) bent.push(i);
  }
  const BENT = Int32Array.from(bent);
  // HOW MUCH EACH DOT IS DRAWN TOWARD EACH V, from how far along it is ("SHARE"). "live": for
  // each dot, whether it is still drawn aside; all of them, if it is not said.
  function weighedBy(live) {
    for (const { K, ways, W, down } of weighed.values())
      for (let m = 0; m < BENT.length; m++) {
        const i = BENT[m],
          share = SHARE[i],
          drawn = share > 0 && share < 1 && (!live || live[i]);
        if (!drawn) {
          for (let j = 0; j < K; j++) W[j][i] = 0;
          continue;
        }
        down[0] = 1;
        for (let q = 1; q <= K + 1; q++) down[q] = down[q - 1] * (1 - share);
        let up = 1;
        for (let j = 0; j < K; j++) {
          up *= share;
          W[j][i] = ways[j] * up * down[K - j];
        }
      }
  }
  // HOW FAR ALONG EACH DOT IS at a tick, into "SHARE"; and so how much it is drawn toward each V.
  // "ago" (it may be nothing): for each dot, how many ticks before the tick it is asked about; of
  // those, only a dot whose way along the line is its own ("own": a row of yes and no; all of
  // them, if there is none) is as far along as it was then. (Dots that set out together are as
  // far along as each other: worked out once.)
  function along(tick, live, ago, own) {
    const ease = easeOfWay(way),
      ticks = Math.max(1, way.ticks),
      wait = way.wait,
      each = wait && typeof wait !== 'number',
      takes = way.takes,
      rests = way.rests,
      rested = rests && typeof rests !== 'number',
      back = way.back;
    let was = NaN,
      wasBack = false,
      share = 0;
    for (let i = 0; i < n; i++) {
      const rest = rested ? rests[i] || 0 : rests || 0,
        since = tick - (ago && (!own || own[i]) ? ago[i] : 0) - began,
        gone =
          (since - (each ? wait[i] || 0 : wait || 0) - rest) /
          Math.max(SOONEST, (takes ? takes[i] : ticks) - 2 * rest);
      const turned = !!(back && back[i]);
      if (gone !== was || turned !== wasBack) {
        was = gone;
        wasBack = turned;
        share = gone <= 0 ? 0 : gone >= 1 ? 1 : turned ? 1 - ease(1 - gone) : ease(gone);
      }
      SHARE[i] = share;
    }
    weighedBy(live);
  }
  // THE ONE LINE: so many props ("props"), each the same way, from the two ends into "out".
  function laid(props, a, b, out) {
    for (let k = 0; k < props.length; k++) {
      const p = props[k],
        pa = a[p],
        pb = b[p],
        to = out[p],
        path = pathOf[p];
      for (let i = 0; i < n; i++) {
        const s = SHARE[i];
        to[i] = s <= 0 ? pa[i] : s >= 1 ? pb[i] : pa[i] + (pb[i] - pa[i]) * s;
      }
      if (path)
        for (let j = 0; j < path.rows.length; j++) {
          const f = path.rows[j],
            w = path.W[j];
          for (let m = 0; m < BENT.length; m++) {
            const i = BENT[m];
            to[i] += w[i] * f[i];
          }
        }
    }
    return out;
  }
  // A DOT WHOSE THING GOES ROUND. Its thing is turned one way at A and another at B, and is
  // carried by a standing at each (standing.js). ONE ANIMATION IDEA, NOT TWO: each part of how
  // the thing stands is a number that goes from the one to the other.
  //     where its middle is   straight, as every number goes
  //     which way it is turned   round, the short way
  //     where the dot is from its middle, before the turn   straight: so how big the thing is,
  //                           how it is stretched, and all that goes on inside it, go as before
  // And the dot is its middle, and that, turned. So a thing turned half round comes round, and
  // does not shrink to nothing on the way. Where the two turns are the same turn this is the
  // straight way exactly, and such rows are not here at all (change-at.js, "goesRound").
  // "round": which rows, and what carries each. "a", "b": the two ends' rows. "out": written
  // over, across and down; and deep, if it has it. (An end asked where its dots were says no
  // depth: then each is as deep as it is now, which "round" says.)
  const VA = [0, 0, 0],
    VB = [0, 0, 0],
    Q = [0, 0, 0, 1];
  function rounded(round, a, b, out) {
    const { rows, on, turnsA, turnsB, midsA, midsB } = round,
      [az, bz] = [a.z || round.za, b.z || round.zb];
    for (let m = 0; m < rows.length; m++) {
      const i = rows[m],
        s = SHARE[i];
      if (!on[i] || s <= 0 || s >= 1) continue;
      const ta = round.a[i] * 5,
        tb = round.b[i] * 5,
        ca = round.a[i] * 3,
        cb = round.b[i] * 3,
        [da, db] = [turnsA[ta + 4], turnsB[tb + 4]];
      // (each end's dot from its thing's middle, with its thing's turn taken off; in a scene
      // as deep as it was said, before it is made so many times deeper)
      const ax = a.x[i] - midsA[ca],
        ay = a.y[i] - midsA[ca + 1],
        bx = b.x[i] - midsB[cb],
        by = b.y[i] - midsB[cb + 1];
      turned(turnsA, ta, ax, ay, (az[i] - midsA[ca + 2]) / da, VA, true);
      turned(turnsB, tb, bx, by, (bz[i] - midsB[cb + 2]) / db, VB, true);
      turnBetween(turnsA, ta, turnsB, tb, s, Q);
      for (let j = 0; j < 3; j++) VA[j] += (VB[j] - VA[j]) * s;
      turned(Q, 0, VA[0], VA[1], VA[2], VA);
      out.x[i] = midsA[ca] + (midsB[cb] - midsA[ca]) * s + VA[0];
      out.y[i] = midsA[ca + 1] + (midsB[cb + 1] - midsA[ca + 1]) * s + VA[1];
      const deep = da + (db - da) * s;
      if (out.z) out.z[i] = midsA[ca + 2] + (midsB[cb + 2] - midsA[ca + 2]) * s + deep * VA[2];
    }
  }
  // THE DOTS A WHIRL CARRIES: each from where the one end is to where the other is, round the
  // whirl's middle ("whirledAt"). "live": which dots are on their way at all.
  const WHIRLED = [0, 0],
    swept = whirl ? Int32Array.from([...whirl.sweep.keys()].filter(i => whirl.sweep[i] !== 0)) : null;
  function whirled(a, b, live, out) {
    for (let m = 0; m < swept.length; m++) {
      const i = swept[m],
        s = SHARE[i];
      if (s <= 0 || s >= 1 || (live && !live[i])) continue;
      whirledAt(whirl, a.x[i], a.y[i], b.x[i], b.y[i], whirl.sweep[i], s, WHIRLED);
      out.x[i] = WHIRLED[0];
      out.y[i] = WHIRLED[1];
    }
  }
  // A DOT ON ITS WAY THROUGH STIRRED AIR is pushed aside by it: the sum of the air's waves at the
  // place it is on its own way, at its own tick ("ago", "own": as in "along"). "live": which
  // dots are on the wind at all; all of them, if it is not said.
  const smooth = t => (t >= 1 ? 1 : t * t * (3 - 2 * t));
  function stirred(tick, live, ago, own, out) {
    const { waves, push } = air,
      [xs, ys] = [out.x, out.y];
    for (let i = 0; i < n; i++) {
      const s = SHARE[i];
      if (s <= 0 || s >= 1 || (live && !live[i])) continue;
      const since = tick - (ago && (!own || own[i]) ? ago[i] : 0) - began,
        held = smooth(s / AIR_TAKES) * smooth((1 - s) / AIR_LETS_GO),
        [x, y] = [xs[i], ys[i]];
      let across = 0,
        down = 0;
      for (let m = 0; m * 4 < waves.length; m++) {
        const k = m * 4,
          by = Math.cos(waves[k] * x + waves[k + 1] * y + waves[k + 2] * since + waves[k + 3]);
        across += push[m * 2] * by;
        down += push[m * 2 + 1] * by;
      }
      xs[i] = x + across * held;
      ys[i] = y + down * held;
    }
  }
  let retellings = 0;
  const retold = () => retellings + (ends.retold || 0);
  return {
    n,
    began,
    // WHAT IT IS MADE OF (made.js): its two ends, the tick it set out at, and the places it is
    // drawn toward. (Its way is its knob.)
    made: { ends, began, asides, air, whirl },
    get way() {
      return way;
    },
    set: turnedBy('A line', {
      way(to) {
        way = lookedOver(to);
        retellings++;
      }
    }),
    get retold() {
      return retold();
    },
    // (same tick, same answer: dots.js)
    at: sameAt(tick => {
      const { a, b, drawn, round } = ends.at(tick);
      along(tick, drawn, null, null);
      laid(PROPS, a, b, mine);
      if (round) rounded(round, a, b, mine);
      if (whirl) whirled(a, b, drawn, mine);
      if (air) stirred(tick, drawn, null, null, mine);
      // (which dot it is: the dot it is going to be; or, going to be none, the dot it was. It
      // lasts as long as the sooner of the two. And it has been as long as the dot it is: the
      // one whose name it has.)
      const { id, left, been } = mine;
      for (let i = 0; i < n; i++) id[i] = b.id[i] >= 0 ? b.id[i] : a.id[i];
      for (let i = 0; i < n; i++) left[i] = a.left[i] < b.left[i] ? a.left[i] : b.left[i];
      for (let i = 0; i < n; i++) been[i] = b.id[i] >= 0 ? b.been[i] : a.been[i];
      return mine;
    }, retold),
    // WHERE ITS DOTS WERE: the second question (dots.js). Only where a dot is, across and down:
    // which dot it is, and every other number, are as at the tick and are not asked here. A DOT
    // WHOSE WAY ALONG THE LINE IS ITS OWN (the ends say which) is so far along as it was then.
    // Any other is carried along the line: it is as far along as it is at the tick, and only
    // its ends were elsewhere.
    was(tick, ago) {
      const { a, b, drawn, round } = ends.was(tick, ago);
      along(tick, drawn, ago, ends.own);
      laid(WERE, a, b, WAS);
      if (round) rounded(round, a, b, WAS);
      if (whirl) whirled(a, b, drawn, WAS);
      if (air) stirred(tick, drawn, ago, ends.own, WAS);
      return WAS;
    },
    done: tick => tick - began >= ticksOf(way)
  };
}

export { SOONEST, AIR_TAKES, AIR_LETS_GO, AIR_WAVES_MOST, ticksOf, lineOf, easeOfWay, whirledAt };
