/* ============================================================
   HOW A THING STANDS IN SPACE: ONE STANDING

   Craig: "if I want to change the XYZ coordinates or the rotation of an object and just keep that object in
   rotation, like a 3D rotation." "3D must not be bolted on." And, of one idea and not two: "Right, that's exactly
   right." (docs/particle-ledger.md, 11.69.)

   EVERY THING HAS ONE STANDING, and it is three things: WHERE its middle is (across, down, deep), HOW BIG it is
   (and, if said, how much more or less along each of its own three ways: its "stretch"), and WHICH WAY IT IS
   TURNED (any turns, each about any line through its middle). A flat painting, a ball and a cloud of dots all
   stand so: a place inside a thing is across, down and deep from its middle, and its standing sets that down.

   WHAT GOES ON OF ITSELF IS LAID ON TOP: a spin goes on round a line, a swing goes to and fro about one, and
   a sway carries the middle to and fro. Each is worked out from the moment and from nothing else, so any
   moment may be asked in any order.

   WHAT HOLDS A THING HANDS IT ITS OWN STANDING: all a holder's turns, its stretch and what goes on of itself
   set down what it holds, about the holder's middle. Here, and nowhere else.

   So a place inside a thing comes, at a moment, to ONE TABLE AND ONE PLACE ("standsAt"):
       where it is  =  about  +  by x (the place inside)
   and that is all the top layer (held-at.js) and the graphics card (card-scene.js) are told.

   THE ORDER THEY ARE LAID ON, from the inside out: what goes on of itself (its swings as they are said, then
   its spin); its stretch; its turns, the first said first; whether it is its own mirror; how big it is and
   where; then each thing that holds it, the nearest first; and last, how far apart in depth the scene's things
   stand ("deep").
   ============================================================ */
import { TAU, SEA } from './page.js';

// THE THREE WAYS OF A THING, by name: a line to turn about may be said as one of these, or as
// three numbers (across, down, deep).
const WAYS = { across: [1, 0, 0], upright: [0, 1, 0], depth: [0, 0, 1] };
// A table that turns nothing: three rows of three, for across, down and deep.
const TURNS_NOTHING = [1, 0, 0, 0, 1, 0, 0, 0, 1];

// A LINE TO TURN ABOUT, as it is kept: three numbers, one long. "said": one of WAYS by name, or
// three numbers. ("whose": what to call it where it is refused.)
function wayOf(said, whose) {
  const three = typeof said === 'string' ? WAYS[said] : said,
    fine = Array.isArray(three) && three.length === 3 && three.every(Number.isFinite),
    long = fine ? Math.hypot(...three) : 0;
  if (!(long > 0))
    throw new Error(
      whose + ' must say the line it turns about ("axis"): ' +
        Object.keys(WAYS).join(', ') + ', or three numbers that are not all none'
    );
  return three.map(far => far / long);
}

// THE TABLE OF A TURN: so far ("angle") about a line through the middle ("way": one long). About
// "across", what is down goes toward deep; about "upright", what is deep goes toward across;
// about "depth", what is across goes toward down.
function turnAbout([x, y, z], angle) {
  const c = Math.cos(angle),
    s = Math.sin(angle),
    t = 1 - c;
  return [
    ...[t * x * x + c, t * x * y - s * z, t * x * z + s * y],
    ...[t * x * y + s * z, t * y * y + c, t * y * z - s * x],
    ...[t * x * z - s * y, t * y * z + s * x, t * z * z + c]
  ];
}
// (one table after another, as one: "b" is done first; and a place set down by a table)
const after = (a, b) =>
    TURNS_NOTHING.map((_, n) => {
      const r = Math.floor(n / 3) * 3,
        c = n % 3;
      return a[r] * b[c] + a[r + 1] * b[c + 3] + a[r + 2] * b[c + 6];
    }),
  setDown = (by, x, y, z, into) => {
    into[0] = by[0] * x + by[1] * y + by[2] * z;
    into[1] = by[3] * x + by[4] * y + by[5] * z;
    into[2] = by[6] * x + by[7] * y + by[8] * z;
    return into;
  };

