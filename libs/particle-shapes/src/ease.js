/* ============================================================
   AN EASE: the shape of a dot's going

   It takes how far through its time a dot is (0 to 1) and gives how far along its way it is (0 to 1).
   ============================================================ */
// THE STEP FUNCTION'S SHAPE: an ease. It takes how far through (0 to 1) and gives how far along (0
// to 1). AN EASE IS FOUR NUMBERS: where the two handles of its curve are (x1, y1, x2, y2). It is
// the curve that tweening engines and CSS draw (cubic-bezier): from the bottom-left corner of a box
// to its top-right, pulled toward the two handles. Craig: "I would like to be able to adjust the
// easing functions too". To adjust an ease is to move a handle. The usual ones, by their usual
// names, are only four numbers each.
const EASES = {
  linear: [0, 0, 1, 1],
  easeIn: [1 / 3, 0, 2 / 3, 0], // exactly the cube
  easeOut: [1 / 3, 1, 2 / 3, 1],
  easeInOut: [0.65, 0, 0.35, 1],
  easeInQuad: [1 / 3, 0, 2 / 3, 1 / 3], // exactly the square
  easeOutQuad: [1 / 3, 2 / 3, 2 / 3, 1],
  easeInOutQuad: [0.45, 0, 0.55, 1],
  easeInOutSine: [0.37, 0, 0.63, 1]
};
// The curve the four numbers say. A handle cannot be left or right of its box, so the curve never
// doubles back.
function bezier(x1, y1, x2, y2) {
  x1 = Math.min(1, Math.max(0, x1));
  x2 = Math.min(1, Math.max(0, x2));
  const ax = 1 + 3 * x1 - 3 * x2,
    bx = 3 * x2 - 6 * x1,
    cx = 3 * x1,
    ay = 1 + 3 * y1 - 3 * y2,
    by = 3 * y2 - 6 * y1,
    cy = 3 * y1;
  return u => {
    if (u <= 0) return 0;
    if (u >= 1) return 1;
    // Where along the curve is it this far through? Found by closing in on it.
    let lo = 0,
      hi = 1,
      t = u;
    for (let k = 0; k < 48; k++) {
      const off = ((ax * t + bx) * t + cx) * t - u;
      if (Math.abs(off) < 1e-11) break;
      if (off > 0) hi = t;
      else lo = t;
      const slope = (3 * ax * t + 2 * bx) * t + cx,
        next = slope > 1e-9 ? t - off / slope : -1;
      t = next > lo && next < hi ? next : (lo + hi) / 2;
    }
    return ((ay * t + by) * t + cy) * t;
  };
}
// AN EASE FROM FORCES: the going of a dot that is picked up by what carries it, and set down by a
// pull to its place. Craig, 29 November: "there's more of a force part of transitions ... A natural
// movement"; "the tweening kind of doesn't feel as natural as I would like." A curve drawn by hand
// (above) speeds up and slows down as its handles say. This one is what a body does:
//     PICKED UP    it is at rest, in a stream that goes at one speed. The stream drags it along:
//                  the slower it is than the stream, the harder. So it gathers speed quickly at first,
//                  then less and less, and then goes as the stream goes: AT ONE SPEED.
//     SET DOWN     the stream lets go, and a spring draws it to its place, damped just so much that
//                  it does not swing past (critically damped). So it comes in fast and is long in
//                  the last of its way: it settles.
// Both are the answers of their sums, written out: nothing is stepped through, so it is worked out
// from how far through its time a dot is and nothing else, as every ease.
//   lifts     how long it is in being picked up, as a share of its own time (0: it goes at once)
//   settles   how long it is in settling, as a share of its own time (0: it stops dead)
// (How quick the stream is, is not said: it is what brings the dot to its place in its time.)
const UP_TO_SPEED = 3, // by the end of its lifting it has all but a twentieth of the stream's speed
  SETTLED = 7, // by the end of its settling a thousandth of its way is left: and that is taken up
  SETTLES_MOST = 0.95,
  carriedEases = new Map();
function carried({ lifts = 0, settles = 0, ...more }) {
  for (const word in more) throw new Error('An ease from forces has nothing called ' + word);
  if (!(lifts >= 0 && lifts <= 1 && settles >= 0 && settles <= 1))
    throw new Error('An ease from forces says its lifting and settling as shares: from 0 to 1');
  const key = lifts + ' ' + settles;
  if (carriedEases.has(key)) return carriedEases.get(key);
  const held = Math.min(SETTLES_MOST, settles),
    // (when the stream lets go; how soon it is dragged up to speed; how hard the spring draws)
    lets = 1 - held,
    slow = lifts / UP_TO_SPEED,
    pull = held > 0 ? SETTLED / held : Infinity,
    // how far it has gone in the stream, and how fast, by a time: for a stream of speed 1
    gone = u => (slow > 0 ? u - slow * (1 - Math.exp(-u / slow)) : u),
    speed = u => (slow > 0 ? 1 - Math.exp(-u / slow) : 1),
    // THE STREAM LETS GO WHEN WHAT IS LEFT IS TWICE WHAT THE SPRING WOULD STOP IN (its speed, by
    // the spring's own time): there the spring neither pushes nor holds it back, and takes it on
    // with no jolt. That says how quick the stream is.
    left = pull < Infinity ? (2 * speed(lets)) / pull : 0,
    stream = 1 / (gone(lets) + left),
    [far, fast] = [stream * left, stream * speed(lets)],
    // (and from there, the damped spring's own answer)
    at = u => {
      if (u < lets || pull === Infinity) return stream * gone(u);
      const t = u - lets;
      return 1 - (far + (pull * far - fast) * t) * Math.exp(-pull * t);
    },
    whole = at(1),
    ease = u => (u <= 0 ? 0 : u >= 1 ? 1 : at(u) / whole);
  // (a hand on a knob says many of these, each once: only the last few are kept)
  if (carriedEases.size > 64) carriedEases.clear();
  carriedEases.set(key, ease);
  return ease;
}
// An ease may be said four ways: by a name, by its four numbers, by the forces that carry a dot
// ({ lifts, settles }: above), or as a function of its own.
function easeOf(ease) {
  if (typeof ease === 'function') return ease;
  if (typeof ease === 'string' && !EASES[ease]) throw new Error('There is no ease called ' + ease);
  if (ease && typeof ease === 'object' && !Array.isArray(ease)) return carried(ease);
  const four = typeof ease === 'string' ? EASES[ease] : ease;
  if (!Array.isArray(four) || four.length !== 4 || !four.every(Number.isFinite))
    throw new Error('An ease is a name, four numbers, its forces, or a function of its own');
  return bezier(four[0], four[1], four[2], four[3]);
}

export { EASES, easeOf };
