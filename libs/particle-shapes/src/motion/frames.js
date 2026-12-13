/* STROKE FRAMES: a painted picture, kept, copied and put in order.

   A stroke frame is { n, places, path, long, keys, now: { seen, here, size, z, r, g, b } }: n rows,
   each a stroke of `places` x, y pairs, tail first and head last. Whoever makes one usually writes
   over it at the next asking.

   freezeStrokeFrame(frame) keeps a picture as it is now; copyStrokeFrameInto(frame, buffer) does the
   same into an earlier such copy. createStrokeOrder(first) holds rows to identities (`ids`) across
   frames that re-sort them; createStrokeDepthOrder() hands the painter a transition's rows in the
   order its two ends are painted in. */

import { plainKey } from '../chance.js';

export const FRAME_FIELDS = ['seen', 'here', 'size', 'z', 'r', 'g', 'b'];

const holds = (row, length) => row != null && row.length >= length;

// Its rows and places: every stroke has its x, y pairs. `what` names the frame in the error.
export function checkStrokePaths(frame, what) {
  const { n, places, path } = frame || {};
  if (!Number.isInteger(n) || n < 0) throw new Error(what + ' needs n, a whole number of rows');
  if (!Number.isInteger(places) || places < 1)
    throw new Error(what + ' needs places, a whole number of x, y places to a stroke, 1 or more');
  if (!holds(path, n * places * 2))
    throw new Error(what + ' needs path with n × places × 2 = ' + n * places * 2 + ' numbers');
}

// All that is painted of it: paths, `long`, what each row is now, and `keys` if it has them.
export function checkStrokeFrame(frame, what) {
  checkStrokePaths(frame, what);
  const { n, long, keys, now } = frame;
  if (!holds(long, n)) throw new Error(what + ' needs long, a number for each row');
  if (keys && !holds(keys, n)) throw new Error(what + ' has keys for fewer rows than n');
  for (const name of FRAME_FIELDS)
    if (!holds(now?.[name], n))
      throw new Error(what + ' needs now.' + name + ', a number for each row');
}

// The first `count` numbers of `from`, into `to`: all at once from a typed array that has them.
// (for the files of motion/: not handed on by the front door)
export function copyStrokeValues(to, from, count) {
  if (ArrayBuffer.isView(from) && from.length >= count)
    to.set(from.length === count ? from : from.subarray(0, count));
  else for (let k = 0; k < count; k++) to[k] = from[k];
}

// (typed or plain, longer or not: one new array of just the numbers asked for)
function kept(from, count) {
  const to = new Float32Array(count);
  copyStrokeValues(to, from, count);
  return to;
}

export function freezeStrokeFrame(frame) {
  checkStrokeFrame(frame, 'A stroke frame');
  const { n, places } = frame;
  const now = {};
  for (const name of FRAME_FIELDS) now[name] = kept(frame.now[name], n);
  return {
    n,
    places,
    path: kept(frame.path, n * places * 2),
    long: kept(frame.long, n),
    keys: frame.keys
      ? kept(frame.keys, n)
      : Float32Array.from({ length: n }, (_, i) => plainKey(i)),
    now
  };
}

export function copyStrokeFrameInto(frame, buffer) {
  const { n, places } = frame;
  if (!buffer || buffer.n !== n || buffer.places !== places) return freezeStrokeFrame(frame);
  checkStrokeFrame(frame, 'A stroke frame');
  copyStrokeValues(buffer.path, frame.path, n * places * 2);
  copyStrokeValues(buffer.long, frame.long, n);
  if (frame.keys) copyStrokeValues(buffer.keys, frame.keys, n);
  else for (let i = 0; i < n; i++) buffer.keys[i] = plainKey(i);
  for (const name of FRAME_FIELDS) copyStrokeValues(buffer.now[name], frame.now[name], n);
  return buffer;
}

// A picture that re-sorts its rows by depth at every frame, held to the rows of its first frame.
export function createStrokeOrder(first) {
  if (!first.ids) return frame => frame;
  const out = freezeStrokeFrame(first);
  const { n, places } = first,
    span = places * 2,
    rowOf = new Int32Array(n).fill(-1);
  for (let row = 0; row < n; row++) {
    const id = first.ids[row];
    if (!Number.isInteger(id) || id < 0 || id >= n || rowOf[id] >= 0)
      throw new Error('Stroke order needs ids that are each of 0 to n - 1 once');
    rowOf[id] = row;
  }
  const { seen, here, size, z, r, g, b } = out.now;
  const drawOrder = (out.drawOrder = new Int32Array(n)),
    taken = new Uint8Array(n);
  return frame => {
    if (frame.n !== n || frame.places !== places || !frame.ids)
      throw new Error('Stroke order needs frames with ids, and the n and places of its first');
    const { now } = frame;
    // (all the ids are checked before anything is written: a refused frame changes nothing)
    taken.fill(0);
    for (let row = 0; row < n; row++) {
      const id = frame.ids[row],
        to = rowOf[id];
      if (to === undefined) throw new Error('Stroke order was given an id its first frame has not');
      if (taken[to]) throw new Error('Stroke order was given the duplicate id ' + id);
      taken[to] = 1;
    }
    for (let row = 0; row < n; row++) {
      const to = rowOf[frame.ids[row]];
      drawOrder[row] = to;
      for (let k = 0; k < span; k++) out.path[to * span + k] = frame.path[row * span + k];
      // (field by field: a loop over names is slow across this many rows)
      seen[to] = now.seen[row];
      here[to] = now.here[row];
      size[to] = now.size[row];
      z[to] = now.z[row];
      r[to] = now.r[row];
      g[to] = now.g[row];
      b[to] = now.b[row];
      out.long[to] = frame.long[row];
      // (with no keys, each row keeps the one it was given with the first frame)
      if (frame.keys) out.keys[to] = frame.keys[row];
    }
    return out;
  };
}

// A transition's rows handed to the painter in depth order: the leaving picture's first, then the
// arriving's. `leaving` and `arriving` are each a drawOrder (or nothing: as they are).
export function createStrokeDepthOrder() {
  let out = null;
  return (frame, leaving, arriving, arrivingCount = arriving ? arriving.length : 0) => {
    if (!leaving && !arriving) return frame;
    const split = frame.n - arrivingCount;
    if (!(split >= 0) || (leaving && leaving.length < split))
      throw new Error('Stroke depth order was given rows that do not fit the frame');
    if (arriving && arriving.length < arrivingCount)
      throw new Error('Stroke depth order was given too few arriving rows');
    if (out?.n !== frame.n || out.places !== frame.places) out = freezeStrokeFrame(frame);
    const span = frame.places * 2;
    const { now } = frame;
    const { seen, here, size, z, r, g, b } = out.now;
    for (let row = 0; row < frame.n; row++) {
      const from =
        row >= split
          ? split + (arriving ? arriving[row - split] : row - split)
          : leaving
            ? leaving[row]
            : row;
      for (let k = 0; k < span; k++) out.path[row * span + k] = frame.path[from * span + k];
      seen[row] = now.seen[from];
      here[row] = now.here[from];
      size[row] = now.size[from];
      z[row] = now.z[from];
      r[row] = now.r[from];
      g[row] = now.g[from];
      b[row] = now.b[from];
      out.long[row] = frame.long[from];
      out.keys[row] = frame.keys ? frame.keys[from] : plainKey(from);
    }
    return out;
  };
}
