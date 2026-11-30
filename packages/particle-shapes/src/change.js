/* ============================================================
   A CHANGE OF PAGE

   A CHANGE is one line (line.js) between two scenes. Once, at the tap, it settles what the line is given; and after
   the tap nothing more is decided: where every dot is, and which dot it is, comes from the tick and nothing else.
   (The design is docs/particle-named-dots.md, section 6, with docs/particle-coming-and-going.md.)

   WHAT A CHANGE IS
     - What is the same in both scenes is not touched. An entity in another form of itself keeps its dots, and goes
       straight.
     - The rest goes BY RIVERS AND DELTAS. Craig: "From A to B, find your nearest river that flows into the nearest
       delta." The river is made from what is free to travel and where it is free to go (it is given: rivers.js).
       Which dot goes to which place is by chance, among what is free. What is left over, when the scenes have
       different amounts, goes or comes where it is.
     - ONE WINDOW for the whole of it. Inside it each dot has a wait and a length of its own. Craig: "We fit
       everything in, we'll say 3 seconds, but within ... those 3 seconds, some transitions may be faster than others."
     - Both scenes keep moving, and what is being left goes on moving.

   WHAT IT GOES BETWEEN is any two things that hold dots and say whose each is (dots.js, "WHAT CAN BE ASKED"). A change
   is such a thing too: so a change may set out from a change still going.

   A DOT SETS OUT ONLY IF IT WILL LAST THE WAY. Each dot says how many ticks it has left. At the tap, a dot and the dot
   it would become travel as one only if both will last the window. If either will not, they are not paired: the old
   one goes where it is, as it would have at rest, and the new one comes where it is. So every dot that sets out
   arrives, and is one dot from before the tap to after the window.

   IT IS MADE IN FOUR STEPS, each a function below, in this order:
     heard            how it is to go: what is settled, and what was asked over it
     atTheTap         the two scenes as they are at the tap, and which of their dots will last the window
     paired           which dot goes to which
     waysAndTimes     each dot's way, and its time
   What those four settle is a record: what the change is made of. Where its dots are at a tick is worked out from
   that record alone, in a file of its own (change-at.js).
   ============================================================ */
import { ticksOf, AIR_WAVES_MOST, whirledAt } from './line.js';
import { KINDS, leavingAt, changeAt } from './change-at.js';
import { toldOver, turnedBy, notLessThanNone } from './told.js';
import { chanceOf } from './chance.js';
import { nearestFirst } from './nearest.js';
import { PAGE } from './page.js';

