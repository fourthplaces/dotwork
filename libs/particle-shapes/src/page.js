/* ============================================================
   THE PAGE: the space every picture of the book is in

   A scene is 2.4 wide and 1.8 high, in its own measure, with its middle at nothing; and the page behind it is
   nearly black. Said once, here: whoever paints fits that to a canvas, and whoever counts dots for a screen goes by
   how large that fit is.
   ============================================================ */
const PAGE = { wide: 2.4, high: 1.8, colour: [11, 12, 15] };
// FROM HOW FAR OFF IT IS SEEN, where anything is seen from anywhere: a tilted entity is drawn out
// toward us and in away from us (painted.js), and a painter may make far dots smaller
// (painter.js). In the page's own measure.
const EYE = 4.2;
// How many of a canvas's own units one unit of the page is, so that the whole page fits.
const fitOf = (wide, high) => Math.min(wide / PAGE.wide, high / PAGE.high);

// A full turn. (The graphics card is told the same number in its own words: sheets.js, HEAD.)
const TAU = Math.PI * 2;

// THE SEA, SAID ONCE (the fork): its water is three trains of waves at once, of unlike length, each
// going at its own pace: so they fall in and out of step, and no rise is quite the last one. Each:
// how high, how quickly it comes (in rounds of the chief of them), and where it begins. What rides
// the water (standing.js, "rides") and the water itself (flows.js, "swell") are of this one sea.
const SEA = [
    { high: 1, quick: 1, begins: 0 },
    { high: 0.5, quick: 1.37, begins: 0.31 },
    { high: 0.35, quick: 0.73, begins: 0.77 }
  ],
  SEA_HIGHEST = SEA.reduce((sum, wave) => sum + wave.high, 0);

export { SEA, SEA_HIGHEST, PAGE, EYE, TAU, fitOf };