// HOW A THING IS SET, AS ONE TABLE: its stretch, then its turns (the first said first), then its
// mirror. "turns": each { axis: one long, angle }. "stretch": how much more or less it is along
// its own across, down and deep. "mirrored": it is set down the other way round.
function setOf({ turns = [], stretch = [1, 1, 1], mirrored = false } = {}) {
  let table = [stretch[0], 0, 0, 0, stretch[1], 0, 0, 0, stretch[2]];
  for (const { axis, angle } of turns) table = after(turnAbout(axis, angle), table);
  return mirrored ? after([-1, 0, 0, 0, 1, 0, 0, 0, 1], table) : table;
}
const setsNothing = table => table.every((v, n) => v === TURNS_NOTHING[n]);

// MOTION THAT IS WHAT A BODY DOES, AND NOT A CURVE DRAWN (Craig, 29 November: "I just want something
// to feel more natural, and I think the tweening kind of doesn't feel as natural as I would like.
// This even goes for animations for things like the boat, things like the seagull, all motions
// actually."). A swing went to and fro as a sine goes: evenly, for ever the same. Two things said
// of a swing make it otherwise, each still worked out from the moment and nothing else.
//
// IT RIDES WATER ("rides"). The water under it is three trains of waves at once, of unlike length,
// each going at its own pace: so they fall in and out of step, and no rise is quite the last one.
// A thing that rides it is lifted as high as the water is, and tilted as steep as the water is:
// level on a crest and in a trough, tipped most on the face between. And OF WAVES ON DEEP WATER
// THE SHORT ONES ARE THE STEEP ONES: how steep a wave is goes as how high it is, by the square of
// how quickly it comes. So the quick waves rock it and the slow ones lift it.
// (The trains themselves are the sea's, said once: page.js, SEA.)
// AND WHAT RIDES IT HAS WEIGHT ("heavy"). A cork is tipped as the water is, at once. A boat is a
// body that would rock by itself, at its own pace, and that the water's drag stills: pushed by a
// train of waves it rocks at the waves' pace, but LATE, and by more or less than the water tips:
// most by the waves that come at about its own pace, hardly at all by ones much quicker than it
// can answer. That is the answer of the sum of a damped body pushed to and fro (after its start
// has died away), written out: nothing is stepped through.
//   heavy   how long it takes to rock once by itself, in rounds of the swing (0: a cork)
// (Only its rocking: it is lifted as the water is, as a thing is that floats high.)
const STILLED = 0.5; // how much the water stills its own rocking: half of what would stop it swinging at all
// HOW HIGH THE WATER IS, AND HOW FAR WHAT RIDES IT IS TIPPED, so far into the swing's rounds
// ("turn"): each as a share of the most it can be, written into "into".
// "sits": how far along the water it sits, in lengths of the chief wave (a longer wave is longer
// by the square of how much slower it comes, as waves on deep water are: flows.js, "swell").
function seaAt(turn, heavy, into, sits = 0) {
  let [high, steep, highest, steepest] = [0, 0, 0, 0];
  for (const wave of SEA) {
    const at = wave.quick * turn + wave.begins - wave.quick * wave.quick * sits,
      // (how the waves' pace stands to its own; how much more it rocks than the water tips; how late)
      fast = wave.quick * (heavy || 0),
      [slack, held] = [1 - fast * fast, 2 * STILLED * fast],
      face = (wave.high * wave.quick * wave.quick) / Math.hypot(slack, held),
      late = Math.atan2(held, slack) / TAU;
    high += wave.high * Math.cos(TAU * (at - Math.floor(at)));
    steep += face * Math.sin(TAU * (at - late - Math.floor(at - late)));
    highest += wave.high;
    steepest += face;
  }
  into[0] = high / highest;
  into[1] = steep / steepest;
  return into;
}
// ITS BEAT HAS A POWER STROKE ("power": 0, an even beat; toward 1, more uneven). A wing that
// beats does not go down as it comes up: down, it is spread and pushes on the air, and that is
// the slow, heavy half; up, it is drawn back quickly. So the one way takes more of the round
// than the other. How far along its beat it is ("part": of a round), as a share of how far it
// goes each way.
const beatAt = (part, power) => Math.sin(TAU * part + (power || 0) * Math.sin(TAU * part));
const WATER = [0, 0];