// EVERYTHING A CHANGE MAY BE TOLD. A name that is not here is refused.
const CHANGE_NUMBERS = {
  // THE WINDOW: how many whole ticks the whole change takes. The last dot arrives on its last
  // tick.
  ticks: 360,
  // Each dot's ease: a name, four numbers, or a function of its own. Flat at both ends, so that a
  // dot leaves as its A dot was going and arrives as its B dot is going. (Not quite flat, and a
  // dot far from its river starts with a jolt.)
  ease: [0.3, 0, 0.6, 1],
  // (from, to) -> THE RIVER for this change. "from" and "to" are what is free to travel and where
  // it is free to go, each as where its dots are ({ n, x, y }); what is the same in both scenes is
  // not among them. It gives
  //   route(x, y, tx, ty)          the way through it from one place to another, as points
  //   riverAt(x, y)                which of its rivers claims a place
  //   streamAt(x, y, 'up' or 'down')   if it is more than one stream: which stream claims the paint
  //                                at a place ('up'), or a place to be gone to ('down')
  //   branches                     its streams and rivers as drawn lines, for whoever draws it
  // None: every way is straight.
  // (OR IT IS A WHIRL, AND NO RIVER: it says "whirl", where its middle is and the least a dot
  // counts as being out; and "sweep(x, y, tx, ty)": how far round a dot from one place to another
  // is carried. Then a dot that travels is not drawn toward anything: it is carried round, line.js,
  // "whirledAt". Its "route" is that way as points, for what only drifts.)
  river: null,
  // HOW FAR BACK THE STROKE OF A DOT THAT TRAVELS REACHES, in ticks: its brush while it is on its
  // way from one thing to another (change-at.js, "travellingBrush"). None: it travels as a dot.
  brush: 0,
  // At how many places along its way through the river a dot is drawn to it.
  places: 20,
  // How closely a dot keeps to its river (0: straight to its place).
  keeps: 1,
  // How much less closely than that a dot may keep, by chance: so that a stream has some width.
  loose: 0.3,
  // How much of a dot that leaves its thing for another is seen on its way (1: all of it, all the
  // way). Less, and it goes out of sight where it is, goes so, and comes up where it lands, in
  // the colour of the place it has come to. Craig: "fade out during transition into almost black
  // and then fade into the color that they find themselves in." "it's jarring to see colors fly
  // around". ONLY PAINT THAT FLIES TO ANOTHER THING. A thing that stays, in whatever form, is in
  // full sight: "The entities that are solid shouldn't fade."
  shows: 1,
  // EVERYTHING ARRIVES ON THE WIND, AND LEAVES ON IT. How far a dot that only goes drifts as it
  // fades, and from how far a dot that only comes blows in as it appears: a share of the page's
  // width (each dot a little less or more, by chance). By the river, if there is one: the first
  // of the way a dot that flew from there would take, or the last of the way to there. None
  // (0): it fades where it is. Craig: "If a particle is not used, then it kind of fades away in
  // whatever direction, or it blows and gets reused, and this reuse is like wind coming in."
  drift: 0,
  // How many ticks such a dot takes to go out of sight WHERE IT IS, before it sets out, and to
  // come up WHERE IT LANDS, once it is there (never more than a third of its own time each).
  // Craig: "the colors should only fade in when they're actually in position."
  resting: 60,
  // WHEN EACH DOT SETS OUT, AND HOW LONG IT TAKES, as shares of the window. None: all at once,
  // each the whole of it. (PACED, below, is what each of these is when it is not said.)
  //   least, most  the least and the most of the window a dot takes
  //   far          a way this long or longer takes the most; a shorter one less, in proportion:
  //                so dots go at about one speed
  //   uneven       how much more or less a dot takes than that, by chance (0.3: up to 15% either
  //                way)
  //   gusts        each dot sets out at a time of its own, by chance (0); or all the dots one
  //                river has claimed set out together, each river at its own time (1); or between
  //   late         how much of the time a dot has over it may wait before it sets out (1: any of
  //                it; 0: none, so every dot sets out at the tap, and one with less far to go is
  //                there the sooner)
  paces: null,
  // THE AIR A DOT GOES THROUGH IS STIRRED: on its way a dot is pushed aside by it, as what the wind
  // carries is. (STIRRED, below, is what each of these is when it is not said.) None: still air.
  //   stirs     how far aside a dot is pushed, at the most: a share of the page's width
  //   eddies    how wide an eddy is: a share of the page's width
  //   turns     how many ticks an eddy takes to turn over
  // Craig, 29 November: "there's more of a force part of transitions that we can include ... A
  // natural movement." Only a dot on the wind: one that leaves its thing for another, one that
  // drifts off, one that blows in. A thing that stays is carried whole, and is not stirred.
  air: null,
  // A DOT THAT WAS GOING SOMEWHERE GOES ON THAT WAY ("onward"): how far, as a share of the page's
  // width (each dot a little less or more, by chance). None (0): a dot sets out down its way from
  // wherever it is, whichever way it was going. Craig, 29 November, of waves whose paint runs
  // along them: "they should be moving in the direction they're heading ... the waves all just
  // lift away." Which way a dot is heading is ITS OWN MOTION at the tap (its second question,
  // dots.js: what its stroke shows), not what carries it. So:
  //   a dot that becomes another   sets out the way it was heading, and is turned onto its way
  //                                from there; and comes in to its place the way that place's
  //                                dot is heading (HEADED says how its way is bent)
  //   a dot that only goes         drifts off the way it was heading, and not by the river
  //   a dot that only comes        blows in from behind where its dot is heading
  // A dot that stands has no heading, and goes as it did. (A whirl carries its dots round: a dot
  // that becomes another by a whirl is not turned by this.)
  onward: 0,
  // PAINT IS LET GO, AND THEN GATHERED ("gathered": 1; 0, as it was). Craig, 30 November: "if
  // they're moving in one direction, and they're pointed in a specific direction, that is the
  // direction that they should be headed. And if they are stationary, like just static dabs, they
  // should just drift apart and then move where they gravitate to next, just like a particle
  // engine." So, of the paint that is free at the change, and by no river:
  //   a dot that was heading somewhere   goes on that way ("onward": how far)
  //   a dot that stands                  drifts off, each its own way: so they drift apart
  //                                      ("apart": how far, as a share of the page's width)
  //   and then                           each is drawn to its place: the place NEAREST WHERE THAT
  //                                      LEFT IT (no farther than "reach", if that is said). It
  //                                      comes in to a place whose dot is heading somewhere from
  //                                      behind it: so it lands going that dot's way.
  //   what no place takes                only goes: the same way, farther ("drift"), and thins out
  //   a place no paint takes             is made of paint that only comes: the same, backwards
  // ITS WAY IS ONE CURVE (line.js, "a path"): from where it is, drawn toward where it was going,
  // then toward its place (LET_GO says where). It sets out with the motion it had and no other,
  // and lands with none of its own: so nothing starts or stops with a jolt. (A way, and a dot's
  // pace along it: not a dot pushed about tick by tick. Nothing is stepped.)
  gathered: 0,
  apart: 0,
  // PAINT THAT IS NOT HANDED ON GOES, AND THE NEW COMES ("reuses"): of the paint that is free at a
  // change, the share that is used again for another thing, and flies there (1: all that can be;
  // 0: none of it). Craig, 23 November, asked "Should paint that the story does not hand on stop
  // travelling, and simply go and come?": "Yes, go and come." And, 21 November: "a particle can
  // only go so far." (The ledger, 6.12 and 5.2.) What is not used again only goes, where it is and
  // the way it was heading; and what it would have made only comes. (This engine pairs free paint
  // by chance, the whole page over: so used again, the sea's paint is the gull's, and is seen to
  // lift into her. Craig, 29 November: "the waves all just lift away.")
  reuses: 1,
  // A PARTICLE CAN ONLY GO SO FAR ("reach"): paint is used again only by a place no farther from
  // it than this, as a share of the page's width, and the nearest first. Craig, 21 November: "It's
  // slightly jarring to see particles fly across the screen ... a particle can only go so far."
  // (The ledger, 5.2.) What has no place so near only goes; and a place with no paint so near is
  // made of paint that only comes. None (0): by chance, however far, as it was.
  reach: 0,
  // PAINT THAT ONLY GOES LEAVES AS PAINT THAT TRAVELS LEAVES, AND PAINT THAT ONLY COMES ARRIVES AS
  // IT ARRIVES ("alike": 1; 0, as it was: it fades evenly all its way). So with "shows" less than
  // 1 a dot that only goes sinks to that where it is, then drifts on and is gone; and one that
  // only comes blows in no more seen than that, and comes up where it lands: each resting at
  // each end of its own time as a travelling dot does ("resting"). Craig, 23 November: "Arriving
  // would mirror the decay element ... One function. Mirrored." And: "the colors should only fade
  // in when they're actually in position." (The ledger, 6.7, 5.7 and 5.18.)
  alike: 0,
  // Which chance it is: another number, and other dots go to other places.
  chance: 1
};
// HOW A CHANGE IS PACED, where it is told to be: what each of these is when it is not said. (How
// Craig judged the book's page turn is not here: it is a page turn's, turn.js.)
const PACED = { least: 0.3, most: 0.7, far: 1, uneven: 0, gusts: 0, late: 1 };
// HOW THE AIR IS STIRRED, where it is told to be: what each of these is when it is not said.
const STIRRED = { stirs: 0.04, eddies: 0.3, turns: 300 };
// THE FIVE KINDS OF DOT IN A CHANGE (change-at.js says what each is), each by its number.
const [SAME, TURNED, BECAME, GOES, COMES] = KINDS.keys();
// A dot that becomes another, only goes or only comes HAS A TIME OF ITS OWN within the window. One
// that is the same, or hers in another form, takes the whole of it.
const hasItsOwnTime = kind => kind === BECAME || kind === GOES || kind === COMES;
// A dot that becomes another LEAVES ITS THING FOR ANOTHER: it is less seen on its way, if the
// change says so ("shows"). A dot that stays with its thing is not: Craig, 28 November, "The
// entities that are solid shouldn't fade."
const leavesItsThing = kind => kind === BECAME;

// THE SMALL NUMBERS OF A CHANGE, each said once.
// A dot is sent on a journey only if it will last the window, and this many ticks over: so that it
// is never caught by the last rounding of when its end is.
const OVER = 2;
// TO TELL THAT AN ENTITY IS THE SAME PAINTING, only somewhere else or another size: so many of her
// places are looked at; of those, so many at the least must be in both pictures; and they must be,
// on the average, no farther than this from where the same place is in the other (in shares of how
// wide she is).
const SAME_PAINTING = { looks: 48, least: 4, off: 0.08 };
// How far a dot of an entity in another form of itself may go to a place of hers, in shares of
// how wide she is.
const HERS_REACH = 3;
// A dot's share of the window is never less than this; and it rests at each end of its own time
// for no more than one part in so many of it.
const LEAST_SHARE = 0.02,
  REST_PART = 3;
// THE SECOND NUMBER OF EACH CHANCE (OWN_CHANCE): so that how loosely a dot keeps, how long it takes, when it
// sets out, and when its river sets out are each a chance of their own. (And the order paint is
// handed out in, at each end: two more, from the turn's own chance.)
const OWN_CHANCE = { keeps: 19, takes: 29, river: 23, sets: 31, turnA: 101, turnB: 102 };
// (and of a dot that drifts: which way it would have gone, how far it drifts, and, with no
// river, which way the wind of this change blows)
const DRIFT_CHANCE = { place: 41, far: 43, wind: 47 };
// WHICH WAY A DOT IS HEADING ("onward"): from where it was so many ticks ago ("back") to where it
// is. One that has gone less than "least" of the page's width in that time is hardly heading
// anywhere: it counts for as much less (none, if it stands).
// HOW ITS WAY IS BENT BY IT: what a weight on a spring does that is given a push, and then stops
// dead (critically damped): out quickly, the farthest at "peak" of its way, and back slowly. By
// "home" of its way it is being brought in, and at its end it is in: so it lands on its place.
// (A shape, for the way; a dot's pace along it is its ease's. Nothing is stepped.)
const HEADING = { back: 4, least: 0.0006 },
  HEADED = { peak: 0.18, home: 0.55, chance: 73 };
