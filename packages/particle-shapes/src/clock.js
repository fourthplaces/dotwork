/* ============================================================
   WHAT A TICK IS

   The engine counts in ticks and knows nothing of a clock: every layer is asked about a tick and answers from it.
   A TICK IS ONE PICTURE OF THE SCREEN IT IS SHOWN ON. So how many ticks make a second is that screen's rate, and
   whoever shows the book says it once. SECONDS ARE MADE TICKS BY ONE SUM, here ("ticksIn"): a page turn's times
   (turn.js), how long a stroke is (show.js), and each dot's brush (picture.js; and the graphics card's,
   card-scene.js). What is said is in seconds; from a picture down it is whole ticks.

   THE PICTURE KEEPS TIME WITH THE WORLD (docs/particle-ledger.md, 2.9). When a screen cannot draw every tick, the
   ticks it did not draw are passed over: so a window of five seconds takes five seconds on any device. What is drawn
   is still only what its tick says.

   Both are plain sums, here. Asking the screen when it drew is the page's.
   ============================================================ */
// SO MANY SECONDS, IN TICKS: a whole number of them, and never fewer than reach that far (a very
// short time is not rounded away). A sum that comes a hair over a whole number is that number: a
// tenth of a second at 120 ticks is 12, though the machine keeps a tenth a little long. ("rate":
// ticks a second. A hair: a ten-thousandth of a tick. And none is none, not less than none.)
const HAIR = 1e-4,
  ticksIn = (seconds, rate) => Math.ceil(seconds * rate - HAIR) + 0;
// HOW LONG A STREAK IS WHEN NOBODY SAYS, in seconds: the brush of paint that is its own (held.js),
// and the stroke of paint that travels (show.js). (A tenth of a second: the 12 ticks Craig judged,
// on his screen of 120.)
const STREAK = 0.1;
// The rates screens usually have, in pictures a second.
const RATES = [30, 48, 60, 72, 75, 90, 100, 120, 144, 165, 240];

// A SCREEN'S RATE, from the times (in thousandths of a second) at which it drew some pictures one
// after another: the usual rate nearest to how often it drew. The first few are left out (a page
// just opened draws late), and the middle gap is taken, so one late picture changes nothing.
function rateFrom(times) {
  const gaps = times
      .slice(4)
      .map((time, k) => time - times[k + 3])
      .sort((a, b) => a - b),
    drew = 1000 / gaps[gaps.length >> 1];
  return RATES.reduce((near, rate) => (Math.abs(drew - rate) < Math.abs(drew - near) ? rate : near));
}
// HOW MANY TICKS ARE DUE since the last picture, so many thousandths of a second ago: one at
// least, and eight at most (a screen that stops for a while does not leap on by all it missed).
const ticksDue = (rate, since) => Math.max(1, Math.min(8, Math.round((since * rate) / 1000)));

export { STREAK, ticksIn, rateFrom, ticksDue };
