/* STROKE TRANSITIONS: real paint carried from one stroke frame to another (frames.js says what a
   stroke frame is).

   trackStrokeMotion() measures how fast the painted marks are going. createStrokeTransition(source,
   firstDestination, { samePicture, velocity, duration, compact }) returns
   sample(liveDestination, u, outgoingLive), u from 0 to 1 by the clock: a 3-place stroke frame.
   Its buffers are written over at the next sample. (With `fullPaths`, a frame of 5 places at either
   end gives 5 places back, a 3-place side straight between its own.) A side of any other number of
   places is read at three: its tail, middle and head.

   Across pictures, no mark of one is matched with a mark of the other. The source's marks leave
   and the destination's arrive, each as their own rows, on the engine's Starry Wind (STROKE_WIND):
   the source's rows first, then the destination's, in that order all the way. `compact` (for an
   interrupted turn) leaves the source's unseen marks behind and bounds how many are carried.
   With samePicture, row i stays row i and is interpolated.

   The destination is read at every sample, so it keeps moving; its rows are those of the first
   destination frame. The source keeps moving too: it is read from outgoingLive (rows as in
   `source`) when that is given, or else coasts on from `velocity`, slowing. */
import { dots } from '../dots.js';
import { change } from '../change.js';
import { plainKey } from '../chance.js';
import { createStrokeTrails } from './trails.js';
import { FRAME_FIELDS, checkStrokePaths, checkStrokeFrame } from './frames.js';

// The wind, as the engine is told it: the same for a page turn and for a transition. (Ticks, places
// and chance are each user's own.)
export const STROKE_WIND = {
  brush: 4,
  resting: 0,
  apart: { mode: 'starry', travel: 0.476, curl: 0.45, gust: 0.45, stagger: 0.14 },
  drift: 0,
  shows: 1,
  ease: { lifts: 0.3, settles: 0.4 }
};
const FLIGHT = { ticks: 150, places: 4 }; // a transition's own
// The most marks an interrupted turn carries on from. The largest ordinary mix is 61407, so only
// repeated redirection ever trims the faintest.
const SOURCE_MOST = 64000;

const FAINTEST = 0.004; // as the painter has it: fainter than this is not painted
// (story seconds, and page units per story second)
const COAST = 0.24; // how quickly carried motion dies away
const FASTEST = 0.6; // carried speeds stay under this
const SMOOTHED = 0.025; // over which measured speeds are filtered
const GAP = 0.15; // frames further apart than this are not compared
const LEAP = 3; // a mark faster than this has jumped, not moved

// (a row, read: three places of x and y; what "long" has beyond the way; FRAME_FIELDS; its key; and,
// for a 5-place row, how far its second and fourth places bend off the straight)
const LONG = 6,
  SEEN = 7,
  HERE = 8,
  KEY = 14,
  BEND = 15,
  ROW = 19;

const smooth = t => t * t * t * (t * (t * 6 - 15) + 10);
const clamp = t => Math.max(0, Math.min(1, t));
const lengthOf = p => span(p, 0, 2) + span(p, 2, 4);