// WHAT GOES ON OF ITSELF, at a moment, AS ONE TABLE AND ONE MOVE. "motions": each a turn about a
// line ("axis": one long) through a place inside the thing ("through": across, down, deep, from
// its middle), at so many rounds a second ("pace") from so far into its round ("phase"). One
// that goes "round" goes on and does not come back; any other goes to and fro, so far each way
// ("angle"): as a sine goes, or with a power stroke ("power"), or as water rocks what rides it
// ("rides": and it is lifted so far too, in shares of its size; "heavy": and answers late). One that only "lifts" turns
// nothing: the thing is carried up and down so far, in step with a beat (a bird's body answers
// its wings: as they push down it is pushed up).
// Each turns the thing as the ones before have left it. Written into "into": "by",
// the table; "move", across, down and deep. A place inside the thing is then at
// by x (the place) + move. ONLY THE PART OF A ROUND IS KEPT, so that a long time loses nothing.
function movedAt(motions, moment, into) {
  let by = TURNS_NOTHING,
    [mx, my, mz] = [0, 0, 0];
  for (const motion of motions) {
    const { axis, through, angle, pace, phase, round, rides, heavy, sits, power, lifts } = motion;
    const turn = pace * moment + (phase || 0),
      part = turn - Math.floor(turn),
      water = rides !== undefined ? seaAt(turn, heavy, WATER, sits) : null,
      far = round ? TAU * part : water ? angle * water[1] : angle * beatAt(part, power),
      // (down the page is more: what is lifted goes the other way)
      up = water ? rides * water[0] : lifts ? -lifts * beatAt(part, power) : 0,
      table = turnAbout(axis, far),
      [x, y, z] = through;
    setDown(table, mx - x, my - y, mz - z, PLACE);
    [mx, my, mz] = [x + PLACE[0], y + PLACE[1] - up, z + PLACE[2]];
    by = after(table, by);
  }
  into.by = by;
  into.move[0] = mx;
  into.move[1] = my;
  into.move[2] = mz;
  return into;
}
const PLACE = [0, 0, 0],
  MOVED = { by: TURNS_NOTHING, move: [0, 0, 0] },
  SWAYED = [0, 0, 0],
  ONE = [0, 0, 0];

// HOW FAR A THING'S SWAYS HAVE CARRIED ITS MIDDLE, at a moment: across, down and deep, written
// into "into". Each goes its whole move ("by") from end to end in so many seconds ("duration"),
// ABOUT WHERE THE THING STANDS: half of it to either side; and back as it went, gently at each
// end, for ever; and they add up. It begins at the end it goes from. "motion": how far they all
// go, as a share of what each says (1: as said).
function swayed(sways, moment, into, motion = 1) {
  into[0] = into[1] = into[2] = 0;
  for (const { by, duration } of sways) {
    const share = (-motion * Math.cos((Math.PI * moment) / duration)) / 2;
    into[0] += by[0] * share;
    into[1] += by[1] * share;
    into[2] += (by[2] || 0) * share;
  }
  return into;
}

