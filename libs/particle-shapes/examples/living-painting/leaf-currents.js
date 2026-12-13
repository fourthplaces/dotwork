/* ============================================================
   THE MAPLE'S LEAVES IN A FINGER-DRAWN CURRENT: only the leaves are carried, and they are let go
   of as the picture turns.

   leafCurrents(maple, leafIds) -> { setStrokes(list), apply(frame, seconds, change = null, tick = 0), count }
   maple: the book picture ({ n, entity: Int32Array }); leafIds: a Set of its entity ids that are leaves.
   frame: PS.createStrokes() output (3 places a mark, y down, half-size 1.2 x 0.9). It is never
   written to: path, now.x, now.y and now.seen are copied into buffers kept here, and a new frame
   is handed back that shares everything else. With nothing to do the frame given is handed back.

   The leaves are copied, in the maple's own row order, into a compact frame of their own and
   gestureField (gestures.js, anchored at the head, one pass of 90 s) is run on that: so a leaf's
   phase is by its place among the leaves, whatever row it is in at the time, and nothing else on
   the page (trunk, sky, gull, what is coming in) can be touched.
   IN A TURN (change given) a leaf's row is found through change.made.fromRow, and the current is
   faded out over the first 35% of that leaf's own journey (from made.tap + made.wait[row], for
   made.takes[row]); after that the row is exactly the turn's own.
   ============================================================ */
import { gestureField } from './gestures.js';

const HW = 1.2, HH = 0.9, PERIOD = 90, RELEASE = 0.35;

// a number said for a row: one for each row, one for all, or not said
const rowNumber = (v, i, otherwise) => {
  const x = typeof v === 'number' ? v : v != null && typeof v === 'object' ? v[i] : undefined;
  return Number.isFinite(x) ? x : otherwise;
};
// a buffer as long as (and of the kind of) another, kept while it fits
const sized = (buf, src) => (buf && buf.length === src.length && buf.constructor === src.constructor ? buf : new src.constructor(src.length));

