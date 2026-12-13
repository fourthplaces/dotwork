/* ============================================================
   A TURN FROM ONE THING TO ANOTHER, in a manner

   One change from one thing to another (change.js), by a river (rivers.js), in the manner it is told: how long it
   takes, how much of a dot is seen on its way, how it is paced, by which kind of river. What takes time is said in
   seconds: a turn is told its screen's rate, and makes them ticks.

   THE ENGINE HAS NO LOOK OF ITS OWN. The page turn Craig judged by eye (five seconds, by a river, its paint dimmed
   to a tenth on its way) was kept here, and every change of state went by it. It is a manner the book names now
   (the-gull.json, "changes": "page"; ledger 11.68). What is here is only what a turn is when nobody says: PLAIN.

   EVERY TURN IS ANOTHER CHANCE, AND ONE NUMBER IS ALL OF IT.
   ============================================================ */
import { CHANGE_NUMBERS, change, whirledAt } from './change.js';
import { riverBetween } from './rivers.js';
import { RIVERS, OTHER_WAYS, ANY_RIVER } from './river-kinds.js';
import { chanceOf } from './chance.js';
import { NOT_SAID, toldOver } from './told.js';
import { ticksIn } from './clock.js';

// A TURN NOBODY HAS SAID ANYTHING OF. What takes time is in seconds.
const PLAIN = {
  duration: 2, // how long the whole turn takes: its window
  ease: CHANGE_NUMBERS.ease, // each dot's ease
  keeps: CHANGE_NUMBERS.keeps, // how closely a dot keeps to its river
  shows: CHANGE_NUMBERS.shows, // how much of a dot that flies to another thing is seen on its way: all
  // how far a dot that only goes drifts, or one that only comes blows in from: none
  drift: CHANGE_NUMBERS.drift,
  // how it is paced (change.js): none said, every dot sets out at once and takes the whole of it
  paces: CHANGE_NUMBERS.paces,
  // how the air a dot goes through is stirred (change.js): none said, it is still. Of its words,
  // "turns" is said here in seconds: how long an eddy takes to turn over
  air: CHANGE_NUMBERS.air,
  // how far a dot that was going somewhere goes on that way, as a share of the page (change.js): none
  onward: CHANGE_NUMBERS.onward,
  // each thing leaves and arrives as itself, without reusing another thing's paint (change.js): off
  apart: CHANGE_NUMBERS.apart,
  // optional per-entity Enter/Exit transition overrides (change.js): { [entityId]: { enter?, exit? } }
  byEntity: CHANGE_NUMBERS.byEntity,
  // how a whirl carries its dots, where the turn goes by one ("river": whirl): { turns }, how
  // many times round a dot that is as far out as most goes (WHIRLED, below, where it does not say)
  whirl: null,
  // which kind of river (river-kinds.js): one of them by its name, or any of them, by chance
  river: ANY_RIVER.id
};
// (the second number that, with a turn's chance, settles which kind of river it goes by)
const KIND_BY_CHANCE = 7;
// (how many seconds an eddy of stirred air takes to turn over, where a turn's air does not say)
const EDDY_TURNS = 5;

const PAGE_WIDE = 2.4;
const riverNamed = name => {
  const kind = [...RIVERS, ...OTHER_WAYS].find(k => k.id === name);
  if (!kind && name !== ANY_RIVER.id) throw new Error('There is no kind of river called ' + name);
  return kind || null;
};

