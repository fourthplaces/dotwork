'use strict';
// WINDS: how one scene becomes the next, written as plain data.
//
// Craig, 21 November: "Wondering if these transitions, if there's actually a layer for the transitions that allows us to
// really customize and switch between them ... Maybe what we can do is create an abstraction. This feels like another
// layer to this, so that we don't throw any of these out and we can continue to play with them."
//
// A scene is written as layers (layers.js). A change of scene is written as a WIND. The two are separate: any wind can
// carry any scene into any other. A wind is data, with an id and a label, like everything else that is referred to;
// nothing in it is code. A page, or a story, names the wind for a change:
//
//     game.show(scene, windsFile.settings(WINDS.gust))
//
// WHAT A WIND DOES NOT DECIDE. The rules of a change are the engine's, and hold under every wind: who goes where; that a
// stroke keeps the heading it had; that it lies along its path; that it turns colour as it travels; that it fades toward
// the ground and comes back. A wind only says BY WHAT ROUTE the particles go, and IN WHAT ORDER they set out.
//
// WHAT A WIND SAYS:
//
//   id, label, why     as for anything: a name to refer to it by, a name to show, and a line on what it is like
//
//   lines              THE WIND'S LINES. A particle picks one near the middle of its journey, leans in to it, runs with
//                      it and leaves it for its place. One of:
//                        { lean, wave }              long lines across the canvas. "lean" is how far they are turned, in
//                                                    degrees (0 level, 90 upright); "wave" is how much they wander (0.16)
//                        { about, round }            rings about a point. "round" is how far round its ring a journey is
//                                                    carried, and which way (its sign)
//                        { eddies: [ {about, round}, ... ] }   rings about several points; each place has the nearest
//                        { one: true, wave }         one long line that everything joins
//   apart              how far apart the lines are (the scene is 2.4 wide)
//   chance             how far from the nearest line a particle's pick may fall, in lines (0: always the nearest)
//   hold               how closely a journey keeps to its line (0: straight to its place; 1: wholly along it)
//
//   order              WHO SETS OUT WHEN. Left out, all set out at once. Otherwise:
//                        { toward, over }            the change sweeps across the canvas the way "toward" points
//                                                    ([1, 0] left to right; [0, 1] top to bottom), taking "over" of a
//                                                    journey's time from the first to the last (0.37: a little over a
//                                                    third of it)
//                        { from, over }              it opens outward from a point, the nearest first
//                        and with either, or alone:  chance    up to this much more of a journey's time, by chance, for each
//                      (They were seconds, settled when a journey took six: 2.2 and 0.6, 2.3 and 0.8. A page that made its
//                       journeys quicker still waited as long. Craig, 22 November: "the transitions should be pretty quick".)
//
//   away               HOW PAINT GOES THAT NOBODY HAS A PLACE FOR: a thing that is not in the next scene, paint left over.
//                        { push, toward, seconds }   push: how hard each is pushed, by chance (0: not at all);
//                                                    toward: [across, down], how fast all of it is sent one way;
//                                                    seconds: how long it is in going (left out: as long as any
//                                                    paint takes to leave)
//                      or the name of one of the ways below (AWAYS). Left out: as the page has it.
//
//   seconds, fade      how long a journey takes, and how much of a particle is lost to sight on the way (0 to 1). Either
//                      may be left out: the page's own then stands.
// THE WINDS. Five, by Craig's choice on 21 November, out of twelve that were tried: "Let's stick with just a few
// animations: Ribbons, Rising, Swirl, Two eddies, One stroke." The seven set aside are written out in
// docs/particle-studio.md, to be put back by copying them here.
const WINDS_LIST = [
  { id: 'ribbons', label: 'Ribbons', why: 'the one Craig liked first: long lines that wander across',
    lines: { lean: 0, wave: 0.16 }, apart: 0.45, chance: 1, hold: 0.85 },
  { id: 'rising', label: 'Rising', why: 'the lines run up and down, like smoke; the bottom goes first',
    lines: { lean: 90, wave: 0.12 }, apart: 0.4, chance: 1, hold: 0.85, order: { toward: [0, -1], over: 0.37, chance: 0.1 } },
  { id: 'swirl', label: 'A swirl', why: 'rings about the middle, and each journey goes a little way round',
    lines: { about: [0, 0.05], round: 0.9 }, apart: 0.3, chance: 0.8, hold: 0.85 },
  { id: 'two_eddies', label: 'Two eddies', why: 'rings about two middles, turning opposite ways',
    lines: { eddies: [{ about: [-0.55, 0.1], round: 1 }, { about: [0.55, -0.05], round: -1 }] }, apart: 0.24, chance: 0.8, hold: 0.85 },
  { id: 'one_stroke', label: 'One stroke', why: 'everything joins one long line and leaves it again',
    lines: { one: true, wave: 0.34 }, apart: 0.45, chance: 0, hold: 0.8, order: { toward: [1, 0], over: 0.38, chance: 0.13 } },
];
const WINDS = Object.fromEntries(WINDS_LIST.map(w => [w.id, w]));
// THE WAYS OF GOING. Craig, 23 November, of the boat leaving the story: "When an entity dies, it kind of pops, and I'm
// wondering if we can play around with other kinds of transitions outward." Measured: 2,060 of her dots had no place in
// the next page; each was pushed by chance and was then up to four seconds in going, when everything that had
// somewhere to go was out of sight in six tenths of one. "dust" is that, as it was. The rest are to try.
const AWAYS = {
  dust: { push: 0.27, seconds: 2.5 },                          // as it was: each its own way, slowly ("kinda like dust")
  fade: { push: 0 },                                           // it goes out where it is, as any paint leaves: by the same clock as paint that is to be used again
  rise: { push: 0.06, toward: [0, -0.4], seconds: 1.1 },       // up, like smoke
  fall: { push: 0.06, toward: [0, 0.45], seconds: 1.1 },       // down, like sand
  scatter: { push: 0.9, seconds: 0.6 },                        // thrown wide, and gone quickly
};

