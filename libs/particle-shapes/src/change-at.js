/* ============================================================
   A CHANGE, AT A TICK

   A change is settled once, at the tap (change.js): which dot goes to which, by what way, and when. What that comes
   to is A RECORD: what the change is made of (made.js lists its names). This file works a tick out FROM THAT RECORD
   AND THE TWO THINGS IT GOES BETWEEN, and from nothing else. So does the graphics card (card-change.js): one
   description, two workers-out.

   Nothing here decides anything. Where every dot is, and which dot it is, comes from the record and the tick.
   ============================================================ */
import { PROPS, WERE, dots, wereOf, sameAt } from './dots.js';
import { SOONEST, lineOf, easeOfWay } from './line.js';
import { PAGE } from './page.js';
import { sameTurn } from './standing.js';

// THE FIVE KINDS OF DOT IN A CHANGE, in this order (see "twoEnds" for what each is).
const KINDS = ['same', 'turned', 'became', 'goes', 'comes'];
// HOW A DOT THAT LEAVES OR ARRIVES APART IS CARRIED:
//   0 legacy, 1 whole body on wind, 2 flowing wave on wind, 3 emerges/dissolves in place.
const CARRY = { none: 0, body: 1, flow: 2, place: 3 };

// THE TICK FROM WHICH EVERY DOT OF A CHANGE HAS ARRIVED: its tap, and its length. (The record says
// those two and nothing else of when: whoever needs this sum takes it from here, the graphics card
// too.)
const overAt = made => made.tap + made.lasts;
// WHETHER A CHANGE IS STILL LEAVING THE THING IT SET OUT FROM, asked about a tick: until every dot
// has arrived. And as much longer as is looked back ("back", in ticks): where a dot was so long
// ago may be before it landed. Once it is not, every row is only its place in the thing gone to,
// and the thing left is asked nothing. THIS IS THE ONE PLACE THAT IS DECIDED: where its dots are,
// where they were, the show and the graphics card all go by it.
const leavingAt = (made, tick, back = 0) => tick - back < overAt(made);

// THE ROWS OF "n" THAT "holds" SAYS YES TO, in order: counted into a typed list, so that no list
// of every row is made on the way.
function rowsWhere(n, holds) {
  const rows = new Int32Array(n);
  let count = 0;
  for (let i = 0; i < n; i++) if (holds(i)) rows[count++] = i;
  return rows.slice(0, count);
}