// THE WAY OF A DOT THAT IS LET GO AND THEN GATHERED ("gathered"), as the places it is drawn toward
// in turn (line.js: the curve never goes outside them). EIGHT, the two ends with them: where it
// is, twice (so it sets out with no motion but what it had); where it was going, three times (so
// it goes that way first, and is hardly drawn to its place until it has: "drift apart and THEN
// move"); from behind its place; and its place, twice (so it lands with no motion of its own).
// So six between its ends: "places".
// A dot that only goes, or only comes, has one end only, and goes the one way: how far along it
// each of the seven is ("alone").
// And of a dot that stands: which way it drifts, and how far, are each a chance of its own; the
// least it drifts is so much of the most.
const LET_GO = { places: 6, alone: [0, 0, 0.2, 0.4, 0.6, 0.8, 1, 1] },
  APART = { way: 79, far: 83, least: 0.4 };
const headedAt = s => {
  if (s <= 0 || s >= 1) return 0;
  const out = (s / HEADED.peak) * Math.exp(1 - s / HEADED.peak),
    t = Math.max(0, (s - HEADED.home) / (1 - HEADED.home));
  return out * (1 - t * t * (3 - 2 * t));
};
// (and of each wave of the air: which way it runs, how long it is, where it begins, how quickly
// it runs and which way)
const AIR_CHANCE = { way: 53, long: 59, begins: 61, quick: 67, back: 71 };
// THE AIR IS SO MANY WAVES, of two sizes: those as long as an eddy is wide, and as many again of
// half that, half as strong. (The graphics card has room for as many: card-change.js.)
// "turn": which way it runs, as a share of a half turn (a wave that runs the other way round is
// the same wave): each size's waves evenly round, and the two sizes not alike.
const AIR_WAVES = [
  ...Array.from({ length: 5 }, (_, j) => ({ size: 1, strong: 1, turn: j / 5 })),
  ...Array.from({ length: 4 }, (_, j) => ({ size: 0.45, strong: 0.5, turn: (j + 0.37) / 4 }))
].slice(0, AIR_WAVES_MOST);

// A CHANGE: from one thing to another, told how, at a tick (the tap).
function change(from, to, told = {}, tick = 0) {
  const how = heard(told),
    atTap = atTheTap(from, to, tick, how),
    pairs = paired(from, to, atTap, how),
    times = waysAndTimes(pairs, atTap, how),
    { n, fromRow, toRow, kind } = pairs,
    // (how long it lasts: every dot was fitted into the window, in "waysAndTimes")
    window_ = ticksOf({ ticks: how.ticks, wait: times.wait, takes: times.takes }),
    // WHAT IT IS MADE OF: all that was settled, as one record. What is worked out at a tick reads
    // this and nothing else, here (change-at.js) and on the graphics card (card-change.js). The
    // tick of the tap, and how many ticks it lasts: said here, and nowhere else. For each row,
    // which row of each scene it is and which kind;
    // which dot each scene's row held at the tap, and how long that dot of the scene come to
    // had left; when each row sets out, how long it takes and how long it rests; the places it
    // is drawn toward; how much of a travelling dot is seen; and its ease, which may be turned.
    made = {
      ...{ tap: tick, lasts: window_, kinds: KINDS },
      ...{ fromRow, toRow, kind, idA: atTap.idA, idB: atTap.idB, leftB: atTap.leftB },
      // (which rows grow out of their own thing, or sink back into it: "grownOfItself")
      grown: pairs.grown,
      ...{ wait: times.wait, takes: times.takes, rests: times.rests },
      ...{ asides: times.asides, drift: times.drift, shows: how.shows, ease: how.ease },
      alike: how.alike > 0,
      gathered: how.gathered > 0,
      ...{ brush: how.brush, brushAtTap: atTap.brushAtTap, air: airOf(how), whirl: times.whirl }
    },
    worked = changeAt(made, from, to);
  // A CHANGE IS A THING THAT HOLDS DOTS (dots.js, "WHAT CAN BE ASKED"), AND IT SAYS MORE: see "A
  // CHANGE ALSO SAYS", there.
  return {
    n,
    at: worked.at,
    // (where its dots were: the second question, dots.js)
    was: worked.was,
    done: now => !leavingAt(made, now),
    // (whether it still asks the thing it set out from, looked back so many ticks: change-at.js)
    leaving: (now, back = 0) => leavingAt(made, now, back),
    get retold() {
      return worked.retold;
    },
    // (its way is to be read. Only its ease may be turned while it goes: its window, and each
    // dot's wait and time, were settled when it was made.)
    get way() {
      return worked.way;
    },
    get ease() {
      return made.ease;
    },
    // (and how far back the stroke of its travelling dots reaches, in ticks: read at each
    // asking, so it is heard at once)
    get brush() {
      return made.brush;
    },
    // ITS EASE AND ITS BRUSH MAY BE TURNED WHILE IT GOES: then it is retold.
    set: turnedBy('A change', {
      ease: next => worked.eased(next),
      brush: ticks =>
        worked.brushed(notLessThanNone(ticks, 'A change is told its brush, in ticks'))
    }),
    // (when it set out and how long it lasts: its record's)
    began: made.tap,
    lasts: made.lasts,
    from,
    to,
    fromRow,
    toRow,
    rowsIn: other => (other === from ? fromRow : other === to ? toRow : null),
    ...whoseRows(from, to, pairs),
    count: pairs.count,
    kindOf: i => KINDS[kind[i]],
    river: pairs.river,
    made
  };
}
// WHOSE EACH ROW IS, so that a change may be an end of another change: it is headed for its B dot,
// and is that dot's. (A dot that only goes is nobody's place: it keeps only whose entity it was.)
function whoseRows(from, to, pairs) {
  const { n, fromRow, toRow } = pairs,
    whose = {
      home: new Int32Array(n),
      place: new Int32Array(n),
      entity: new Int32Array(n),
      // (and which shape of its entity, if the thing it goes to says so)
      ...(to.shape ? { shape: new Int32Array(n) } : {})
    };
  for (let i = 0; i < n; i++) {
    const b = toRow[i];
    whose.home[i] = b >= 0 ? to.home[b] : -1;
    whose.place[i] = b >= 0 ? to.place[b] : 0;
    whose.entity[i] = b >= 0 ? to.entity[b] : from.entity[fromRow[i]];
    if (to.shape) whose.shape[i] = b >= 0 ? to.shape[b] : -1;
  }
  return whose;
}

// HOW IT IS TO GO: what is settled (CHANGE_NUMBERS), and over it what was asked. Anything it has
// no name for is refused.
function heard(told) {
  const how = toldOver(CHANGE_NUMBERS, told, 'A change');
  how.ticks = Math.max(1, Math.round(how.ticks));
  if (how.paces) how.paces = toldOver(PACED, how.paces, 'How a change is paced');
  if (how.air) {
    how.air = toldOver(STIRRED, how.air, 'The air of a change');
    for (const word of ['stirs', 'eddies', 'turns'])
      if (!(Number.isFinite(how.air[word]) && how.air[word] >= 0))
        throw new Error('The air of a change says ' + word + ' as a number, not less than none');
  }
  return how;
}