const windsFile = (() => {
  const REACH = 1.5;      // about how far the canvas reaches from its middle to a corner: for spreading an order over it
  // THE LINES, as the engine wants them: which way they are counted across (so a particle can pick one near it), and the
  // point of a given line near a given place.
  function lines(wind) {
    const l = wind.lines || {}, apart = wind.apart ?? 0.45;
    const rings = ({ about: [cx, cy], round = 1 }) => ({ across: (x, y) => Math.hypot(x - cx, y - cy),
      onto(k, x, y, f) { const r = Math.max(0.05, k * apart + 0.04 * Math.sin(3 * Math.atan2(y - cy, x - cx) + k)), a = Math.atan2(y - cy, x - cx) + round * Math.sin(Math.PI * f); return [cx + Math.cos(a) * r, cy + Math.sin(a) * r]; } });
    if (l.eddies) { const each = l.eddies.map(rings), near = (x, y) => { let best = 0, least = Infinity; l.eddies.forEach((e, n) => { const d = Math.hypot(x - e.about[0], y - e.about[1]); if (d < least) { least = d; best = n; } }); return each[best]; };
      return { across: (x, y) => near(x, y).across(x, y), onto: (k, x, y, f) => near(x, y).onto(k, x, y, f) }; }
    if (l.about) return rings(l);
    const wave = l.wave ?? 0.16;
    if (l.one) return { across: () => 0, onto: (k, x) => [x, wave * Math.sin(2.3 * x + 0.5) + wave * 0.15 * Math.sin(7 * x)] };
    const turn = (l.lean || 0) * Math.PI / 180, c = Math.cos(turn), s = Math.sin(turn);
    return { across: (x, y) => -x * s + y * c,
      onto(k, x, y) { const along = x * c + y * s, over = k * apart + wave * Math.sin(1.7 * along + 2.1 * k) + wave * 0.45 * Math.sin(4.1 * along + k); return [along * c - over * s, along * s + over * c]; } };
  }
  // THE ORDER, as the engine wants it: how long a particle at a place waits before it sets out, as a share of a journey's time. (Nothing, if all go at once.)
  function order(wind) {
    const o = wind.order; if (!o) return null;
    const over = o.over || 0, more = o.chance || 0;
    if (o.toward) { const d = Math.hypot(o.toward[0], o.toward[1]) || 1, ux = o.toward[0] / d, uy = o.toward[1] / d;
      return (x, y, tx, ty, r) => Math.max(0, Math.min(1, ((x * ux + y * uy) / REACH + 1) / 2)) * over + r * more; }
    if (o.from) return (x, y, tx, ty, r) => Math.min(1, Math.hypot(x - o.from[0], y - o.from[1]) / REACH) * over + r * more;
    return (x, y, tx, ty, r) => r * more;
  }
  // WHAT TO GIVE THE ENGINE WITH A CHANGE OF SCENE, for it to be made by this wind: game.show(scene, windsFile.settings(wind)).
  // ("defaults" is what the page itself wants where the wind does not say: its seconds and its fade.)
  function settings(wind, defaults = {}) {
    const out = { pathWind: lines(wind), pathWait: order(wind), pathApart: wind.apart ?? 0.45, pathChance: wind.chance ?? 1, pathHold: wind.hold ?? 0.85 };
    const seconds = wind.seconds ?? defaults.seconds, fade = wind.fade ?? defaults.fade, way = wind.away ?? defaults.away;
    if (way !== undefined) { const away = typeof way === 'string' ? AWAYS[way] : way; if (!away) throw new Error('There is no way of going called ' + way);
      out.drift = away.push ?? 0; out.driftX = away.toward ? away.toward[0] : 0; out.driftY = away.toward ? away.toward[1] : 0; out.fadeSeconds = away.seconds > 0 ? away.seconds : 0; }
    if (seconds !== undefined) out.path = seconds; if (fade !== undefined) out.pathFade = fade;
    return out;
  }
  return { settings, lines, order, aways: AWAYS };
})();
if (typeof module !== 'undefined') module.exports = { WINDS, WINDS_LIST, AWAYS, windsFile };