// A CHANGE AT A TICK. "made": what it is made of. "from", "to": the two things it goes between. It
// gives at(tick): its dots then; how often it has been retold; its way, to be read; and "eased",
// "brushed" and "showed": its ease, its brush and how much it shows turned, which are turned in
// the record, so that there is one of each.
function changeAt(made, from, to) {
  // (a dot with no time of its own takes the whole of it)
  const wayOf = () => ({
      ticks: made.lasts,
      ease: made.ease,
      wait: made.wait,
      takes: made.takes,
      rests: made.rests
    }),
    ends = twoEnds(from, to, made);
  // (how often its record was turned: its two ends would then say otherwise)
  let turned = 0;
  const line = lineOf(
    {
      ...ends,
      get retold() {
        return ends.retold + turned;
      }
    },
    wayOf(),
    made.tap,
    made.asides,
    made.air,
    made.whirl
  );
  // ROWS CARRIED APART (whole bodies or flowing waves): stay opaque across visible travel and
  // fade by colour into the page's ground rather than through translucent alpha.
  const carry = made.carry,
    carried = carry ? rowsWhere(carry.length, i => carry[i] > 0) : new Int32Array(0),
    [gr, gg, gb] = PAGE.colour,
    [GOES, COMES] = ['goes', 'comes'].map(name => made.kinds.indexOf(name)),
    clamp01 = t => (t <= 0 ? 0 : t >= 1 ? 1 : t),
    smooth = t => t * t * (3 - 2 * t),
    crush = (c, g, dark) => {
      // (all the way dark is the page's ground, and so is a channel no brighter than it)
      if (dark === 1 || c <= g) return g;
      const rel = clamp01((c - g) / Math.max(1, 255 - g));
      if (!(rel > 0)) return g;
      // (with no dark, the power is one: nothing to raise)
      return g + (255 - g) * (dark === 0 ? rel : Math.pow(rel, 1 + 3.2 * dark)) * (1 - dark);
    };
  const at = carried.length
    ? sameAt(tick => {
        const out = line.at(tick);
        if (!leavingAt(made, tick)) return out;
        const ease = easeOfWay(made),
          since = tick - made.tap,
          { kind, wait, takes, rests } = made,
          { a, b } = ends.ends;
        for (let m = 0; m < carried.length; m++) {
          const i = carried[m],
            k = kind[i];
          if (k !== GOES && k !== COMES) continue;
          const rest = rests[i] || 0,
            gone = (since - wait[i] - rest) / Math.max(SOONEST, takes[i] - 2 * rest),
            share = gone <= 0 ? 0 : gone >= 1 ? 1 : ease(gone),
            u = k === GOES ? share : 1 - share,
            inSpot = carry[i] === 3,
            src = k === GOES ? a : b,
            dark = inSpot
              ? smooth(clamp01(u / 0.92))
              : k === GOES
                ? smooth(clamp01((u - 0.08) / 0.46))
                : smooth(clamp01((u - 0.02) / 0.44)),
            vis = inSpot
              ? 1 - smooth(clamp01((u - 0.86) / 0.14))
              : k === GOES
                ? 1 - smooth(clamp01((u - 0.52) / 0.18))
                : 1 - smooth(clamp01((u - 0.46) / 0.14)),
            taper = 1 - (inSpot ? 0.35 : 0.48) * dark;
          out.r[i] = crush(src.r[i], gr, dark);
          out.g[i] = crush(src.g[i], gg, dark);
          out.b[i] = crush(src.b[i], gb, dark);
          out.size[i] = src.size[i] * taper;
          out.seen[i] = src.seen[i] * vis;
        }
        return out;
      }, () => line.retold)
    : line.at;
  return {
    at,
    was: line.was,
    get retold() {
      return line.retold;
    },
    get way() {
      return line.way;
    },
    eased(next) {
      made.ease = next;
      line.set('way', wayOf());
    },
    brushed(ticks) {
      made.brush = ticks;
      turned++;
    },
    // (how much of a travelling dot is seen on its way, turned: only its sight, "twoEnds". Its
    // wait, time and rests are as they were settled.)
    showed(share) {
      if (made.shows === share) return;
      made.shows = share;
      turned++;
    }
  };
}