// How fast the marks on screen are going. Hand record every painted frame, with the story time and
// something that stays the same for as long as row i is the same mark (and `frame.order` does).
export function trackStrokeMotion() {
  let n = -1,
    identity,
    order,
    time = 0,
    measured = false,
    heads,
    speeds,
    there, // the mark was seen in the last frame
    valid; // the mark has a speed

  function record(shown, seconds, id) {
    checkStrokePaths(shown, 'A tracked frame');
    if (!(shown.now?.seen?.length >= shown.n && shown.now.here?.length >= shown.n))
      throw new Error('A tracked frame needs now.seen and now.here, a number for each row');
    const dt = seconds - time;
    let compare = id === identity && shown.n === n && shown.order === order && dt >= 0 && dt <= GAP;
    const still = compare && dt < 1e-6;
    if (shown.n !== n) {
      heads = new Float32Array(shown.n * 2);
      speeds = new Float32Array(shown.n * 2);
      there = new Uint8Array(shown.n);
      valid = new Uint8Array(shown.n);
    }
    // (the same moment drawn again, as when paused, keeps its speeds; a different picture of the
    // same moment has none)
    if (still) {
      let same = true;
      for (let i = 0; same && i < n; i++) {
        if (!there[i]) continue;
        same =
          Math.abs(headOf(shown, i, 0) - heads[i * 2]) < 1e-5 &&
          Math.abs(headOf(shown, i, 1) - heads[i * 2 + 1]) < 1e-5;
      }
      if (same) return;
      compare = false;
    }
    const part = compare ? 1 - Math.exp(-dt / SMOOTHED) : 0;
    measured = false;
    for (let i = 0; i < shown.n; i++) {
      const x = headOf(shown, i, 0),
        y = headOf(shown, i, 1),
        seen =
          shown.now.seen[i] * shown.now.here[i] > FAINTEST &&
          Number.isFinite(x) &&
          Number.isFinite(y);
      let good = false;
      if (compare && seen && there[i]) {
        const vx = (x - heads[i * 2]) / dt,
          vy = (y - heads[i * 2 + 1]) / dt;
        if (Math.hypot(vx, vy) <= LEAP) {
          const keep = valid[i] ? 1 - part : 0;
          speeds[i * 2] = speeds[i * 2] * keep + vx * (1 - keep);
          speeds[i * 2 + 1] = speeds[i * 2 + 1] * keep + vy * (1 - keep);
          good = measured = true;
        }
      }
      valid[i] = good ? 1 : 0;
      there[i] = seen ? 1 : 0;
      heads[i * 2] = x;
      heads[i * 2 + 1] = y;
    }
    n = shown.n;
    identity = id;
    order = shown.order;
    time = seconds;
  }

  // x, y for every row of the last recorded frame (none for a row without a speed), or null
  function capture() {
    if (!measured) return null;
    const out = new Float32Array(n * 2);
    for (let i = 0; i < n; i++) {
      if (!valid[i]) continue;
      out[i * 2] = speeds[i * 2];
      out[i * 2 + 1] = speeds[i * 2 + 1];
    }
    return out;
  }

  return { record, capture };
}

// what row i is now, and its key (field by field: a loop over names is slow across this many rows)
function readNow(frame, i, to) {
  const now = frame.now;
  to[SEEN] = now.seen[i];
  to[HERE] = now.here[i];
  to[SEEN + 2] = now.size[i];
  to[SEEN + 3] = now.z[i];
  to[SEEN + 4] = now.r[i];
  to[SEEN + 5] = now.g[i];
  to[SEEN + 6] = now.b[i];
  to[KEY] = frame.keys ? frame.keys[i] : plainKey(i);
}

function read(frame, i, to) {
  const K = frame.places,
    path = frame.path;
  if (K === 3) {
    // (nearly every frame: its three places are the ones read)
    const at = i * 6;
    to[0] = path[at];
    to[1] = path[at + 1];
    to[2] = path[at + 2];
    to[3] = path[at + 3];
    to[4] = path[at + 4];
    to[5] = path[at + 5];
  } else {
    for (let j = 0; j < 3; j++) {
      const q = (j * (K - 1)) / 2,
        k = Math.floor(q),
        part = q - k,
        a = (i * K + k) * 2,
        b = (i * K + Math.min(K - 1, k + 1)) * 2;
      to[j * 2] = path[a] * (1 - part) + path[b] * part;
      to[j * 2 + 1] = path[a + 1] * (1 - part) + path[b + 1] * part;
    }
  }
  to[LONG] = frame.long[i] - lengthOf(to);
  readNow(frame, i, to);
}