// ONE PAGE TURN, from one thing to another, set out at a tick. It is told:
//   rate      how many ticks make a second (it must be told)
//   comes     how long a dot takes to go out where it is and to come up where it lands, in seconds
//             (it must be told: it is the book's, book.js)
//   stroke    how far back the stroke of a dot that travels reaches, in seconds (none, if not
//             told: it travels as a dot)
//   chance    its chance: a whole number. The same number, the same turn. Or, in its place:
//   random    where to take that number from: a function that gives a number from 0 to 1
//   and any word of a manner (PLAIN), to have it otherwise.
// THE FORK: THROWN OUT, AND GATHERED. What a change asks of a river (change.js, "river"), given by
// what is no river: a dot's way is from where it is, out from the middle of all that is leaving
// (each as far as its own chance has it, and a little round), across to the far side of where it
// is going, and in to its place.
function burstBetween(free, places, chance) {
  const middleOf = dots => {
      let x = 0,
        y = 0;
      for (let i = 0; i < dots.n; i++) {
        x += dots.x[i];
        y += dots.y[i];
      }
      return dots.n ? [x / dots.n, y / dots.n] : [0, 0];
    },
    [ax, ay] = middleOf(free),
    [bx, by] = middleOf(places),
    // (a chance of a place's own: the same place is thrown the same way, whoever asks)
    own = (x, y, n) => {
      const at = Math.sin(x * 127.1 + y * 311.7 + n * 74.7 + chance * 0.013) * 43758.5453;
      return at - Math.floor(at);
    },
    route = (x, y, tx, ty) => {
      const far = PAGE_WIDE * (0.16 + 0.3 * own(x, y, 1)),
        off = Math.hypot(x - ax, y - ay),
        round = (off > 1e-6 ? Math.atan2(y - ay, x - ax) : own(x, y, 2) * 6.2832) + (own(x, y, 3) - 0.5) * 1.6,
        ox = x + Math.cos(round) * far,
        oy = y + Math.sin(round) * far,
        // (on its way in it comes round the place it is going to, from outside it)
        back = Math.atan2(ty - by, tx - bx) + (own(tx, ty, 4) - 0.5) * 1.2,
        reach = far * 0.45,
        ix = tx + Math.cos(back) * reach,
        iy = ty + Math.sin(back) * reach;
      return [
        [x, y],
        [x + (ox - x) * 0.6, y + (oy - y) * 0.6],
        [ox, oy],
        [(ox + ix) / 2, (oy + iy) / 2],
        [ix, iy],
        [tx, ty]
      ];
    };
  return { branches: [], route, riverAt: () => 0, streamAt: () => 0 };
}

// THE FORK: CARRIED ROUND A WHIRL. What a change asks of a river (change.js, "river"), given by
// what is no river: one whirl, about the middle of all that leaves and all it goes to, turning
// one way or the other by chance. NOTHING IS DRAWN FOR A DOT TO KEEP TO. A dot is carried round
// as what goes round a drain is (line.js, "whirledAt"), and all that is settled here is HOW FAR
// ROUND IT GOES IN ALL: what turns freely goes round as one over the square of how far out it
// is, so a dot that is as far out as most goes round "turns" times, one nearer in more (never
// more than WHIRLED.most times that), one farther out less. And of the sweeps that land it on
// its place (they are a whole turn apart), it is given the one nearest to that.
const TAU = Math.PI * 2,
  WHIRLED = { turns: 1, most: 2, least: 0.3, places: 40 },
  WHIRL_CHANCE = { way: 211, across: 223, down: 227 };
function whirlBetween(free, places, chance, told) {
  const { turns } = toldOver({ turns: WHIRLED.turns }, told || {}, 'A whirl');
  if (!Number.isFinite(turns)) throw new Error('A whirl says its turns: a number');
  const all = [free, places],
    many = free.n + places.n || 1,
    sumOf = of => all.reduce((sum, dots) => sum + dots[of].reduce((a, v) => a + v, 0), 0),
    // (its middle: that of all of them, and a little off by chance)
    // (as the graphics card will hold it, to the last place: the card and the processor must
    // mean the very same middle, or a dot that sets out from all but on it goes two ways)
    off = which => (chanceOf(chance, which) - 0.5) * 0.12 * PAGE_WIDE,
    [x, y] = [
      Math.fround(sumOf('x') / many + off(WHIRL_CHANCE.across)),
      Math.fround(sumOf('y') / many + off(WHIRL_CHANCE.down))
    ],
    // (how far out most of them are)
    usual =
      all.reduce((sum, dots) => {
        for (let i = 0; i < dots.n; i++) sum += Math.hypot(dots.x[i] - x, dots.y[i] - y);
        return sum;
      }, 0) / many || 1,
    whirl = { x, y, least: Math.fround(WHIRLED.least * usual) },
    way = chanceOf(chance, WHIRL_CHANCE.way) < 0.5 ? -1 : 1,
    sweep = (ax, ay, bx, by) => {
      const [ra, rb] = [Math.hypot(ax - x, ay - y), Math.hypot(bx - x, by - y)],
        [fa, fb] = [Math.max(ra, whirl.least), Math.max(rb, whirl.least)],
        wants = way * TAU * Math.min(turns * WHIRLED.most, (turns * usual * usual) / (fa * fb)),
        lands = (Math.atan2(by - y, bx - x) - Math.atan2(ay - y, ax - x) - wants) / TAU,
        far = wants + TAU * (lands - Math.floor(lands + 0.5));
      // (a dot is told it is carried by having a sweep at all: so never exactly none)
      return far === 0 ? 1e-6 : far;
    },
    route = (ax, ay, bx, by) => {
      const far = sweep(ax, ay, bx, by);
      return Array.from({ length: WHIRLED.places + 1 }, (_, k) =>
        whirledAt(whirl, ax, ay, bx, by, far, k / WHIRLED.places, [0, 0])
      );
    };
  // (its gusts are its rings: what is as far out sets out together)
  return {
    ...{ branches: [], whirl, sweep, route, streamAt: () => 0 },
    riverAt: (px, py) => Math.floor((3 * Math.hypot(px - x, py - y)) / usual)
  };
}

