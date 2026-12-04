/* ============================================================
   THE NEAREST FIRST

   A general thing, with nothing of the engine in it: some points, each to take the nearest of some others that is
   still free. A change of page uses it for an entity that is another form of itself: each of her dots takes the
   nearest of her places.
   ============================================================ */

// THE NEAREST FIRST. Each of "these" takes the nearest of "those" that is still free and no farther
// than "reach". It gives how many pairs it has made, into "pairA" and "pairB". (Those are kept in
// a grid of cells, so that a dot looks only at what is near it.)
function nearestFirst(these, those, ax, ay, bx, by, reach, pairA, pairB) {
  let made = 0;
  if (!these.length || !those.length) return made;
  let x0 = Infinity,
    y0 = Infinity,
    x1 = -Infinity,
    y1 = -Infinity;
  for (const b of those) {
    if (bx[b] < x0) x0 = bx[b];
    if (bx[b] > x1) x1 = bx[b];
    if (by[b] < y0) y0 = by[b];
    if (by[b] > y1) y1 = by[b];
  }
  const cell = Math.max(
      reach / 32,
      Math.min(reach / 2, Math.sqrt((Math.max(1e-9, (x1 - x0) * (y1 - y0)) * 8) / those.length)),
      Math.max(x1 - x0, y1 - y0) / 256,
      1e-6
    ),
    wide = Math.floor((x1 - x0) / cell) + 1,
    high = Math.floor((y1 - y0) / cell) + 1,
    rings = Math.ceil(reach / cell);
  const start = new Int32Array(wide * high + 1),
    cellOf = b => Math.floor((by[b] - y0) / cell) * wide + Math.floor((bx[b] - x0) / cell);
  for (const b of those) start[cellOf(b) + 1]++;
  for (let c = 0; c < wide * high; c++) start[c + 1] += start[c];
  const list = new Int32Array(those.length),
    fill = start.slice(0, wide * high),
    live = new Int32Array(wide * high);
  for (const b of those) {
    const c = cellOf(b);
    list[fill[c]++] = b;
    live[c]++;
  }
  const reach2 = reach * reach;
  let left = those.length;
  // (A dot's turn comes by a fixed stride through the list, not in the order they were given: else
  // those given first would take the near ones from all the rest.)
  const n = these.length;
  let stride = Math.max(1, Math.round(n * 0.6180339887));
  const gcd = (a, b) => (b ? gcd(b, a % b) : a);
  while (gcd(stride, n) !== 1) stride++;
  for (let t = 0, at = 0; t < n && left > 0; t++, at = (at + stride) % n) {
    const a = these[at],
      px = ax[a],
      py = ay[a],
      cx = Math.floor((px - x0) / cell),
      cy = Math.floor((py - y0) / cell);
    let best = -1,
      bestAt = -1,
      least = reach2;
    // (ring by ring outward, until no ring still to look at can hold a nearer one: a cell of the
    // ring so many out is nowhere nearer than one cell fewer. One ring past the first that holds
    // any is not enough: a place found on the slant of its ring may be farther than one straight
    // along in a ring beyond.)
    for (let ring = 0; ring <= rings; ring++) {
      const clear = (ring - 1) * cell;
      if (ring > 1 && clear * clear > least) break;
      const lo = cy - ring,
        hi = cy + ring,
        le = cx - ring,
        ri = cx + ring;
      if (hi < 0 || lo >= high || ri < 0 || le >= wide) continue;
      for (let gy = Math.max(0, lo); gy <= hi && gy < high; gy++) {
        const edge = gy === lo || gy === hi;
        for (let gx = le; gx <= ri; gx += edge ? 1 : Math.max(1, ri - le)) {
          if (gx < 0 || gx >= wide) continue;
          const c = gy * wide + gx;
          if (!live[c]) continue;
          for (let k = start[c], stop = start[c] + live[c]; k < stop; k++) {
            const b = list[k],
              dx = bx[b] - px,
              dy = by[b] - py,
              d = dx * dx + dy * dy;
            if (d <= least) {
              least = d;
              best = b;
              bestAt = k;
            }
          }
        }
      }
    }
    // (the one taken changes places with the last free one of its cell, so that a cell's free dots
    // are always its first)
    if (best >= 0) {
      const c = cellOf(best),
        end = start[c] + --live[c];
      list[bestAt] = list[end];
      list[end] = best;
      left--;
      pairA[made] = a;
      pairB[made] = best;
      made++;
    }
  }
  return made;
}

export { nearestFirst };
