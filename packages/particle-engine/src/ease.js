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
// An ease may be said three ways: by a name, by its four numbers, or as a function of its own.
function easeOf(ease) {
  if (typeof ease === 'function') return ease;
  if (typeof ease === 'string' && !EASES[ease]) throw new Error('There is no ease called ' + ease);
  const four = typeof ease === 'string' ? EASES[ease] : ease;
  if (!Array.isArray(four) || four.length !== 4 || !four.every(Number.isFinite))
    throw new Error('An ease is a name, four numbers, or a function of its own');
  return bezier(four[0], four[1], four[2], four[3]);
}

export { EASES, easeOf };