// `read` for a row to be written as 5 places. A 5-place frame keeps places 0, 2 and 4 as they are,
// and the bends of the other two; any other frame is straight between its three.
function readFull(frame, i, to) {
  if (frame.places !== 5) {
    read(frame, i, to);
    to.fill(0, BEND, BEND + 4);
    return;
  }
  const path = frame.path,
    at = i * 10;
  for (let k = 0; k < 2; k++) {
    to[k] = path[at + k];
    to[2 + k] = path[at + 4 + k];
    to[4 + k] = path[at + 8 + k];
    to[BEND + k] = path[at + 2 + k] - (to[k] + to[2 + k]) / 2;
    to[BEND + 2 + k] = path[at + 6 + k] - (to[2 + k] + to[4 + k]) / 2;
  }
  let way = 0;
  for (let a = at; a < at + 8; a += 2) way += span(path, a, a + 2);
  to[LONG] = frame.long[i] - way;
  readNow(frame, i, to);
}

// Where a row in v has its path written: 5 places are laid out apart, and 3 are v's own first six
// numbers, so nothing is copied (and what changes the path changes v).
const pathOf = (v, full) => (full ? new Float64Array(10) : v.subarray(0, 6));

// the 5 places of the stroke in v
function lay(v, path) {
  for (let k = 0; k < 2; k++) {
    path[k] = v[k];
    path[2 + k] = (v[k] + v[2 + k]) / 2 + v[BEND + k];
    path[4 + k] = v[2 + k];
    path[6 + k] = (v[2 + k] + v[4 + k]) / 2 + v[BEND + 2 + k];
    path[8 + k] = v[4 + k];
  }
}

// every place on the head
function collapse(path) {
  const head = path.length - 2;
  for (let k = 0; k < head; k++) path[k] = path[head + (k & 1)];
}

// a stroke's places, and `extra` length beyond the way through them
function write(out, slot, v, path, extra) {
  const places = path.length,
    at = slot * places,
    to = out.path;
  let long = extra;
  if (places === 6) {
    // (nearly every row, written out: this is run for every one at every sample)
    to[at] = path[0];
    to[at + 1] = path[1];
    to[at + 2] = path[2];
    to[at + 3] = path[3];
    to[at + 4] = path[4];
    to[at + 5] = path[5];
    long += span(path, 0, 2);
    long += span(path, 2, 4);
  } else {
    for (let k = 0; k < places; k++) to[at + k] = path[k];
    for (let a = 0; a + 2 < places; a += 2) long += span(path, a, a + 2);
  }
  out.long[slot] = Math.max(0, long);
  writeNow(out, slot, v);
}

function writeNow(out, slot, v) {
  const now = out.now;
  now.seen[slot] = v[SEEN];
  now.here[slot] = v[HERE];
  now.size[slot] = v[SEEN + 2];
  now.z[slot] = v[SEEN + 3];
  now.r[slot] = v[SEEN + 4];
  now.g[slot] = v[SEEN + 5];
  now.b[slot] = v[SEEN + 6];
  out.keys[slot] = v[KEY];
}

// the length of one straight piece, from the place at `a` to the place at `b`
function span(path, a, b) {
  const x = path[b] - path[a],
    y = path[b + 1] - path[a + 1];
  return Math.sqrt(x * x + y * y);
}

// (the last place of a way is where its mark is)
const headOf = (frame, i, axis) => frame.path[((i + 1) * frame.places - 1) * 2 + axis];

const frameOf = (n, places = 3) => ({
  n,
  places,
  path: new Float32Array(n * places * 2),
  long: new Float32Array(n),
  keys: new Float32Array(n),
  now: Object.fromEntries(FRAME_FIELDS.map(name => [name, new Float32Array(n)]))
});

// the speeds carried on, by source row, eased under the limit
function eased(velocity, n) {
  const carried = new Float32Array(n * 2);
  for (let i = 0; velocity && i < n; i++) {
    const x = velocity[i * 2],
      y = velocity[i * 2 + 1],
      speed = Math.hypot(x, y);
    if (!Number.isFinite(speed)) continue;
    const share = 1 / Math.hypot(1, speed / FASTEST);
    carried[i * 2] = x * share;
    carried[i * 2 + 1] = y * share;
  }
  return carried;
}

// (how far a unit of carried speed has gone by now)
const coast = (elapsed, duration) => COAST * (1 - Math.exp((-elapsed * duration) / COAST));

