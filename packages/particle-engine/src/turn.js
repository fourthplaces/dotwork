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
import { CHANGE_NUMBERS, change } from './change.js';
import { riverBetween } from './rivers.js';
import { RIVERS, ANY_RIVER } from './river-kinds.js';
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
  // which kind of river (river-kinds.js): one of them by its name, or any of them, by chance
  river: ANY_RIVER.id
};
// (the second number that, with a turn's chance, settles which kind of river it goes by)
const KIND_BY_CHANCE = 7;

const riverNamed = name => {
  const kind = RIVERS.find(k => k.id === name);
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
// EVERY TURN IS ANOTHER CHANCE, AND ONE NUMBER IS ALL OF IT: which kind of river (if none was
// named), how that river lies, and which dot goes to which place. Told neither, the number is
// taken from the machine: this is the one place in the engine that does (chance.js).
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
    chance = how.chance !== NOT_SAID ? how.chance : 1 + Math.floor((how.random || Math.random)() * 1e6),
    went = named || RIVERS[Math.floor(chanceOf(chance, KIND_BY_CHANCE) * RIVERS.length)],
    ticks = seconds => ticksIn(seconds, how.rate);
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
        resting: ticks(how.comes),
        brush: ticks(how.stroke),
        paces: how.paces,
        chance,
        river: (free, places) => riverBetween(free, places, chance, went.how)
      },
      tick
    )
  };
}

export { PLAIN, riverNamed, pageTurn };