// THE AIR OF A CHANGE, settled at the tap: which way it pushes a dot at any place and tick. Still
// air: none.
//
// WHAT IT IS. Stirred air is eddies of every size, each turning. Here it is said as engines that
// keep nothing say it, and as it is made up where a wind is wanted and none is worked out: SO MANY
// WAVES, each running its own way across the page at its own pace, each pushing ACROSS the way it
// runs (so the push only turns things about, and nowhere gathers or thins them: an eddy's own
// motion), added together. A few waves of unlike length and heading make no pattern an eye
// follows. Where a dot is pushed to is the sum at its place and tick: so it is worked out from
// the tick and nothing else, as all of a change is.
//   IT IS A PUSH ASIDE, NOT A WIND WORKED OUT. A dot is not handed on from where the air last
//   left it (that needs yesterday's place, and nothing here keeps one: card-strokes.js). It is
//   on its own way, and the air says how far aside of it, there and then.
// For each wave, four numbers: how quickly its crests come, across and down the page (a turn's
// share to a unit of the page); how quickly in time (to a tick); and where it begins. And two:
// how far it pushes, across and down.
function airOf(how) {
  const air = how.air;
  if (!air || !(air.stirs > 0) || !(air.eddies > 0)) return null;
  const M = AIR_WAVES.length,
    waves = new Float32Array(M * 4),
    push = new Float32Array(M * 2),
    own = (m, which) => chanceOf(how.chance * 16 + m, which),
    strong = AIR_WAVES.reduce((sum, wave) => sum + wave.strong, 0);
  AIR_WAVES.forEach((wave, m) => {
    // (each a little off its own heading by chance: so no two changes are stirred alike)
    const way = Math.PI * (wave.turn + (0.16 * own(m, AIR_CHANCE.way) + how.chance * 0.618)),
      long = air.eddies * PAGE.wide * wave.size * (0.75 + 0.6 * own(m, AIR_CHANCE.long)),
      crests = (2 * Math.PI) / long,
      // (a small eddy turns over sooner; and each runs forward or back)
      ticks = Math.max(1, air.turns) * wave.size * (0.7 + 0.7 * own(m, AIR_CHANCE.quick)),
      back = own(m, AIR_CHANCE.back) < 0.5 ? -1 : 1,
      far = (air.stirs * PAGE.wide * wave.strong) / strong;
    waves.set(
      [
        ...[Math.cos(way) * crests, Math.sin(way) * crests],
        ...[(back * 2 * Math.PI) / ticks, 2 * Math.PI * own(m, AIR_CHANCE.begins)]
      ],
      m * 4
    );
    push.set([Math.sin(way) * far, -Math.cos(way) * far], m * 2);
  });
  return { waves, push };
}

// THE TWO SCENES AS THEY ARE AT THE TAP: where their dots are, which are in sight, and which dot
// each is. AND WHAT WILL LAST THE WINDOW: each dot says how many ticks it has left (for ever,
// unless something has said otherwise: dots.js). Only such a dot is sent on a journey, or is the
// end of one. (And a tick or two over, so that a dot is never caught by the last rounding of when
// its end is.)
function atTheTap(from, to, tick, how) {
  const p = from.at(tick),
    q = to.at(tick),
    na = from.n,
    nb = to.n;
  const lasting = (d, n) => {
    const out = new Uint8Array(n),
      left = d.left;
    for (let i = 0; i < n; i++) out[i] = left[i] > how.ticks + OVER ? 1 : 0;
    return out;
  };
  // (which way each dot is heading, and how much that counts: across and down, one long at the
  // most. Asked only if the change is told to go onward: it is the thing's second question.)
  const headings = (thing, d, n) => {
    const out = { x: new Float32Array(n), y: new Float32Array(n) };
    if (!(how.onward > 0 || how.gathered > 0)) return out;
    const [x, y] = [d.x.slice(0, n), d.y.slice(0, n)],
      was = thing.was(tick, new Float32Array(n).fill(HEADING.back));
    for (let i = 0; i < n; i++) {
      const [dx, dy] = [x[i] - was.x[i], y[i] - was.y[i]],
        far = Math.hypot(dx, dy),
        counts = Math.min(1, far / (HEADING.least * PAGE.wide));
      if (far > 0) [out.x[i], out.y[i]] = [(dx / far) * counts, (dy / far) * counts];
    }
    return out;
  };
  // WHERE EACH DOT GOES ON TO, LET GO ("gathered"): across and down from where it is. On the way
  // it was heading, as far as the change says ("onward"); and as much as it is not heading
  // anywhere, its own way by chance, as far as it says dots drift apart ("apart"). Each a little
  // less or more, by chance. ("alone": only as far as it is heading somewhere. A place is come to
  // from behind where its dot is heading, and from nowhere if that stands.)
  const goesOn = (heads, n, alone) => {
    const out = { x: new Float32Array(n), y: new Float32Array(n) };
    if (!(how.gathered > 0)) return out;
    for (let i = 0; i < n; i++) {
      const counts = Math.hypot(heads.x[i], heads.y[i]),
        far = how.onward * PAGE.wide * (0.7 + 0.6 * chanceOf(i, HEADED.chance)),
        turn = 2 * Math.PI * chanceOf(i, APART.way),
        off = alone
          ? 0
          : (1 - counts) *
            how.apart *
            PAGE.wide *
            (APART.least + (1 - APART.least) * chanceOf(i, APART.far));
      out.x[i] = heads.x[i] * far + Math.cos(turn) * off;
      out.y[i] = heads.y[i] * far + Math.sin(turn) * off;
    }
    return out;
  };
  const headsA = headings(from, p, na),
    headsB = headings(to, q, nb);
  return {
    na,
    nb,
    headsA,
    headsB,
    onA: goesOn(headsA, na, false),
    onB: goesOn(headsB, nb, true),
    // (and a place no paint takes: its paint comes as paint of its kind goes, backwards)
    offB: goesOn(headsB, nb, false),
    ax: p.x.slice(0, na),
    ay: p.y.slice(0, na),
    bx: q.x.slice(0, nb),
    by: q.y.slice(0, nb),
    aSeen: p.seen.slice(0, na),
    bSeen: q.seen.slice(0, nb),
    idA: p.id.slice(0, na),
    idB: q.id.slice(0, nb),
    leftB: q.left.slice(0, nb),
    // (and the brush each row of the scene left had at the tap: where a dot that travels sets
    // out from)
    brushAtTap: p.brush.slice(0, na),
    aLasts: lasting(p, na),
    bLasts: lasting(q, nb)
  };
}

// ---------------------------------------------------------------
// WHICH DOT GOES TO WHICH. In turn: the same dot; an entity in another form of itself; the rest,
// by the river; and what is left over. It gives THE ROWS, one for each dot of the change: which dot
// of the one scene it is, which of the other (-1: none), and which kind of dot it is (KINDS).
function paired(from, to, atTap, how) {
  const { na, nb } = atTap,
    match = {
      toOf: new Int32Array(na).fill(-1),
      fromOf: new Int32Array(nb).fill(-1),
      kindA: new Uint8Array(na)
    };
  theSame(from, to, atTap, match);
  hersInAnotherForm(from, to, atTap, match);
  const grows = grownOfItself(from, to, atTap, match),
    { river, free } = theRestByRiver(atTap, match, how, grows);
  return { ...whatIsLeftOver(atTap, match, grows), river, free };
}

// One number for whose a place is and which place of theirs it is: two rows with the same one are
// the same place. (A thing has fewer than a million places.)
const keyOf = (whose, place) => whose * 1048576 + place;