// WHERE A THING STANDS AT A MOMENT, AS ONE TABLE AND ONE PLACE. "frame": where its middle is (x,
// y, z) and how big it is ("size"); how it is set ("set": setOf); what goes on of itself
// ("motions"); what carries it ("sways"); all that holds it, THE OUTERMOST FIRST ("held": each
// with the same of its own); how much nearer us it is than all that sets it down ("nearer": a
// child is a little nearer than its parent, scene.js); and how far apart in depth the scene's
// things stand ("deep").
// Written into "into": "by" (nine numbers) and "about" (three). A place inside the thing
// (across, down, deep: in shares of its size) is then at about + by x (the place).
// Worked out from the frame and the moment, and from nothing else.
function standsAt(frame, moment, motion, into) {
  let by = TURNS_NOTHING,
    [ax, ay, az] = [0, 0, 0];
  // (each holder sets down what it holds about its own middle: a place p comes to
  //  middle + table x (p - middle) + its own move; and the next one in is set down by that)
  for (const holder of frame.held || []) {
    const own = after(holder.set, movedAt(holder.motions, moment, MOVED).by),
      [sx, sy, sz] = swayed(holder.sways, moment, SWAYED, motion),
      [x, y, z] = [holder.x + sx, holder.y + sy, holder.z + sz],
      move = setDown(holder.set, ...MOVED.move, ONE).map(far => far * holder.size),
      gone = setDown(own, x, y, z, ONE);
    setDown(by, x - gone[0] + move[0], y - gone[1] + move[1], z - gone[2] + move[2], ONE);
    [ax, ay, az] = [ax + ONE[0], ay + ONE[1], az + ONE[2]];
    by = after(by, own);
  }
  const own = after(frame.set, movedAt(frame.motions, moment, MOVED).by),
    move = setDown(frame.set, ...MOVED.move, PLACE),
    [sx, sy, sz] = swayed(frame.sways, moment, SWAYED, motion),
    size = frame.size;
  setDown(by, frame.x + sx + size * move[0], frame.y + sy + size * move[1], frame.z + sz + size * move[2], ONE);
  by = after(by, own);
  const deep = frame.deep ?? 1;
  for (let k = 0; k < 9; k++) into.by[k] = by[k] * size * (k > 5 ? deep : 1);
  into.about[0] = ax + ONE[0];
  into.about[1] = ay + ONE[1];
  into.about[2] = (az + ONE[2] - frame.nearer) * deep;
  return into;
}

// A FRAME, FROM WHAT A SCENE SAYS OF AN ENTITY (scene.js, "entities"): with every word that is
// not said, as it is when nothing is said. And HOW IT LAYS WHAT IS INSIDE IT, but for where and
// how big ("lay"): as it is set, in a scene so many times deeper.
function frameOf(said = {}) {
  const at = said.at || [0, 0, 0],
    set = said.set || TURNS_NOTHING,
    deep = said.deep ?? 1;
  return {
    ...(said.entityName ? { entityName: said.entityName } : {}),
    ...{ x: at[0], y: at[1], z: at[2] || 0, size: said.size ?? 1, set, deep },
    ...{ motions: said.motions || [], sways: said.sways || [], nearer: said.nearer || 0 },
    lay: set.map((v, k) => (k > 5 ? v * deep : v))
  };
}

// ---------------------------------------------------------------
// A TURN AS FOUR NUMBERS, so that one turn can go to another THE SHORT WAY ROUND. A table says
// where a turn ends, and not which way it went: half way between two tables is no turn at all (a
// thing turned half round, each dot going straight, shrinks to nothing in the middle). Four
// numbers (a line to turn about, and how far) say the turn itself, and half way between two of
// them is the turn half made.