// ONE FRESH CHANCE, from a source of numbers from 0 to 1. Told none (or null), the source is the
// machine's: this is the one place in the engine that takes from it (chance.js).
const drawTurnChance = random => 1 + Math.floor((random || Math.random)() * 1e6);

// EVERY TURN IS ANOTHER CHANCE, AND ONE NUMBER IS ALL OF IT: which kind of river (if none was
// named), how that river lies, and which dot goes to which place. Told neither, the number is
// drawn fresh ("drawTurnChance").
// It gives the change, the kind of river it went by, and that number.
function pageTurn(from, to, told = {}, tick = 0) {
  const how = toldOver(
    { ...PLAIN, rate: NOT_SAID, comes: NOT_SAID, stroke: 0, chance: NOT_SAID, random: NOT_SAID },
    told,
    'A page turn'
  );
  if (!(how.rate > 0)) throw new Error('A page turn must be told its rate: how many ticks make a second');
  if (!(how.comes >= 0)) throw new Error('A page turn must be told how long a dot comes: seconds');
  if (how.chance !== NOT_SAID && how.random)
    throw new Error('A page turn is told its chance, or where to take it from: not both');
  const named = riverNamed(how.river),
    chance = how.chance !== NOT_SAID ? how.chance : drawTurnChance(how.random),
    went = named || RIVERS[Math.floor(chanceOf(chance, KIND_BY_CHANCE) * RIVERS.length)],
    ticks = seconds => ticksIn(seconds, how.rate);
  const normalizedByEntity = (() => {
    if (!how.byEntity || typeof how.byEntity !== 'object') return null;
    const totalDur = Math.max(0.05, Number(how.duration) || 2);
    const out = {};
    const normPhase = p => {
      if (!p || typeof p !== 'object') return undefined;
      return {
        ...p,
        ...(typeof p.delay === 'number' && Number.isFinite(p.delay) && p.delay > 0
          ? { delay: Math.max(0, Math.min(0.95, p.delay / totalDur)) }
          : {}),
        ...(typeof p.duration === 'number' && Number.isFinite(p.duration) && p.duration > 0
          ? { duration: Math.max(0.03, Math.min(1, p.duration / totalDur)) }
          : {})
      };
    };
    for (const [k, spec] of Object.entries(how.byEntity)) {
      if (!spec || typeof spec !== 'object') continue;
      const enter = normPhase(spec.enter);
      const exit = normPhase(spec.exit);
      if (enter || exit) out[k] = { ...(enter ? { enter } : {}), ...(exit ? { exit } : {}) };
    }
    return Object.keys(out).length > 0 ? out : null;
  })();
  return {
    chance,
    went,
    change: change(
      from,
      to,
      {
        ticks: ticks(how.duration),
        ease: how.ease,
        keeps: how.keeps,
        shows: how.shows,
        drift: how.drift,
        onward: how.onward,
        apart: how.apart,
        byEntity: normalizedByEntity,
        resting: ticks(how.comes),
        brush: ticks(how.stroke),
        paces: how.paces,
        air: how.air ? { ...how.air, turns: (how.air.turns ?? EDDY_TURNS) * how.rate } : how.air,
        chance,
        // (THE FORK: or one of the ways across that is not a river)
        river:
          went.how.way === 'straight'
            ? null
            : went.how.way === 'burst'
              ? (free, places) => burstBetween(free, places, chance)
              : went.how.way === 'whirl'
                ? (free, places) => whirlBetween(free, places, chance, how.whirl)
                : (free, places) => riverBetween(free, places, chance, went.how)
      },
      tick
    )
  };
}

export { PLAIN, riverNamed, drawTurnChance, pageTurn };
