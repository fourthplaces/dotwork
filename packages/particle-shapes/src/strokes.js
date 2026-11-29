/* ============================================================
   THE STROKES: the rendering, as a layer of its own

   Craig: "what I'm asking for is for the particles to turn into wind." A round dot that is moved is sand. So a dot is
   drawn as A STROKE: the way it came, to where it is. At rest that is a dot.

   A STROKE IS THE DOT'S OWN WAY, WITH ALL THAT CARRIES IT HELD AS IT IS NOW. The formula, line 3
   (docs/particle-blocks.md, section 0): "A dot's own motion leaves a streak. What carries a dot leaves none." Craig,
   of waves that go to and fro with their paint running along them: "they should remain the same shape right? Not
   stretching ... or changing direction." "If we move the parent layer ... we can move that parent layer around
   without affecting ... the streak within the child or the descendant objects."

   WHAT IT IS GIVEN: anything that holds dots (dots.js, "WHAT CAN BE ASKED"). It asks that thing its two questions:
   what are your dots now; and where were they, so long before now, with all that carries them held as now.
   WHAT IT HANDS ON, for each dot: where it is, and the way it came as places along it, evenly apart in time: the
   first where it was its whole reach ago, the last where it is. Whoever paints draws one ribbon through them.
   It decides nothing else: not where a dot is or was, not which dot it is, not how a stroke is painted.

   A DOT'S REACH is how far back its way goes: the least of its brush, how long it has been that dot, and a whole
   stroke. So the way of a dot that has only just begun grows from nothing (Craig: "strokes are not fading in on
   birth ... they are just appearing"), and a dot with no brush is a dot, however it is carried.

   IT KEEPS NOTHING from one asking to the next. So the same tick is the same strokes however it was come to: played
   up to, stepped straight to, come back to. (It used to remember where every dot was at every tick it looked back
   over, and to carry that from a scene to a change to the scene come to. That was for speed, when the processor
   drew the page; and it drew a stroke through where a dot was ON THE PAGE, so what carried a dot was in its stroke.
   docs/particle-two-clocks.md; docs/particle-shape.md: this file is the specification, and is not written for
   speed.)
   ============================================================ */
import { NOT_SAID, toldOver, turnedBy } from './told.js';
import { chanceOf } from './chance.js';

// THE STROKES
// It is told "tail": how many ticks long a stroke is at the most. It may be turned while it
// plays (set('tail', ticks)); a whole number, and none at the least.
// (None is settled here: how long a stroke should be is a time, and is judged in seconds by what
// is shown, show.js.)
const STROKE_NUMBERS = { tail: NOT_SAID };
// How long a stroke is, looked over: it must be told, a number of ticks, and not less than none.
// It is kept whole.
const wholeTicks = tail => {
  if (!(Number.isFinite(tail) && tail >= 0))
    throw new Error('The strokes must be told how long a stroke is, in ticks: ' + tail);
  return Math.round(tail);
};
const toldTail = told => wholeTicks(toldOver(STROKE_NUMBERS, told, 'The strokes').tail);
// AT HOW MANY PLACES THE WAY A DOT CAME IS SAID: one for about every eight ticks of stroke; three
// at the least (where it was, one between, where it is); and no more than thirty-three.
const PLACES = { least: 3, most: 33, ticks: 8 };
const placesFor = tail =>
  Math.max(PLACES.least, Math.min(PLACES.most, Math.ceil(tail / PLACES.ticks) + 1));

// EACH DOT'S OWN CHANCE ("keys": for each row of a thing that holds dots, a number from 0 to 1).
// A painter may make each dot a little different from the next (styles.js: "vary", "dab"), and
// what a dot looks like must be THE DOT'S, not its row's: the same dot is in one row of a scene,
// and may be in another row of a change, and of the scene come to. So it is by WHOSE PLACE THE
// ROW IS (its home, and which place of theirs: dots.js), which a scene and a change both say: a
// dot that is the same in two scenes is the same all the way; one that becomes another is the
// one it is going to be from the tap on, as a change names it. (A row that is nobody's place,
// and a thing that does not say whose its rows are: by the row.)
// (Worked out once for each thing, and kept as long as the thing is.)
const KEYS = new WeakMap(),
  KEY_CHANCE = 131;
function ownOf(thing) {
  let keys = KEYS.get(thing);
  if (keys) return keys;
  const { n, home, place } = thing;
  keys = new Float32Array(n);
  for (let i = 0; i < n; i++)
    keys[i] =
      home && place && home[i] >= 0
        ? chanceOf(home[i] * 1048576 + place[i], KEY_CHANCE)
        : chanceOf(i, KEY_CHANCE + 1);
  KEYS.set(thing, keys);
  return keys;
}