// ---------------------------------------------------------------
// THE TWO ENDS of the line, row for row, as each is at a tick; and WHICH DOT each row holds. It
// gives both ends at once, with whether each row is still drawn aside on its way (line.js).
//
// THE FIVE KINDS. (P: the scene left. Q: the scene gone to. "Its place": the row of that scene the
// dot was paired with.)
//
//   kind     its A end            its B end         which dot it is                drawn aside
//   same     its place in P       its place in Q    the one that place holds       never
//   turned   its place in P (1)   its place in Q    its place in Q's (2)           never
//   became   its place in P (1)   its place in Q    its place in Q's (2)           while there
//   goes     its place in P (1)   adrift, unseen    its place in P's, at the tap   while there
//   comes    adrift, unseen       its place in Q    its place in Q's (3)           all the way
//
//   (1) A DOT IS THE DOT IT WAS AT THE TAP. Its place in P counts only while it holds the dot it
//       held at the tap. Before that dot began, and once it is over, the row holds no dot, and
//       nothing is drawn across. So nothing is born in the scene being left.
//   (2) All the way: a dot is named for where it is going. BEFORE THE TAP it is that same dot,
//       under the name it has at the tap, where P had it. What its place in Q held before the
//       tap is nothing to it.
//   (3) From the tap on. Before the tap a dot that only comes is not there.
//
//   A THING THAT IS TURNED ANOTHER WAY IN Q THAN IN P GOES ROUND ("goesRound"): the dots it
//   keeps (same, turned) are carried about its middle as its turn goes from the one to the
//   other, the short way. The ends say which rows, and what each is carried by; the line works
//   it out (line.js, "rounded"). Craig: "like a 3D rotation."
//
//   AN END WHOSE PLACE HOLDS NOTHING at a tick stands on the other end, unseen ("standsOn").
//   HOW LONG A DOT HAS LEFT is that of the dot it is; before the tap, as much longer as the tap is
//   off.
//   ONCE IT IS NO LONGER LEAVING ("leavingAt"), every row is only its place in Q, and P is not
//   asked.
function twoEnds(from, to, made) {
  // ("tick": the tick of the tap)
  const { fromRow, toRow, kind, idA, idB, leftB, tap: tick, grown, carry } = made,
    n = kind.length,
    [SAME, TURNED, BECAME, GOES, COMES] = KINDS.map(name => made.kinds.indexOf(name)),
    // AN END: its dots as they are at a tick. And for each row, the place it stands on at that
    // tick: a row ("row") of its own scene, or of the other end's ("away"); and whether it is
    // unseen there ("dark").
    // Which dot a row holds, how long it has left and how long it has been, are the same at both
    // ends: so the one end is made with the other's three rows for those ("named").
    endOf = named => ({
      dots: named
        ? { ...dots(n), id: named.id, left: named.left, been: named.been }
        : dots(n),
      row: new Int32Array(n),
      away: new Uint8Array(n),
      dark: new Uint8Array(n)
    }),
    B = endOf(),
    A = endOf(B.dots),
    drawn = new Uint8Array(n),
    stir = new Uint8Array(n),
    both = { a: A.dots, b: B.dots, drawn, stir };

  // WHERE AN END STANDS: on its own place, if that holds its dot. If not, on the other end's
  // place, unseen; and with no other place, on its own, unseen.
  // (And an end whose place has the dot it had, only unseen now, stays on that place, unseen:
  // "its". A dot that has gone out of sight has not gone anywhere, and one that is on its way
  // from it does not leave its way.)
  const standsOn = (end, i, holds, own, others, its = false) => {
    const stays = holds || its || others < 0;
    end.row[i] = stays ? own : others;
    end.away[i] = stays ? 0 : 1;
    end.dark[i] = holds ? 0 : 1;
  };
  // THE ROWS THAT GO ROUND. A row that stays with its thing (same, turned), whose thing is
  // carried by a standing at both ends (dots.js, "carried"), and is turned another way at the
  // one than at the other. Which rows those are is settled the first time both ends are asked;
  // at a tick, such a row goes round only while each end stands on its own place ("on").
  // It says, for the line: for each such row, which standing carries it at each end ("a", "b");
  // which way each standing is turned, and where its middle is at the tick ("turnsA", "midsA",
  // and the same of B); and how deep each end's dot is at the tick ("za", "zb": asked where
  // its dots were, an end says only across and down).
  const round = {
    ...{ rows: null, on: new Uint8Array(n), a: new Int32Array(n), b: new Int32Array(n) },
    ...{ turnsA: null, turnsB: null, midsA: null, midsB: null },
    ...{ za: new Float32Array(n), zb: new Float32Array(n) }
  };
  function goesRound(p, q) {
    if (!p.carried || !q.carried) return null;
    if (!round.rows) {
      const rows = [];
      for (let i = 0; i < n; i++) {
        const [a, b, k] = [fromRow[i], toRow[i], kind[i]];
        if ((k !== SAME && k !== TURNED) || a < 0 || b < 0) continue;
        const [sa, sb] = [p.carried.by[a], q.carried.by[b]];
        if (sa < 0 || sb < 0 || sameTurn(p.carried.turns, sa * 5, q.carried.turns, sb * 5)) continue;
        round.a[i] = sa;
        round.b[i] = sb;
        rows.push(i);
      }
      round.rows = Int32Array.from(rows);
    }
    if (!round.rows.length) return null;
    for (const i of round.rows) {
      round.on[i] = A.away[i] || B.away[i] ? 0 : 1;
      round.za[i] = p.z[fromRow[i]];
      round.zb[i] = q.z[toRow[i]];
    }
    [round.turnsA, round.midsA] = [p.carried.turns, p.carried.mids];
    [round.turnsB, round.midsB] = [q.carried.turns, q.carried.mids];
    return round;
  }
  // WHICH DOT A ROW HOLDS, how long that dot has left, and how long it has been that dot.
  const named = (i, id, left, been) => {
    B.dots.id[i] = id;
    B.dots.left[i] = left;
    B.dots.been[i] = been;
  };
  const leftOf = (scene, row) => scene.left[row];
  // HOW LONG A ROW'S DOT HAS BEEN, from how long the dot whose name it has has been: a dot that
  // only comes was no dot before the tap.
  const beenAs = (k, been, now) => (k === COMES ? Math.min(been, now - tick) : been);
  function whichDot(i, p, q, holdsA, holdsB, now, itsA) {
    const a = fromRow[i],
      b = toRow[i],
      k = kind[i],
      travels = k === TURNED || k === BECAME,
      early = now < tick;
    // (a dot that travels is no dot once its place in P holds another dot than it held at the
    // tap, or none: "itsA". Unseen there, it is still that dot)
    if (travels ? !itsA : early && k === COMES) return named(i, -1, 0, 0);
    // HOW LONG IT HAS BEEN THIS DOT. A dot that travels is one dot from before the tap to after
    // the window, the dot it set out as: so as long as that one has been. Any other, as long as
    // the dot whose name it has; but a dot that only comes was no dot before the tap.
    if (early && travels) return named(i, idB[b], leftB[b] + (tick - now), p.been[a]);
    if (holdsB) {
      const its = q.id[b],
        been = travels && its === idB[b] ? p.been[a] : q.been[b];
      return named(i, its, leftOf(q, b), beenAs(k, been, now));
    }
    // (A DOT THAT ONLY GOES HAS ONLY AS LONG LEFT AS ITS GOING TAKES: so a change that sets out
    // from this one while it goes does not send it anywhere, as it sends no dot that will not
    // last: change.js, "lasting". It goes on going.)
    if (holdsA || itsA) {
      const goes = k === GOES ? tick + made.wait[i] + made.takes[i] - now : Infinity;
      return named(i, p.id[a], Math.min(leftOf(p, a), Math.max(goes, 0)), p.been[a]);
    }
    named(i, -1, 0, 0);
  }
  // Each row, at a tick: whether its place in each scene holds its dot; so where each end stands,
  // which dot it is, and whether it is drawn aside.
  function stand(p, q, now) {
    const pSeen = p.seen,
      qSeen = q.seen,
      pid = p.id;
    for (let i = 0; i < n; i++) {
      const a = fromRow[i],
        b = toRow[i],
        k = kind[i],
        // (the same dot in both scenes: whatever dot its place holds. Any other: only the dot its
        // place held at the tap.)
        itsA = a >= 0 && pid[a] >= 0 && (k === SAME || pid[a] === idA[a]),
        holdsA = itsA && pSeen[a] > 0,
        holdsB = b >= 0 && qSeen[b] > 0;
      standsOn(A, i, holdsA, a, b, itsA);
      standsOn(B, i, holdsB, b, a, b >= 0);
      // (a dot that flies, while it is that dot; and one that drifts off or blows in: below)
      // (but not one that grows out of its own thing, or sinks back into it: that is carried with
      // its thing, change.js, "grownOfItself")
      const isDrawn =
        !(grown && grown[i]) && (k === COMES || (itsA && (k === BECAME || k === GOES))) ? 1 : 0;
      drawn[i] = isDrawn;
      stir[i] = isDrawn && !(carry && carry[i] === CARRY.place) ? 1 : 0;
      whichDot(i, p, q, holdsA, holdsB, now, itsA);
    }
  }
  // SO MANY PROPS OF AN END ("props"), FROM THE PLACE IT STANDS ON: a row of its own scene
  // ("own"), or of the other end's ("others"); and none, for a row that stands on no place. Into
  // "into", prop by prop.
  function fromStood(end, own, others, props, into) {
    const { row, away } = end;
    for (const prop of props) {
      const mine = own[prop],
        theirs = others[prop],
        out = into[prop];
      for (let i = 0; i < n; i++) {
        const r = row[i];
        out[i] = r < 0 ? 0 : away[i] ? theirs[r] : mine[r];
      }
    }
  }
  // THE END A DOT DOES NOT HAVE IS A WAY OFF ON THE WIND ("drift": change.js). A dot that only
  // goes has no place in Q: its B end is its place in P, and so far from it. A dot that only
  // comes has no place in P: its A end is its place in Q, and so far from it. So the one drifts
  // off as it fades, and the other blows in as it appears, by the line, as any dot goes.
  const drift = made.drift,
    adrift = [GOES, COMES].map(which =>
      rowsWhere(n, i => kind[i] === which && (drift.x[i] !== 0 || drift.y[i] !== 0))
    );
  function drifted(a, b) {
    for (const i of adrift[0]) {
      b.x[i] += drift.x[i];
      b.y[i] += drift.y[i];
    }
    for (const i of adrift[1]) {
      a.x[i] += drift.x[i];
      a.y[i] += drift.y[i];
    }
  }
  // (once every dot has arrived, every row stands on its own place in Q, if it has one)
  const inQ = { row: toRow, away: new Uint8Array(n) };
  // HOW SEEN EACH END IS. An end that is not there is not seen. And a dot that is less seen on its
  // way lets go of its old place where it is, and comes up in its new one where it lands: as it
  // lets go, its old end is less and less seen; and its new end is as little seen until it has
  // landed there. The line does the rest, as for any dot.
  const { wait, takes, rests } = made,
    smooth = t => t * t * (3 - 2 * t);
  function sight(now) {
    // (read from the record at each asking: it may be turned while the change goes, "showed")
    const shows = made.shows,
      dims = shows < 1,
      As = A.dots.seen,
      Bs = B.dots.seen,
      since = now - tick;
    for (let i = 0; i < n; i++) {
      if (A.dark[i]) As[i] = 0;
      if (B.dark[i]) Bs[i] = 0;
      // (only a dot that leaves its thing for another: a thing that stays is in full sight)
      if (!dims || kind[i] !== BECAME) continue;
      // (how far it has let go of its old place, and how far it has come up in its new one: each
      // from none to all)
      const own = since - wait[i],
        rest = rests[i],
        long = takes[i],
        gone = rest > 0 ? (own <= 0 ? 0 : own >= rest ? 1 : smooth(own / rest)) : own > 0 ? 1 : 0,
        come =
          rest > 0
            ? own >= long
              ? 1
              : own <= long - rest
                ? 0
                : smooth((own - long + rest) / rest)
            : own >= long
              ? 1
              : 0;
      As[i] *= 1 + (shows - 1) * gone;
      Bs[i] *= shows + (1 - shows) * come;
    }
  }
  // THE BRUSH OF A DOT THAT TRAVELS (docs/particle-blocks-api.md, 16.4). A stroke is the trail of
  // a dot's own motion, and A TRAIL CANNOT LENGTHEN, OR SHORTEN, FASTER THAN TIME PASSES. So a
  // travelling dot's brush goes toward its target by a tick a tick: toward the change's own
  // ("brush", which may be turned while it goes) while it is on its way, from what its place in
  // P had at the tap; and toward what its place in Q has, once it has landed. A dot that was
  // carried sets out with none, and its stroke grows from where it left: it does not reach back
  // into the carrying. (Every other kind of dot has the brush of its two ends, as every prop:
  // the line does that.)
  //   BEFORE IT SETS OUT it is not yet travelling: it has the brush P gives it now, as every
  //   prop. (P may itself be a turn still going, and its brush changing.)
  //   ONCE IT HAS LANDED, IT IS THE DOT THAT TRAVELLED ONLY WHILE ITS PLACE STILL HOLDS THAT DOT.
  //   A dot given again at that place is another dot, with that place's own brush.
  const toward = (a, b, by) => (a < b ? Math.min(b, a + by) : Math.max(b, a - by)),
    { brushAtTap } = made;
  // (both ends say it: so wherever the dot is along its way, that is its brush)
  function brushed(q, now) {
    const As = A.dots.brush,
      Bs = B.dots.brush,
      qb = q.brush,
      travelling = made.brush;
    for (let i = 0; i < n; i++) {
      const a = fromRow[i],
        b = toRow[i],
        k = kind[i];
      if (k === BECAME && a >= 0 && b >= 0) {
        const sets = tick + wait[i] + rests[i],
          lands = tick + wait[i] + takes[i] - rests[i];
        if (now < sets) continue;
        if (now < lands) As[i] = Bs[i] = toward(brushAtTap[a], travelling, now - sets);
        else if (q.id[b] === idB[b])
          As[i] = Bs[i] = toward(
            toward(brushAtTap[a], travelling, lands - sets),
            qb[b],
            now - lands
          );
        else As[i] = Bs[i] = qb[b];
      } else if (carry && carry[i] === CARRY.body) {
        const sets = tick + wait[i],
          lands = sets + takes[i];
        if (k === GOES && a >= 0 && now >= sets)
          As[i] = Bs[i] = toward(brushAtTap[a], travelling, now - sets);
        else if (k === COMES && b >= 0) {
          if (now < lands) As[i] = Bs[i] = travelling;
          else if (q.id[b] === idB[b]) As[i] = Bs[i] = toward(travelling, qb[b], now - lands);
          else As[i] = Bs[i] = qb[b];
        }
      }
    }
  }
  // EVERY DOT HAS ARRIVED: each row is its place in Q, and only the B end is asked for.
  function arrived(now) {
    const q = to.at(now);
    fromStood(inQ, q, q, PROPS, B.dots);
    for (let i = 0; i < n; i++) {
      const b = toRow[i];
      // (as long as its place's dot has been)
      if (b >= 0) named(i, q.id[b], leftOf(q, b), beenAs(kind[i], q.been[b], now));
      else named(i, -1, 0, 0);
    }
    // (a dot that landed last is still letting its stroke go)
    brushed(q, now);
  }
  // BOTH ENDS AT A TICK, in one working-out. Nothing is kept from one asking to the next: so a
  // knob turned between two askings is always heard. And it has been retold whenever either scene
  // has (line.js).
  // WHERE BOTH ENDS WERE: the second question (dots.js). Each row's dot, so many ticks before
  // a tick ("ago"), with all that carries it held as at the tick. WHICH PLACE EACH END STANDS ON
  // IS AS AT THE TICK: which dot a row holds, and whether it is there, are not asked of then.
  // Only where that place was. The two scenes are asked the same question, each of its own rows.
  const agoA = new Float32Array(from.n),
    agoB = new Float32Array(to.n),
    WAS = {
      a: wereOf(n),
      b: wereOf(n),
      drawn,
      stir
    },
    // (both ends on the place in Q, and nothing drawn aside)
    LANDED = { a: WAS.b, b: WAS.b, drawn: null, stir: null };
  function were(now, ago) {
    agoA.fill(0);
    agoB.fill(0);
    let most = 0;
    for (let i = 0; i < n; i++) {
      if (fromRow[i] >= 0) agoA[fromRow[i]] = ago[i];
      if (toRow[i] >= 0) agoB[toRow[i]] = ago[i];
      if (ago[i] > most) most = ago[i];
    }
    // (no way reaches back to before its dot landed: every row is its place in Q, as at the tick)
    if (!leavingAt(made, now, most)) {
      const q = to.was(now, agoB);
      fromStood(inQ, q, q, WERE, WAS.b);
      return LANDED;
    }
    const [pNow, qNow] = [from.at(now), to.at(now)];
    stand(pNow, qNow, now);
    WAS.round = goesRound(pNow, qNow);
    const p = from.was(now, agoA),
      q = to.was(now, agoB);
    fromStood(A, p, q, WERE, WAS.a);
    fromStood(B, q, p, WERE, WAS.b);
    drifted(WAS.a, WAS.b);
    return WAS;
  }
  return {
    n,
    ends: { a: A.dots, b: B.dots },
    get retold() {
      return (from.retold || 0) + (to.retold || 0);
    },
    // WHOSE WAY ACROSS THE CHANGE IS ITS OWN (the formula, line 3): a dot that leaves its thing
    // for another was told to go. A dot that stays with its thing, as that thing is moved to its
    // new place or shown as its next picture, is carried: the THING was told.
    own: Uint8Array.from(kind, (k, i) => (k === BECAME || (carry && carry[i] > 0) ? 1 : 0)),
    was: were,
    at(now) {
      both.round = null;
      if (!leavingAt(made, now)) arrived(now);
      else {
        const p = from.at(now),
          q = to.at(now);
        stand(p, q, now);
        both.round = goesRound(p, q);
        fromStood(A, p, q, PROPS, A.dots);
        fromStood(B, q, p, PROPS, B.dots);
        drifted(A.dots, B.dots);
        sight(now);
        brushed(q, now);
      }
      return both;
    }
  };
}

export { KINDS, CARRY, overAt, leavingAt, changeAt };