export function leafCurrents(maple, leafIds) {
  const entity = maple?.entity, total = entity ? Math.min(Number(maple.n) || 0, entity.length) : 0;
  let count = 0;
  if (leafIds && typeof leafIds.has === 'function') for (let i = 0; i < total; i++) if (leafIds.has(entity[i])) count++;
  // the leaves' rows in the maple, in its order
  const source = new Int32Array(count);
  for (let i = 0, j = 0; i < total; i++) if (leafIds.has?.(entity[i]) && j < count) source[j++] = i;

  // the compact frame the field works on, and each leaf's row and weight this frame
  const cPath = new Float32Array(count * 6), cSeen = new Float32Array(count);
  const compact = { n: count, places: 3, path: cPath, now: { seen: cSeen }, gestureAnchor: 2 };
  const weight = new Float32Array(count), turnRows = new Int32Array(count);
  const rest = new Array(count).fill(null); // (no kind: every leaf may be carried whole)
  const inverse = new Int32Array(total);
  let field = null, cachedChange = null, cachedFrom = null;
  let oPath = null, oX = null, oY = null, oSeen = null;

  function setStrokes(list) {
    const made = count > 0 && Array.isArray(list) && list.length ? gestureField(rest, HW, HH, list, { period: PERIOD }) : null;
    field = made && made.strokes > 0 ? made : null;
  }

  // each leaf's row in a turn: the row that came from its row in the maple (worked out once a change)
  function rowsIn(change) {
    const from = change?.made?.fromRow;
    if (!from || typeof from.length !== 'number') return null;
    if (cachedChange === change && cachedFrom === from) return turnRows;
    inverse.fill(-1);
    for (let r = 0; r < from.length; r++) {
      const s = from[r];
      if (s >= 0 && s < total && inverse[s] < 0) inverse[s] = r;
    }
    for (let j = 0; j < count; j++) turnRows[j] = inverse[source[j]];
    cachedChange = change; cachedFrom = from;
    return turnRows;
  }

  function apply(frame, seconds, change = null, tick = 0) {
    const path = frame?.path, now = frame?.now;
    if (!field || !path || !now || !now.x || !now.y) return frame;
    if (frame.places != null && frame.places !== 3) return frame;
    const n = Math.min(Number.isFinite(frame.n) ? frame.n : Infinity, Math.floor(path.length / 6), now.x.length, now.y.length);
    const rows = change ? rowsIn(change) : source;
    if (!rows) return frame;

    // how much of the current each leaf still has (1 before a turn; let go of early in its journey)
    const made = change ? change.made : null;
    const tap = made ? rowNumber(made.tap, 0, rowNumber(change.tap, 0, 0)) : 0;
    const t = Number(tick) || 0;
    let any = false;
    for (let j = 0; j < count; j++) {
      const r = rows[j];
      let w = 0;
      if (r >= 0 && r < n) {
        if (!made) w = 1;
        else {
          const begun = t - (tap + rowNumber(made.wait, r, 0)), takes = rowNumber(made.takes, r, 0);
          if (begun <= 0) w = 1;
          else if (takes > 0) {
            const u = begun / (takes * RELEASE);
            w = u >= 1 ? 0 : 1 - u * u * (3 - 2 * u);
          }
        }
      }
      weight[j] = w;
      if (w > 0) any = true;
    }
    if (!any) return frame;

    // the leaves alone, as they are now (one that is let go of is not looked at)
    for (let j = 0; j < count; j++) {
      const c = 6 * j;
      cSeen[j] = 1;
      if (weight[j] > 0) {
        const o = 6 * rows[j];
        for (let q = 0; q < 6; q++) cPath[c + q] = path[o + q];
      } else for (let q = 0; q < 6; q++) cPath[c + q] = NaN;
    }
    field(compact, seconds);

    // a frame of our own: the one given is left as it was
    oPath = sized(oPath, path); oPath.set(path);
    oX = sized(oX, now.x); oX.set(now.x);
    oY = sized(oY, now.y); oY.set(now.y);
    const seen = now.seen || null;
    if (seen) { oSeen = sized(oSeen, seen); oSeen.set(seen); }

    for (let j = 0; j < count; j++) {
      const w = weight[j];
      if (!(w > 0)) continue;
      const r = rows[j], o = 6 * r, c = 6 * j;
      const hx = path[o + 4], hy = path[o + 5], fx = cPath[c + 4], fy = cPath[c + 5];
      if (!Number.isFinite(fx) || !Number.isFinite(fy)) continue;
      if (seen && cSeen[j] < 1 && r < seen.length) oSeen[r] = seen[r] * (1 - w * (1 - cSeen[j]));
      // (not moved: left as copied, to the bit)
      if (cPath[c] === path[o] && cPath[c + 1] === path[o + 1] && cPath[c + 2] === path[o + 2] &&
          cPath[c + 3] === path[o + 3] && fx === hx && fy === hy) continue;
      if (w >= 1) {
        for (let q = 0; q < 6; q++) oPath[o + q] = cPath[c + q];
      } else {
        // the field's move is rigid (a shift of the head, a turn about it): so is a part of it
        const sx = (fx - hx) * w, sy = (fy - hy) * w;
        let ax = path[o] - hx, ay = path[o + 1] - hy, bx = cPath[c] - fx, by = cPath[c + 1] - fy;
        if (!(ax * ax + ay * ay > 1e-24)) { ax = path[o + 2] - hx; ay = path[o + 3] - hy; bx = cPath[c + 2] - fx; by = cPath[c + 3] - fy; }
        const turn = ax * ax + ay * ay > 1e-24 ? Math.atan2(ax * by - ay * bx, ax * bx + ay * by) * w : 0;
        const co = Math.cos(turn), si = Math.sin(turn);
        for (let q = 0; q < 2; q++) {
          const ox = path[o + 2 * q] - hx, oy = path[o + 2 * q + 1] - hy;
          oPath[o + 2 * q] = hx + sx + co * ox - si * oy;
          oPath[o + 2 * q + 1] = hy + sy + si * ox + co * oy;
        }
        oPath[o + 4] = hx + sx; oPath[o + 5] = hy + sy;
      }
      oX[r] = oPath[o + 4]; oY[r] = oPath[o + 5];
    }
    return { ...frame, path: oPath, now: { ...now, x: oX, y: oY, seen: seen ? oSeen : now.seen } };
  }

  return { setStrokes, apply, count };
}