// WHICH ROWS ARE ONE THING'S ("layers": the first row and how many, of each in turn, in the order
// they are painted), for a painter that paints one thing at a time (painter.js, MELT). By which
// entity each row is part of, which a scene and a change say (dots.js). A FEW ROWS OF ANOTHER
// AMONG ONE THING'S ARE PAINTED WITH IT (in a change, a dot that is on its way to another thing
// is still among the rows of the one it left), and there are never more layers than so many:
// a painter does a pass over the whole picture for each.
const LAYERS = new WeakMap(),
  LAYERED = { least: 24, most: 24 };
function layersOf(thing) {
  let layers = LAYERS.get(thing);
  if (layers) return layers;
  const { n, entity } = thing,
    runs = [];
  for (let i = 0; i < n; i++) {
    const whose = entity ? entity[i] : -1,
      last = runs[runs.length - 1];
    if (last && last.whose === whose) last.count++;
    else runs.push({ whose, first: i, count: 1 });
  }
  // (a short run is painted with the one before it; and then two of one thing, side by side,
  // are one)
  const joined = [];
  for (const run of runs) {
    const last = joined[joined.length - 1];
    if (last && (run.count < LAYERED.least || last.whose === run.whose)) last.count += run.count;
    else joined.push({ ...run });
  }
  // (and if there are still too many, the smallest goes with the one before it, until not)
  while (joined.length > LAYERED.most) {
    let least = 1;
    for (let k = 2; k < joined.length; k++) if (joined[k].count < joined[least].count) least = k;
    joined[least - 1].count += joined[least].count;
    joined.splice(least, 1);
  }
  layers = Int32Array.from(joined.flatMap(run => [run.first, run.count]));
  LAYERS.set(thing, layers);
  return layers;
}

function createStrokes(told = {}) {
  let tail = toldTail(told),
    // (rows of its own, as long as the thing last asked about needs: how far back each dot's
    // way goes; how long before now the place being asked for is; its way; how long that is)
    n = -1,
    places = 0,
    reach = null,
    ago = null,
    path = null,
    long = null;
  // WHAT IT HANDS ON. The rows are its own, written over at the next asking.
  const out = {
    ...{ n: 0, now: null, places: PLACES.least, path: null, long: null },
    ...{ keys: null, layers: null }
  };

  // THE WAY EACH DOT CAME, at a tick: of a thing that holds dots.
  function at(thing, tick) {
    const now = thing.at(tick),
      K = placesFor(tail);
    if (thing.n !== n || K !== places) {
      n = thing.n;
      places = K;
      reach = new Float32Array(n);
      ago = new Float32Array(n);
      path = new Float32Array(n * K * 2);
      long = new Float32Array(n);
    }
    // (every place of every way is where its dot is, until it is said to have been elsewhere)
    let any = false;
    for (let i = 0; i < n; i++) {
      reach[i] = now.id[i] < 0 ? 0 : Math.max(0, Math.min(now.brush[i], now.been[i], tail));
      if (reach[i] > 0) any = true;
      for (let j = 0, o = i * K * 2; j < K; j++, o += 2) {
        path[o] = now.x[i];
        path[o + 1] = now.y[i];
      }
    }
    // WHERE EACH DOT WAS, at each place of its way but the last (which is where it is): its
    // whole reach ago at the first, and evenly nearer now after.
    if (any)
      for (let j = 0; j < K - 1; j++) {
        for (let i = 0; i < n; i++) ago[i] = reach[i] * (1 - j / (K - 1));
        const was = thing.was(tick, ago);
        for (let i = 0; i < n; i++) {
          if (!(reach[i] > 0)) continue;
          const o = (i * K + j) * 2;
          path[o] = was.x[i];
          path[o + 1] = was.y[i];
        }
      }
    // HOW LONG EACH WAY IS: from place to place along it.
    for (let i = 0; i < n; i++) {
      let all = 0;
      for (let j = 1, o = i * K * 2; j < K; j++, o += 2)
        all += Math.hypot(path[o + 2] - path[o], path[o + 3] - path[o + 1]);
      long[i] = all;
    }
    out.n = n;
    out.now = now;
    out.places = K;
    out.path = path;
    out.long = long;
    out.keys = ownOf(thing);
    out.layers = layersOf(thing);
    return out;
  }
  return {
    at,
    get tail() {
      return tail;
    },
    set: turnedBy('The strokes', {
      tail(ticks) {
        tail = wholeTicks(ticks);
      }
    }),
    // (it keeps nothing: there is nothing to let go of. Whoever works the strokes out elsewhere
    // may have something: card-strokes.js.)
    letGo() {}
  };
}
export { toldTail, PLACES, createStrokes, wholeTicks, placesFor, ownOf, layersOf };