// WHAT IS LEFT OVER GOES, OR COMES, WHERE IT IS (the last of the four parts of pairing): what
// there was no pair for, and what will not last the window. And so THE ROWS: a row for every dot
// of the scene left, then one for every dot that only comes.
// (And which of those GROW OUT OF THEIR OWN THING, or sink back into it: "grown", and how far
// from the end each has the end it has not is, "off". See "grownOfItself".)
function whatIsLeftOver(atTap, match, grows) {
  const { na, nb } = atTap,
    { toOf, fromOf, kindA } = match;
  let n = na;
  for (let b = 0; b < nb; b++) if (fromOf[b] < 0) n++;
  const fromRow = new Int32Array(n),
    toRow = new Int32Array(n),
    kind = new Uint8Array(n),
    grown = new Uint8Array(n),
    off = { x: new Float32Array(n), y: new Float32Array(n) },
    count = Object.fromEntries(KINDS.map(name => [name, 0]));
  for (let a = 0; a < na; a++) {
    fromRow[a] = a;
    toRow[a] = toOf[a];
    kind[a] = toOf[a] < 0 ? GOES : kindA[a];
    if (toOf[a] < 0 && grows.a[a]) [grown[a], off.x[a], off.y[a]] = [1, grows.ax[a], grows.ay[a]];
  }
  let i = na;
  for (let b = 0; b < nb; b++)
    if (fromOf[b] < 0) {
      fromRow[i] = -1;
      toRow[i] = b;
      kind[i] = COMES;
      if (grows.b[b]) [grown[i], off.x[i], off.y[i]] = [1, grows.bx[b], grows.by[b]];
      i++;
    }
  for (let i = 0; i < n; i++) count[KINDS[kind[i]]]++;
  return { n, fromRow, toRow, kind, count, grown, off };
}

// THE SAME DOT (the first of the four parts of pairing): the same home, the same place. Always.
function theSame(from, to, atTap, match) {
  const { na, nb } = atTap,
    { toOf, fromOf, kindA } = match,
    where = new Map();
  for (let b = 0; b < nb; b++)
    if (to.home[b] >= 0) where.set(keyOf(to.home[b], to.place[b]), b);
  for (let a = 0; a < na; a++) {
    if (from.home[a] < 0) continue;
    const b = where.get(keyOf(from.home[a], from.place[a]));
    if (b !== undefined && fromOf[b] < 0) {
      toOf[a] = b;
      fromOf[b] = a;
      kindA[a] = SAME;
    }
  }
}

// AN ENTITY THAT IS ANOTHER FORM OF ITSELF KEEPS ITS DOTS (the second part), those of them that will last.
// Each goes to one near its own place inside her, measured from the middle of her and by how wide
// she is: she may have moved, and grown.
function hersInAnotherForm(from, to, atTap, match) {
  const { na, nb, ax, ay, bx, by, aSeen, bSeen, aLasts, bLasts } = atTap,
    { toOf, fromOf, kindA } = match,
    pairA = new Int32Array(Math.min(na, nb)),
    pairB = new Int32Array(Math.min(na, nb));
  const byEntity = (n, entity, free, seen) => {
    const out = new Map();
    for (let i = 0; i < n; i++) {
      if (!free(i) || entity[i] < 0 || !(seen[i] > 0)) continue;
      let e = out.get(entity[i]);
      if (!e) out.set(entity[i], (e = []));
      e.push(i);
    }
    return out;
  };
  const hers = byEntity(na, from.entity, a => toOf[a] < 0 && aLasts[a], aSeen),
    theirs = byEntity(nb, to.entity, b => fromOf[b] < 0 && bLasts[b], bSeen);
  // (where each of some rows is inside the whole of them: from their middle, and by how wide they
  // are)
  const within = (rows, x, y, outX, outY) => {
    let mx = 0,
      my = 0;
    for (const i of rows) {
      mx += x[i];
      my += y[i];
    }
    mx /= rows.length;
    my /= rows.length;
    let wide = 0;
    for (const i of rows) wide += Math.hypot(x[i] - mx, y[i] - my);
    wide = wide / rows.length || 1;
    for (const i of rows) {
      outX[i] = (x[i] - mx) / wide;
      outY[i] = (y[i] - my) / wide;
    }
  };
  const rax = new Float32Array(na),
    ray = new Float32Array(na),
    rbx = new Float32Array(nb),
    rby = new Float32Array(nb);
  for (const [entity, mine] of hers) {
    const yours = theirs.get(entity);
    if (!yours) continue;
    within(mine, ax, ay, rax, ray);
    within(yours, bx, by, rbx, rby);
    // (Often she is the same painting, only somewhere else or another size: then each of her places
    // is the place of the same number. A look at some of them says whether that is so, and saves
    // looking for each one's nearest.)
    if (from.shape && to.shape) {
      const at = new Map();
      for (const b of yours) at.set(keyOf(to.shape[b], to.place[b]), b);
      let looked = 0,
        off = 0;
      const stride = Math.max(1, Math.floor(mine.length / SAME_PAINTING.looks));
      for (let k = 0; k < mine.length; k += stride) {
        const a = mine[k],
          b = at.get(keyOf(from.shape[a], from.place[a]));
        if (b === undefined) continue;
        looked++;
        off += Math.hypot(rax[a] - rbx[b], ray[a] - rby[b]);
      }
      if (looked >= SAME_PAINTING.least && off / looked < SAME_PAINTING.off)
        for (const a of mine) {
          const b = at.get(keyOf(from.shape[a], from.place[a]));
          if (b !== undefined && fromOf[b] < 0) {
            toOf[a] = b;
            fromOf[b] = a;
            kindA[a] = TURNED;
          }
        }
    }
    const made = nearestFirst(
      mine.filter(a => toOf[a] < 0),
      yours.filter(b => fromOf[b] < 0),
      rax,
      ray,
      rbx,
      rby,
      HERS_REACH,
      pairA,
      pairB
    );
    for (let k = 0; k < made; k++) {
      toOf[pairA[k]] = pairB[k];
      fromOf[pairB[k]] = pairA[k];
      kindA[pairA[k]] = TURNED;
    }
  }
}