// (what a sample is handed: the destination, and the source if it is still painted)
function checkSample(live, outgoingLive, sourceRows) {
  checkStrokeFrame(live, 'The live destination frame');
  if (!outgoingLive) return;
  checkStrokeFrame(outgoingLive, 'The live outgoing frame');
  if (outgoingLive.n < sourceRows)
    throw new Error('The live outgoing frame has fewer rows than the source');
}

// Row i stays row i. A row that one picture lacks stands where the other has it, not here.
function sameRows(sourceFrame, first, carried, duration, full) {
  const count = Math.max(sourceFrame.n, first.n),
    out = frameOf(count, full ? 5 : 3),
    readRow = full ? readFull : read,
    a = new Float64Array(ROW),
    b = new Float64Array(ROW),
    v = new Float64Array(ROW),
    path = pathOf(v, full);

  return function sample(live, u, outgoingLive = null) {
    checkSample(live, outgoingLive, sourceFrame.n);
    const elapsed = clamp(u),
      source = outgoingLive || sourceFrame,
      coasted = outgoingLive ? 0 : coast(elapsed, duration),
      t = smooth(elapsed);
    for (let i = 0; i < count; i++) {
      const left = i < sourceFrame.n,
        here = i < first.n && i < live.n;
      if (left) readRow(source, i, a);
      if (here) readRow(live, i, b);
      if (!left && !here) {
        a.fill(0);
        b.fill(0);
      } else if (!left) {
        a.set(b);
        a[HERE] = 0;
      } else if (!here) {
        b.set(a);
        b[HERE] = 0;
      }
      for (let k = 0; k < ROW; k++) v[k] = a[k] * (1 - t) + b[k] * t;
      if (left) {
        const far = coasted * (1 - t);
        for (let k = 0; k < 6; k += 2) {
          v[k] += carried[i * 2] * far;
          v[k + 1] += carried[i * 2 + 1] * far;
        }
      }
      if (full) lay(v, path);
      write(out, i, v, path, v[LONG]);
    }
    return out;
  };
}

// The source rows worth carrying on from: the seen ones, the faintest dropped if too many.
function seenRows(frame, most) {
  const seenOf = i => frame.now.seen[i] * frame.now.here[i];
  const rows = [];
  for (let i = 0; i < frame.n; i++) if (seenOf(i) > FAINTEST) rows.push(i);
  if (rows.length > most) {
    rows.sort((p, q) => seenOf(q) - seenOf(p) || p - q);
    rows.length = most;
    rows.sort((p, q) => p - q);
  }
  return rows;
}

// One side of a flight as the engine asks for it: its marks' heads, standing, and nothing of their
// paint. No place of one side is a place of the other.
function side(frame, rows, entity) {
  const n = rows.length,
    held = dots(n);
  held.seen.fill(1);
  held.size.fill(1);
  held.brush.fill(0);
  for (let k = 0; k < n; k++) {
    const x = headOf(frame, rows[k], 0),
      y = headOf(frame, rows[k], 1);
    held.x[k] = Number.isFinite(x) ? x : 0;
    held.y[k] = Number.isFinite(y) ? y : 0;
    held.id[k] = k;
  }
  return {
    n,
    home: new Int32Array(n).fill(-1),
    place: held.id,
    entity: new Int32Array(n).fill(entity),
    retold: 0,
    at: () => held,
    was: () => held
  };
}

// (motion trails: how far back a trail of 1 reaches, in story seconds; and the last part of a
// mark's own journey, over which its trail gives way to the stroke as authored)
const TRAIL = 0.064;
const LANDING = 0.13;
// (a head further than this from the sample before, in page units, about 200px on a 960x720 canvas,
// has wrapped across the page: no trail joins the two)
const LEAPT = 0.5;

