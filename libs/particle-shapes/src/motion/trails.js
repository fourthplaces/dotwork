/* STROKE TRAILS: each stroke laid along the way its head has really gone.

   createStrokeTrails(count) serves `count` rows. Once a frame call begin(time, reach, gap), then
   follow(row, path, offset, places, weight) once for every row, moving or not. A stroke is `places`
   places of x, y in `path` from `offset`, tail first and head last. follow keeps the head, and
   blends each other place toward where the head was: place i of 0..places-1, with
   u = i / (places - 1), goes (1 - u)² × reach seconds back. The head is never written.

   Time is what is handed in. The same time again samples the same; a step back, or one longer than
   `gap`, starts the history over.

   With createStrokeTrails(count, { maxStep }), a head further than maxStep (in path units) from
   where it was at the sample before has jumped, as on wrapping across a page: that row's history
   starts over from the new head, so no streak joins the two. */

// how many moments are kept for each row; a reach is covered by KEPT - 2 spacings of them
const KEPT = 12;

const clamp = t => Math.max(0, Math.min(1, t));
const smooth = t => t * t * t * (t * (t * 6 - 15) + 10);

export function createStrokeTrails(count, { maxStep = Infinity } = {}) {
  const farthest = maxStep * maxStep;
  // one ring of moments serves every row. The newest moment is written over until it is far enough
  // from the one before, so the ring reaches back over the whole trail at any frame rate.
  const times = new Float64Array(KEPT),
    heads = new Float32Array(count * KEPT * 2);
  let newest = 0,
    last = -1, // the slot of the sample before this one, or -1 for none
    held = 0,
    ready = 0,
    now = 0,
    back = 0,
    // (for each place but the head: the moments either side of its age, and how far between; worked
    // out once a frame, for the number of places last asked for)
    laid = 0,
    older = [],
    newer = [],
    part = [];

  const before = slot => (slot + KEPT - 1) % KEPT;

  function begin(timeSeconds, reachSeconds, gapSeconds) {
    const since = timeSeconds - times[newest];
    // (the newest slot, unless this sample moves on to the next, is written over: each row reads it
    // before writing)
    last = newest;
    if (!held || since < -1e-9 || since > gapSeconds) {
      newest = 0;
      last = -1;
      held = 1;
    } else if (
      since > 1e-6 &&
      (held === 1 || times[newest] - times[before(newest)] >= reachSeconds / (KEPT - 2))
    ) {
      newest = (newest + 1) % KEPT;
      held = Math.min(KEPT, held + 1);
    }
    times[newest] = now = timeSeconds;
    back = reachSeconds;
    laid = 0;
    ready = back > 0 ? clamp((now - times[(newest - held + 1 + KEPT) % KEPT]) / back) : 0;
  }

  function lay(places) {
    for (let p = 0; p < places - 1; p++) {
      const age = 1 - p / (places - 1),
        target = now - age * age * back;
      let low = newest,
        high = newest;
      for (let k = 1; k < held && times[low] > target; k++) {
        high = low;
        low = before(low);
      }
      older[p] = low;
      newer[p] = high;
      part[p] = times[high] > times[low] ? clamp((target - times[low]) / (times[high] - times[low])) : 0;
    }
    laid = places;
  }

  // returns how much of the history was taken: `weight`, less while the history is short of `reach`
  // (`soft` eases into it as the history fills)
  function follow(row, path, offset, places, weight, soft = false) {
    const base = row * KEPT,
      head = offset + (places - 1) * 2;
    if (last >= 0) {
      const dx = path[head] - heads[(base + last) * 2],
        dy = path[head + 1] - heads[(base + last) * 2 + 1];
      if (dx * dx + dy * dy > farthest)
        for (let k = base; k < base + KEPT; k++) {
          heads[k * 2] = path[head];
          heads[k * 2 + 1] = path[head + 1];
        }
    }
    heads[(base + newest) * 2] = path[head];
    heads[(base + newest) * 2 + 1] = path[head + 1];
    const taken = weight * (soft ? smooth(ready) : ready);
    if (!(taken > 0)) return 0;
    if (laid !== places) lay(places);
    for (let p = 0; p < places - 1; p++) {
      const a = (base + older[p]) * 2,
        b = (base + newer[p]) * 2,
        at = offset + p * 2,
        x = heads[a] + (heads[b] - heads[a]) * part[p],
        y = heads[a + 1] + (heads[b + 1] - heads[a + 1]) * part[p];
      path[at] += (x - path[at]) * taken;
      path[at + 1] += (y - path[at + 1]) * taken;
    }
    return taken;
  }

  function forget() {
    held = 0;
    ready = 0;
  }

  return { begin, follow, forget };
}