// A THING THAT HAS MORE DOTS IN THE ONE SCENE THAN IN THE OTHER GROWS THEM OF ITSELF (THE FORK).
// A thing shown bigger may have more dots (scene.js, "room"; and always, where a book's dots are
// even: said.js, "evenDots"). Those it has in both scenes are carried, as ever. THOSE IT HAS IN
// ONLY ONE do not fly in from other things, nor blow in on the wind: each comes up INSIDE THE
// THING, at its own place in it as the thing stood in the scene left, and is carried out to its
// place with the dots beside it; and one that goes sinks back into the thing as it is come to.
// So a thing that comes near is one thing all the way, and only shows more of itself.
// Craig, 29 November: "When the seagull zooms in, can we keep the dot size the same?"; and, 28
// November: "The entities that are solid shouldn't fade."
// WHERE A PLACE OF THE ONE SCENE IS IN THE OTHER is read from the dots the thing keeps: the one
// straight map (a stretch, a turn, a mirror: least squares) that best takes each kept dot's place
// at the tap in the scene left to its place in the scene come to, each from the middle of them.
// It gives: for each row of each scene, whether it is such a dot ("a", "b"), and how far from
// its own place its other end is ("ax", "ay"; "bx", "by").
const GROWN = { least: 8, flat: 1e-9 };
function grownOfItself(from, to, atTap, match) {
  const { na, nb, ax, ay, bx, by, aSeen, bSeen, aLasts, bLasts } = atTap,
    { toOf, fromOf } = match,
    grows = {
      ...{ a: new Uint8Array(na), b: new Uint8Array(nb) },
      ...{ ax: new Float32Array(na), ay: new Float32Array(na) },
      ...{ bx: new Float32Array(nb), by: new Float32Array(nb) }
    };
  if (!from.entity || !to.entity) return grows;
  // (the dots each thing keeps: as rows of the scene left)
  const kept = new Map();
  for (let a = 0; a < na; a++) {
    const b = toOf[a],
      whose = from.entity[a];
    if (b < 0 || whose < 0 || to.entity[b] !== whose) continue;
    let e = kept.get(whose);
    if (!e) kept.set(whose, (e = []));
    e.push(a);
  }
  const maps = new Map();
  for (const [whose, rows] of kept) {
    if (rows.length < GROWN.least) continue;
    let [cax, cay, cbx, cby] = [0, 0, 0, 0];
    for (const a of rows) {
      cax += ax[a];
      cay += ay[a];
      cbx += bx[toOf[a]];
      cby += by[toOf[a]];
    }
    [cax, cay, cbx, cby] = [cax, cay, cbx, cby].map(sum => sum / rows.length);
    // (sums of: its place in the scene left by itself; its place in the scene come to by that)
    let [xx, xy, yy, ux, uy, vx, vy] = [0, 0, 0, 0, 0, 0, 0];
    for (const a of rows) {
      const [x, y] = [ax[a] - cax, ay[a] - cay],
        [u, v] = [bx[toOf[a]] - cbx, by[toOf[a]] - cby];
      xx += x * x;
      xy += x * y;
      yy += y * y;
      ux += u * x;
      uy += u * y;
      vx += v * x;
      vy += v * y;
    }
    const det = xx * yy - xy * xy;
    if (!(det > GROWN.flat * (xx + yy) ** 2)) continue;
    // (the map from the scene left to the scene come to; and, turned round, back again)
    const m = [(ux * yy - uy * xy) / det, (uy * xx - ux * xy) / det],
      n = [(vx * yy - vy * xy) / det, (vy * xx - vx * xy) / det],
      turned = m[0] * n[1] - m[1] * n[0];
    if (!(Math.abs(turned) > GROWN.flat)) continue;
    maps.set(whose, {
      ...{ cax, cay, cbx, cby, m, n },
      back: [[n[1] / turned, -m[1] / turned], [-n[0] / turned, m[0] / turned]]
    });
  }
  for (let a = 0; a < na; a++) {
    const map = from.entity[a] >= 0 && maps.get(from.entity[a]);
    if (!map || toOf[a] >= 0 || !(aSeen[a] > 0) || !aLasts[a]) continue;
    const [x, y] = [ax[a] - map.cax, ay[a] - map.cay];
    grows.a[a] = 1;
    grows.ax[a] = map.cbx + map.m[0] * x + map.m[1] * y - ax[a];
    grows.ay[a] = map.cby + map.n[0] * x + map.n[1] * y - ay[a];
  }
  for (let b = 0; b < nb; b++) {
    const map = to.entity[b] >= 0 && maps.get(to.entity[b]);
    if (!map || fromOf[b] >= 0 || !(bSeen[b] > 0) || !bLasts[b]) continue;
    const [u, v] = [bx[b] - map.cbx, by[b] - map.cby];
    grows.b[b] = 1;
    grows.bx[b] = map.cax + map.back[0][0] * u + map.back[0][1] * v - bx[b];
    grows.by[b] = map.cay + map.back[1][0] * u + map.back[1][1] * v - by[b];
  }
  return grows;
}

// THE REST, BY THE RIVER (the third part): what is free to travel, and where it is free to go, of what will
// last. Which goes to which is by chance. And the river is made from these, and from nothing else:
// it gives the river (or none). (If the river is more than one stream, paint goes by the stream
// that claims it, to a place that stream reaches, by chance among those. What a stream cannot
// place is left over.)
function theRestByRiver(atTap, match, how, grows) {
  const { na, nb, ax, ay, bx, by, aSeen, bSeen, aLasts, bLasts } = atTap,
    { toOf, fromOf, kindA } = match,
    freeA = [],
    freeB = [];
  // (but for what grows out of its own thing, or sinks back into it: that goes nowhere else)
  for (let a = 0; a < na; a++)
    if (toOf[a] < 0 && aSeen[a] > 0 && aLasts[a] && !grows.a[a]) freeA.push(a);
  for (let b = 0; b < nb; b++)
    if (fromOf[b] < 0 && bSeen[b] > 0 && bLasts[b] && !grows.b[b]) freeB.push(b);
  const asDots = (rows, x, y) => ({
    n: rows.length,
    x: Float32Array.from(rows, i => x[i]),
    y: Float32Array.from(rows, i => y[i])
  });
  const river =
    how.river && freeA.length && freeB.length
      ? how.river(asDots(freeA, ax, ay), asDots(freeB, bx, by))
      : null;
  const byChance = (rows, salt) =>
      rows
        .map(i => [chanceOf(i, salt), i])
        .sort((u, v) => u[0] - v[0] || u[1] - v[1])
        .map(v => v[1]),
    shared = (rows, x, y, which) => {
      const out = new Map();
      for (const i of rows) {
        const g = river && river.streamAt ? river.streamAt(x[i], y[i], which) : 0;
        let e = out.get(g);
        if (!e) out.set(g, (e = []));
        e.push(i);
      }
      return out;
    };
  const mineOf = shared(freeA, ax, ay, 'up'),
    yoursOf = shared(freeB, bx, by, 'down');
  // (LET GO AND GATHERED: each is drawn to the place nearest WHERE BEING LET GO LEFT IT, and that
  // place is come to from behind where its dot is heading. Whichever there is less of, paint or
  // places, takes its nearest of the other: so it is the paint near a thing that makes it.
  // "gathered", "reach", "reuses")
  if (how.gathered > 0) {
    const { onA, onB } = atTap,
      left = { x: ax.map((x, a) => x + onA.x[a]), y: ay.map((y, a) => y + onA.y[a]) },
      behind = { x: bx.map((x, b) => x - onB.x[b]), y: by.map((y, b) => y - onB.y[b]) },
      fewer = freeA.length <= freeB.length,
      one = new Int32Array(Math.min(freeA.length, freeB.length)),
      other = new Int32Array(one.length),
      reach = how.reach > 0 ? how.reach * PAGE.wide : 4 * PAGE.wide,
      made = fewer
        ? nearestFirst(freeA, freeB, left.x, left.y, behind.x, behind.y, reach, one, other)
        : nearestFirst(freeB, freeA, behind.x, behind.y, left.x, left.y, reach, one, other),
      [pairA, pairB] = fewer ? [one, other] : [other, one],
      share = Math.max(0, Math.min(1, how.reuses ?? 1)),
      turn = how.chance * 2 + OWN_CHANCE.turnA;
    for (let k = 0; k < made; k++) {
      if (share < 1 && chanceOf(pairA[k], turn) >= share) continue;
      toOf[pairA[k]] = pairB[k];
      fromOf[pairB[k]] = pairA[k];
      kindA[pairA[k]] = BECAME;
    }
    return { river: null, free: { a: freeA, b: freeB } };
  }
  // (A PARTICLE CAN ONLY GO SO FAR: then each takes the nearest place no farther than that, and
  // of those pairs only so many are kept: "reach", "reuses")
  if (how.reach > 0) {
    const pairA = new Int32Array(Math.min(freeA.length, freeB.length)),
      pairB = new Int32Array(pairA.length),
      made = nearestFirst(freeA, freeB, ax, ay, bx, by, how.reach * PAGE.wide, pairA, pairB),
      share = Math.max(0, Math.min(1, how.reuses ?? 1)),
      turn = how.chance * 2 + OWN_CHANCE.turnA;
    for (let k = 0; k < made; k++) {
      if (share < 1 && chanceOf(pairA[k], turn) >= share) continue;
      toOf[pairA[k]] = pairB[k];
      fromOf[pairB[k]] = pairA[k];
      kindA[pairA[k]] = BECAME;
    }
    return { river, free: { a: freeA, b: freeB } };
  }
  for (const [g, rowsOfA] of mineOf) {
    const rowsOfB = yoursOf.get(g);
    if (!rowsOfB) continue;
    const mine = byChance(rowsOfA, how.chance * 2 + OWN_CHANCE.turnA),
      yours = byChance(rowsOfB, how.chance * 2 + OWN_CHANCE.turnB);
    // (only so much of it is used again: "reuses")
    const share = Math.max(0, Math.min(1, how.reuses ?? 1));
    const most = Math.floor(Math.min(mine.length, yours.length) * share + 1e-9);
    for (let k = 0; k < most; k++) {
      toOf[mine[k]] = yours[k];
      fromOf[yours[k]] = mine[k];
      kindA[mine[k]] = BECAME;
    }
  }
  // (and what was free at each end, for what drifts: a dot that only goes drifts the way one
  // that flew from there would go)
  return { river, free: { a: freeA, b: freeB } };
}

