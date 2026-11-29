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

export { PAGE, EYE, TAU, fitOf };