// WHICH WAY A TABLE TURNS, apart from how it stretches: the nearest turn to it, as four numbers.
// (A table that is its own mirror is taken the other way round first; one that lays everything
// flat turns nothing.)
function turnOf(table) {
  let m = [...table];
  const det = t =>
    t[0] * (t[4] * t[8] - t[5] * t[7]) - t[1] * (t[3] * t[8] - t[5] * t[6]) +
    t[2] * (t[3] * t[7] - t[4] * t[6]);
  if (det(m) < 0) m = after(m, [-1, 0, 0, 0, 1, 0, 0, 0, 1]);
  // (each time round, half way to what undoes it, laid on its side: it comes to a pure turn)
  for (let pass = 0; pass < 24; pass++) {
    const d = det(m);
    if (!(Math.abs(d) > 1e-12)) return [0, 0, 0, 1];
    const inverse = [
      ...[m[4] * m[8] - m[5] * m[7], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4]],
      ...[m[5] * m[6] - m[3] * m[8], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5]],
      ...[m[3] * m[7] - m[4] * m[6], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3]]
    ];
    m = m.map((v, n) => (v + inverse[(n % 3) * 3 + Math.floor(n / 3)] / d) / 2);
  }
  const [a, b, c, d, e, f, g, h, i] = m,
    w = Math.sqrt(Math.max(0, 1 + a + e + i)) / 2;
  if (w > 1e-6) return [(h - f) / (4 * w), (c - g) / (4 * w), (d - b) / (4 * w), w];
  // (a half turn: the line it is about is read from the table's own middle)
  const x = Math.sqrt(Math.max(0, (1 + a) / 2)),
    y = Math.sqrt(Math.max(0, (1 + e) / 2)),
    z = Math.sqrt(Math.max(0, (1 + i) / 2));
  return x >= y && x >= z
    ? [x, (b + d) / (4 * x), (c + g) / (4 * x), 0]
    : y >= z
      ? [(b + d) / (4 * y), y, (f + h) / (4 * y), 0]
      : [(c + g) / (4 * z), (f + h) / (4 * z), z, 0];
}
// A PLACE TURNED BY FOUR NUMBERS ("q", from its place "at" in a row of them), into "into"; and
// turned back ("back": the other way).
function turned(q, at, x, y, z, into, back = false) {
  const w = back ? -q[at + 3] : q[at + 3],
    [a, b, c] = [q[at], q[at + 1], q[at + 2]],
    // (twice the cross of the line and the place; and the cross of the line and that)
    [tx, ty, tz] = [2 * (b * z - c * y), 2 * (c * x - a * z), 2 * (a * y - b * x)];
  into[0] = x + w * tx + (b * tz - c * ty);
  into[1] = y + w * ty + (c * tx - a * tz);
  into[2] = z + w * tz + (a * ty - b * tx);
  return into;
}
// SO FAR FROM ONE TURN TO ANOTHER ("share": 0 to 1), THE SHORT WAY ROUND, into "into" (four
// numbers). Which way is the short one is settled by the two turns alone: so it does not change
// while a change goes.
function turnBetween(qa, a, qb, b, share, into) {
  let dot = qa[a] * qb[b] + qa[a + 1] * qb[b + 1] + qa[a + 2] * qb[b + 2] + qa[a + 3] * qb[b + 3];
  const way = dot < 0 ? -1 : 1;
  dot = Math.min(1, dot * way);
  const angle = Math.acos(dot),
    sine = Math.sin(angle),
    // (two turns all but alike: straight between them is as good, and divides by nothing)
    [fa, fb] =
      sine < 1e-6
        ? [1 - share, share]
        : [Math.sin((1 - share) * angle) / sine, Math.sin(share * angle) / sine];
  for (let k = 0; k < 4; k++) into[k] = fa * qa[a + k] + way * fb * qb[b + k];
  return into;
}
// WHETHER TWO TURNS ARE THE SAME TURN (four numbers each, from their places in two rows).
const sameTurn = (qa, a, qb, b) =>
  Math.abs(qa[a] * qb[b] + qa[a + 1] * qb[b + 1] + qa[a + 2] * qb[b + 2] + qa[a + 3] * qb[b + 3]) >
  1 - 1e-12;
// WHICH WAY A FRAME IS TURNED, WHATEVER GOES ON OF ITSELF: all that holds it and it, as each is
// set ("set"), come to one table; and which way that turns. (What goes on of itself is not in
// it: a spin is the dots' own going, laid on top.)
function turnOfFrame(frame) {
  let table = TURNS_NOTHING;
  for (const holder of frame.held || []) table = after(table, holder.set);
  return turnOf(after(table, frame.set));
}

export { WAYS, TURNS_NOTHING, wayOf, turnAbout, after, setDown, setOf, setsNothing };
export { movedAt, swayed, standsAt, frameOf, seaAt, beatAt };
export { turnOf, turned, turnBetween, sameTurn, turnOfFrame };