// The flight between two pictures, worked out: which source rows are carried, where each side's
// marks start and how the wind takes them. createStrokeTransition takes one as `prepared`. It reads
// only n, places and path of each frame (and, when compact, now.seen and now.here of the source),
// so a worker may be handed no more than those. `windMode`, if said, is the change's apart mode in
// place of STROKE_WIND's (change.js says which there are, and refuses any other).
export function planStrokeWind(
  sourceFrame,
  first,
  { compact = false, most = SOURCE_MOST, chance = 7, ease = null, windMode } = {}
) {
  checkStrokePaths(sourceFrame, 'The source frame');
  checkStrokePaths(first, 'The destination frame');
  if (
    compact &&
    !(sourceFrame.now?.seen?.length >= sourceFrame.n && sourceFrame.now.here?.length >= sourceFrame.n)
  )
    throw new Error('A compact plan needs the source frame’s now.seen and now.here');
  const rows = compact
      ? seenRows(sourceFrame, most)
      : Array.from({ length: sourceFrame.n }, (_, i) => i),
    leaving = side(sourceFrame, rows, 0),
    coming = side(
      first,
      Array.from({ length: first.n }, (_, i) => i),
      1
    ),
    // (where each side's marks were at the start: a way is measured from there)
    started = [leaving.at(), coming.at()],
    planned = change(
      leaving,
      coming,
      {
        ...STROKE_WIND,
        ...(windMode !== undefined && { apart: { ...STROKE_WIND.apart, mode: windMode } }),
        ...(ease && { ease }),
        ...FLIGHT,
        chance
      },
      0
    );
  return { change: planned, rows, started, ticks: FLIGHT.ticks };
}

// The source's marks leave and the destination's arrive, each offset by its own way on the wind.
function onTheWind(sourceFrame, first, carried, duration, plan, fullPaths) {
  const { change: flight, rows, started } = plan,
    full = fullPaths && (sourceFrame.places === 5 || first.places === 5),
    rowA = new Int32Array(rows.length),
    rowB = new Int32Array(first.n),
    ago = new Float32Array(flight.n),
    out = frameOf(rows.length + first.n, full ? 5 : 3),
    readRow = full ? readFull : read,
    v = new Float64Array(ROW),
    path = pathOf(v, full);
  for (let row = 0; row < flight.n; row++) {
    if (flight.fromRow[row] >= 0) rowA[flight.fromRow[row]] = row;
    else rowB[flight.toRow[row]] = row;
  }

  let trails = null,
    following = false; // whether this sample lays strokes along their trails

  // Moves the mark in v: its head as far as the wind has it now, its tail as far as it had it a
  // stroke ago. With no `was`, the whole stroke goes with its head.
  function blow(now, was, row, x, y) {
    const dx = now.x[row] - x,
      dy = now.y[row] - y;
    if (was) {
      const tx = was.x[row] - x,
        ty = was.y[row] - y;
      // (the tail all the way back to then, the middle half way, the head where it is now)
      v[0] += dx + (tx - dx);
      v[1] += dy + (ty - dy);
      v[2] += dx + (tx - dx) * 0.5;
      v[3] += dy + (ty - dy) * 0.5;
    } else {
      v[0] += dx;
      v[1] += dy;
      v[2] += dx;
      v[3] += dy;
    }
    v[4] += dx;
    v[5] += dy;
    v[SEEN] *= now.seen[row];
    v[SEEN + 2] *= now.size[row];
  }

  // how much of its trail a mark shows: all of it from as soon as it sets out, easing in just
  // before, and out over the end of its own journey, to none as it lands (no later than the end)
  function travelling(row, tick) {
    const { wait, takes, rests } = flight.made,
      rest = rests?.[row] ?? 0,
      start = wait[row] + rest,
      end = Math.min(FLIGHT.ticks, wait[row] + takes[row] - rest),
      s = (tick - start) / Math.max(1, end - start);
    return smooth(clamp((s + 0.1) / 0.11)) * smooth(clamp((1 - s) / LANDING));
  }

  // the mark in v, written as output row `slot`, `weight` of it lying along where its head has been
  function put(slot, weight, soft, dotted) {
    if (full) lay(v, path);
    const taken = following ? trails.follow(slot, path, 0, out.places, weight, soft) : 0;
    if (dotted) collapse(path);
    // (length the path does not show goes as the history takes over)
    write(out, slot, v, path, dotted ? 0 : v[LONG] * (1 - taken));
  }

  // With a 4th argument, { trail, dots, speed }, a stroke on the wind lies along the way its head
  // has really gone, `trail` times as far back as usual (every mark a dot with `dots` or a trail of
  // 0). So does a source mark coasting on, to the end. `speed` is how fast story time is being
  // played: a longer step than that allows for is a seek.
  return function sample(live, u, outgoingLive = null, motion = null) {
    checkSample(live, outgoingLive, sourceFrame.n);
    const elapsed = clamp(u),
      source = outgoingLive || sourceFrame,
      coasted = outgoingLive ? 0 : coast(elapsed, duration),
      flying = elapsed > 0 && elapsed < 1,
      tick = elapsed * FLIGHT.ticks,
      dotted = motion && (motion.dots || motion.trail === 0);
    let now = null,
      was = null;
    following = false;
    if (flying) {
      now = flight.at(tick);
      if (!motion) {
        ago.fill(Math.min(tick, STROKE_WIND.brush));
        was = flight.was(tick, ago);
      }
    }
    if (motion) {
      const { trail = 1, dots: asDots = false, speed = 1 } = motion;
      if (!asDots && trail > 0) {
        trails ||= createStrokeTrails(out.n, { maxStep: LEAPT });
        trails.begin(elapsed * duration, TRAIL * trail, GAP * Math.max(1, speed));
        following = true;
      } else trails?.forget();
    }

    for (let k = 0; k < rows.length; k++) {
      const i = rows[k];
      readRow(source, i, v);
      if (coasted !== 0) {
        const x = carried[i * 2] * coasted,
          y = carried[i * 2 + 1] * coasted;
        v[0] += x;
        v[1] += y;
        v[2] += x;
        v[3] += y;
        v[4] += x;
        v[5] += y;
      }
      if (flying) blow(now, was, rowA[k], started[0].x[k], started[0].y[k]);
      else if (elapsed >= 1) v[SEEN] = 0;
      // (a coasting mark slows to a stop: its trail draws in with it, not left hanging long)
      const coasting =
        following && !outgoingLive && (carried[i * 2] !== 0 || carried[i * 2 + 1] !== 0);
      const m = coasting ? 1 : following && flying ? travelling(rowA[k], tick) : 0;
      put(k, m, full && coasting, dotted);
    }
    for (let j = 0; j < first.n; j++) {
      const there = j < live.n;
      if (there) readRow(live, j, v);
      else v.fill(0);
      if (flying) blow(now, was, rowB[j], started[1].x[j], started[1].y[j]);
      else if (elapsed <= 0) v[SEEN] = 0;
      put(rows.length + j, following && flying ? travelling(rowB[j], tick) : 0, false, dotted);
    }
    return out;
  };
}