// ---------------------------------------------------------------
// ITS WAY, AND ITS TIME. For each dot that goes anywhere:
//   WHERE IT GOES     through the river, drawn to it at so many places ("asides": how far aside of
//                     the straight way it is drawn at each of them: line.js). Only a dot that
//                     becomes another has a way that is not straight.
//   WHEN IT SETS OUT, AND HOW LONG IT TAKES     fitted into the window
//   WHERE IT RESTS    if it is less seen on its way
// (HOW MUCH OF IT IS SEEN is not a path: it goes out of sight where it is, and comes up where it
// lands. See "twoEnds".)
function waysAndTimes(pairs, atTap, how) {
  const { n, fromRow, toRow, kind, river, free, grown, off } = pairs,
    { ax, ay, bx, by, headsA, headsB, onA, onB, offB } = atTap,
    paces = how.paces,
    gathered = how.gathered > 0,
    // (a way is bent by a river, or by which way its dot was heading; or it is that of a dot let
    // go and then gathered, which is drawn toward its own few places)
    K = gathered ? LET_GO.places : river || how.onward > 0 ? Math.max(2, Math.round(how.places)) : 0,
    // (how far onward a dot goes: each a little less or more, by chance)
    onward = i => how.onward * PAGE.wide * (0.7 + 0.6 * chanceOf(i, HEADED.chance)),
    rowsOf = many => Array.from({ length: many }, () => new Float32Array(n));
  const asides = { x: rowsOf(K), y: rowsOf(K) },
    wait = new Float32Array(n),
    takes = new Float32Array(n).fill(how.ticks),
    // (how far, across and down, the end it does not have is from the end it has: a dot that
    // only goes, or only comes)
    drift = { x: new Float32Array(n), y: new Float32Array(n) },
    // (with no river, the wind of this change blows one way: by its chance)
    wind = 2 * Math.PI * chanceOf(how.chance, DRIFT_CHANCE.wind),
    // (if it is a whirl: how far round each travelling dot sweeps)
    sweep = river && river.whirl ? new Float32Array(n) : null,
    lengthOf = way => {
      let far = 0;
      for (let m = 1; m < way.length; m++)
        far += Math.hypot(way[m][0] - way[m - 1][0], way[m][1] - way[m - 1][1]);
      return far;
    };
  // WHERE A DOT THAT ONLY GOES DRIFTS TO, OR ONE THAT ONLY COMES BLOWS IN FROM ("drift"): along
  // "way" (points, from the dot's own place), so far. And the places it is drawn toward on it.
  // "goes": it sets out from its own place; if not, it ends there. It gives how long its way is.
  function adrift(i, way, far, goes) {
    const run = [0];
    for (let m = 1; m < way.length; m++)
      run.push(run[m - 1] + Math.hypot(way[m][0] - way[m - 1][0], way[m][1] - way[m - 1][1]));
    const long = Math.min(far, run[run.length - 1]),
      [x, y] = way[0],
      keeps = how.keeps * (1 - how.loose * chanceOf(i, OWN_CHANCE.keeps));
    let m = 0;
    const at = want => {
      while (m < way.length - 2 && run[m + 1] < want) m++;
      const span = run[m + 1] - run[m],
        t = span > 0 ? Math.max(0, Math.min(1, (want - run[m]) / span)) : 0;
      const [here, next] = [way[m], way[m + 1]];
      return [here[0] + (next[0] - here[0]) * t, here[1] + (next[1] - here[1]) * t];
    };
    const places = Array.from({ length: K }, (_, j) => at((long * (j + 1)) / (K + 1))),
      end = at(long);
    drift.x[i] = end[0] - x;
    drift.y[i] = end[1] - y;
    places.forEach((place, j) => {
      const share = (j + 1) / (K + 1),
        // (the line runs from its A end to its B end: a dot that comes ends at its own place)
        k = goes ? j : K - 1 - j;
      asides.x[k][i] = (place[0] - (x + drift.x[i] * share)) * keeps;
      asides.y[k][i] = (place[1] - (y + drift.y[i] * share)) * keeps;
    });
    return long;
  }
  for (let i = 0; i < n; i++) {
    const a = fromRow[i],
      b = toRow[i];
    // (what grows out of its own thing is carried with it: the whole window, and no way but
    // straight from where it is in the thing as it stood)
    if (grown[i]) {
      drift.x[i] = off.x[i];
      drift.y[i] = off.y[i];
      continue;
    }
    if (!hasItsOwnTime(kind[i])) continue;
    const x = a >= 0 ? ax[a] : bx[b],
      y = a >= 0 ? ay[a] : by[b];
    let long = -1; // (how long its way is, if it has one)
    if (gathered && kind[i] === BECAME) {
      // LET GO, AND THEN GATHERED: drawn toward where it is, where it was going (three times),
      // and from behind its place to its place. (Each said as how far aside of the straight way.)
      const [tx, ty] = [bx[b], by[b]],
        [ox, oy] = [x + onA.x[a], y + onA.y[a]],
        [ix, iy] = [tx - onB.x[b], ty - onB.y[b]],
        toward = [[x, y], [ox, oy], [ox, oy], [ox, oy], [ix, iy], [tx, ty]];
      toward.forEach(([px, py], j) => {
        const share = (j + 1) / (K + 1);
        asides.x[j][i] = px - (x + (tx - x) * share);
        asides.y[j][i] = py - (y + (ty - y) * share);
      });
      // (how long its way is, for its pace: out, across and in)
      long = Math.hypot(ox - x, oy - y) + Math.hypot(ix - ox, iy - oy) + Math.hypot(tx - ix, ty - iy);
    } else if (kind[i] === BECAME) {
      const tx = bx[b],
        ty = by[b];
      long = Math.hypot(tx - x, ty - y);
      const keeps = how.keeps * (1 - how.loose * chanceOf(i, OWN_CHANCE.keeps));
      if (sweep && long > 0) {
        // (carried round the whirl: drawn toward nothing. How long its way is, for its pace)
        sweep[i] = river.sweep(x, y, tx, ty);
        long = lengthOf(river.route(x, y, tx, ty));
      } else if (river && long > 0) {
        const way = river.route(x, y, tx, ty),
          run = [0];
        for (let m = 1; m < way.length; m++)
          run.push(run[m - 1] + Math.hypot(way[m][0] - way[m - 1][0], way[m][1] - way[m - 1][1]));
        let m = 0;
        // (drawn to places evenly along its way through the river, from where it joins it to where
        // it leaves it)
        for (let j = 0; j < K; j++) {
          const want = (run[run.length - 1] * j) / (K - 1);
          while (m < way.length - 2 && run[m + 1] < want) m++;
          const span = way.length > 1 ? run[m + 1] - run[m] : 0,
            t = span > 0 ? Math.max(0, Math.min(1, (want - run[m]) / span)) : 0,
            next = way[Math.min(way.length - 1, m + 1)],
            share = (j + 1) / (K + 1);
          asides.x[j][i] = (way[m][0] + (next[0] - way[m][0]) * t - (x + (tx - x) * share)) * keeps;
          asides.y[j][i] = (way[m][1] + (next[1] - way[m][1]) * t - (y + (ty - y) * share)) * keeps;
        }
        long =
          run[run.length - 1] +
          Math.hypot(way[0][0] - x, way[0][1] - y) +
          Math.hypot(way[way.length - 1][0] - tx, way[way.length - 1][1] - ty);
      }
      // IT GOES ON THE WAY IT WAS HEADING ("onward"), and comes in the way its place's dot is
      // heading: its way is bent so, over what a river bends it. (Not round a whirl.)
      if (how.onward > 0 && !sweep) {
        const far = onward(i);
        for (let j = 0; j < K; j++) {
          const share = (j + 1) / (K + 1),
            [out, in_] = [far * headedAt(share), far * headedAt(1 - share)];
          asides.x[j][i] += headsA.x[a] * out - headsB.x[b] * in_;
          asides.y[j][i] += headsA.y[a] * out - headsB.y[b] * in_;
        }
      }
    }
    if (gathered && kind[i] !== BECAME) {
      // WHAT NO PLACE TAKES ONLY GOES, THE WAY IT WAS LET GO, and farther: as much farther as
      // "drift" is than "onward" (a dot that stands, as much farther than "apart"). And a place
      // no paint takes is made of paint that only comes, from behind where its dot is heading:
      // the same, backwards. From rest at the end it has, evenly on: LET_GO.alone.
      const goes = kind[i] === GOES,
        [ux, uy] = goes ? [onA.x[a], onA.y[a]] : [-offB.x[b], -offB.y[b]],
        farther = how.onward > 0 ? how.drift / how.onward : how.apart > 0 ? how.drift / how.apart : 0,
        [dx, dy] = [ux * farther, uy * farther],
        // (the line runs from its A end to its B end: a dot that comes ends at its own place)
        [vx, vy] = goes ? [dx, dy] : [-dx, -dy];
      drift.x[i] = dx;
      drift.y[i] = dy;
      for (let j = 0; j < K; j++) {
        const aside = LET_GO.alone[j + 1] - (j + 1) / (K + 1);
        asides.x[j][i] = vx * aside;
        asides.y[j][i] = vy * aside;
      }
      long = Math.hypot(dx, dy);
    } else if (kind[i] !== BECAME && how.drift > 0) {
      const goes = kind[i] === GOES,
        others = goes ? free.b : free.a,
        far = how.drift * PAGE.wide * (0.5 + chanceOf(i, DRIFT_CHANCE.far));
      let way;
      // (a dot that was heading somewhere drifts off that way; one whose place's dot is heading
      // somewhere blows in from behind it. "onward")
      const [hx, hy] = goes ? [headsA.x[a], headsA.y[a]] : [headsB.x[b], headsB.y[b]],
        heads = how.onward > 0 && Math.hypot(hx, hy) > 0.5;
      if (heads) {
        const to = goes ? 1 : -1;
        way = [
          [x, y],
          [x + to * hx * far, y + to * hy * far]
        ];
      } else if (river && others.length) {
        const o = others[Math.floor(chanceOf(i, DRIFT_CHANCE.place) * others.length)],
          [ox, oy] = goes ? [bx[o], by[o]] : [ax[o], ay[o]];
        // (from its own place: a dot that comes, the way to there, said backwards)
        way = goes
          ? [[x, y], ...river.route(x, y, ox, oy)]
          : [[x, y], ...river.route(ox, oy, x, y).reverse()];
      } else {
        const to = goes ? 1 : -1;
        way = [
          [x, y],
          [x + to * Math.cos(wind) * far, y + to * Math.sin(wind) * far]
        ];
      }
      long = adrift(i, way, far, goes);
    }
    // WHEN IT SETS OUT, AND HOW LONG IT TAKES, as shares of the window.
    if (paces) {
      const { least, most, far, uneven, gusts, late } = paces,
        base = long >= 0 ? Math.max(least, most * Math.min(1, long / far)) : (least + most) / 2,
        mine = chanceOf(i, OWN_CHANCE.takes) - 0.5,
        share = Math.min(1, Math.max(LEAST_SHARE, base * (1 + uneven * mine)));
      const claimedBy = river && river.riverAt ? river.riverAt(x, y) : 0;
      const sets =
        gusts * chanceOf(claimedBy, OWN_CHANCE.river) +
        (1 - gusts) * chanceOf(i, OWN_CHANCE.sets);
      wait[i] = (1 - share) * sets * late * how.ticks;
      takes[i] = share * how.ticks;
    }
  }
  // FITTED INTO THE WINDOW, in whole ticks as the window is: the last of them arrives on its last
  // tick.
  let last = 0;
  const timed = i => hasItsOwnTime(kind[i]) && !grown[i];
  for (let i = 0; i < n; i++) if (timed(i)) last = Math.max(last, wait[i] + takes[i]);
  if (last > 0) {
    const fit = how.ticks / last;
    for (let i = 0; i < n; i++)
      if (timed(i)) {
        const sets = Math.round(wait[i] * fit),
          arrives = Math.max(sets + 1, Math.round((wait[i] + takes[i]) * fit));
        wait[i] = sets;
        takes[i] = arrives - sets;
      }
  }
  // WHERE IT RESTS. A dot that is less seen on its way (CHANGE_NUMBERS.shows) is never both plainly seen and
  // on its way. It goes out of sight where it is, before it sets out; and it comes up where it
  // lands, once it is there. So it rests that long (CHANGE_NUMBERS.resting) at each end of its own time, and
  // never more than a third of it; and it goes in between.
  const rests = new Float32Array(n);
  if (how.shows < 1) {
    const resting = Math.max(0, Math.round(how.resting));
    for (let i = 0; i < n; i++)
      if (leavesItsThing(kind[i]) || (how.alike > 0 && (kind[i] === GOES || kind[i] === COMES)))
        rests[i] = Math.min(resting, Math.floor(takes[i] / REST_PART));
  }
  return { asides, drift, wait, takes, rests, whirl: sweep ? { ...river.whirl, sweep } : null };
}

// (and the whirl's own sum, for whoever makes a whirl: turn.js)
export { CHANGE_NUMBERS, PACED, STIRRED, AIR_WAVES, change, whirledAt };
