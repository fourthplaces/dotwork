/* ============================================================
   A CANVAS, for whoever draws on one

   The engine's layers know nothing of a screen. The two files that draw (painter.js, ways.js) do, and this is the one
   thing they share about it.
   ============================================================ */
import { fitOf } from './page.js';

// A CANVAS, MADE THE SIZE OF ITS PLACE ON THE SCREEN (in the screen's own dots). It gives that size,
// how many of the screen's dots make one of the page's ("dpr"), and the fit ("unit").
const sizedTo = canvas => {
  const dpr = globalThis.devicePixelRatio || 1,
    hasClient = typeof canvas.clientWidth === 'number' && canvas.clientWidth > 0,
    w = hasClient ? Math.round(canvas.clientWidth * dpr) : canvas.width,
    h = hasClient ? Math.round(canvas.clientHeight * dpr) : canvas.height;
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  return { dpr, w, h, unit: fitOf(w, h) };
};

export { sizedTo };