// (sourceFrame is read at every sample and not copied: hand it a frozen one)
export function createStrokeTransition(
  sourceFrame,
  firstDestinationFrame,
  {
    samePicture = false,
    velocity = null,
    duration = 2.5,
    compact = false,
    most = SOURCE_MOST,
    chance = 7,
    windMode,
    // a planStrokeWind of these two frames, made elsewhere (then compact, most, chance and windMode
    // are its own); one without `was` is only for samples given `motion`
    prepared = null,
    // the wind's spring, when not STROKE_WIND's (a prepared change has its own)
    ease = null,
    fullPaths = false
  } = {}
) {
  checkStrokeFrame(sourceFrame, 'The source frame');
  checkStrokeFrame(firstDestinationFrame, 'The destination frame');
  const carried = eased(velocity, sourceFrame.n);
  if (samePicture) {
    const full = fullPaths && (sourceFrame.places === 5 || firstDestinationFrame.places === 5);
    return sameRows(sourceFrame, firstDestinationFrame, carried, duration, full);
  }
  return onTheWind(
    sourceFrame,
    firstDestinationFrame,
    carried,
    duration,
    prepared ||
      planStrokeWind(sourceFrame, firstDestinationFrame, {
        compact,
        most,
        chance,
        ease,
        windMode
      }),
    fullPaths
  );
}
