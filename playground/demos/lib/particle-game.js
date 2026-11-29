// @dotwork/particle-game 0.1.0. BUILT by packages/particle-game/build.mjs: do not edit; edit the sources and build again.
'use strict';
const particleGame = (() => {
// ---------------------------------------------------------------- game.js
const { createGame, NUMBERS, journey } = (() => {
/* ============================================================
   THE GAME

   This file is the rules, and only the rules. It draws nothing
   and knows nothing of any particular shape. It is written from
   "The rules of the game" in docs/engine.md, part by part, and
   each part is marked where it is carried out.

     1. Particles     what there is
     2. Shapes        where things gather
     3. Attraction    what moves things
     4. Death         what ends things
     5. The ether     what keeps the books
     6. Arrows        where things run
     7. Density       how present a thing is
     8. Swing         how a thing moves itself
     9. Entities      what carries on

   Every number the rules leave open is in NUMBERS, below, with
   what it does. Nothing else in this file is a setting.
   ============================================================ */

const NUMBERS = {
  // 2. Shapes
  reach: 0.05,        // how near its settling spot a particle must be to count as arrived

  // 3. Attraction
  start: 3,           // how strongly a particle is drawn the moment it picks a well
  grow: 1.2,          // how much stronger for each second it has been heading there
  most: 45,           // attraction stops growing here
  damping: 0.9,       // 1 would settle with no overshoot at all
  wander: 0.014,      // how far a settled particle roams from its spot, at full density
  path: 0,            // A TRIAL (21 November): seconds a particle takes to travel to a far place. 0: it is simply drawn there, as the rule has it.
                      // If set, the spot that draws it sets out from where the particle is and goes to its place along a curve,
                      // slowly out and slowly in, and the particle follows it, as a particle follows a point an arrow carries.
                      // The curves are THE WIND'S: a few long lines that wander across the canvas. A journey leans in to the line
                      // nearest its middle, runs with it, and leaves it for its place. So journeys near one another run as one stroke.
  pathOver: 0.12,     // ... how far its place must be for that; nearer, it is simply drawn
  pathApart: 0.45,    // ... how far apart the wind's lines are
  pathChance: 1,      // ... how far from the nearest line its pick may fall, in lines (0: always the nearest)
  pathWind: null,     // ... a page may give the wind another shape: { across(x, y): which way the lines are counted,
                      //     onto(k, x, y, f): the point of line k near (x, y), f being how far along the journey (0 to 1) }
  pathWait: null,     // ... and may say how long one waits before setting out, as a share of the journey's time: (x, y, toX, toY, chance) => share
  pathAhead: 8,       // ... how much farther a place straight behind a moving particle counts than one straight ahead, when it picks (0: no difference)
  pathFastest: 1.1,   // ... the fastest a particle goes on a journey, in units a second (the scene is 2.4 wide)
  pathHold: 0.85,     // ... how closely a journey keeps to its line (0: straight to its place; 1: wholly along it)
  moment: 0.35,       // seconds: how long a thing about a particle takes to change that must not change at a stroke: becoming paint in transit and ceasing to be, and what it is painted behind
  pathLeaves: 0.3,    // seconds paint takes to go out of sight when it leaves the place it was: to be used again, or for good
  comes: 0.33,        // seconds a particle takes to come up into sight once it is in its place
  settles: 0.6,       // seconds after which new paint counts as in its place, if it has not come near enough sooner (see "reach")
  pathFade: 0.85,     // ... how much of it is lost to sight on its journey (0: none). It dims as it leaves and comes back as it nears.
  wanderPace: 1,      // how quickly it roams: at 1, a slow turn every ten seconds or so

  // 3. Lean
  shift: 1.2,         // seconds a particle takes to turn from one colour to another

  // 4. Death
  loosen: 0.05,       // the small push a particle gets when its shape dies and it comes loose
  drift: 0.27,        // how fast paint drifts apart when nobody has a place for it and the ether takes it back (see "unneeded")
  driftX: 0,          // ... and how fast all of it is sent one way as well, across
  driftY: 0,          // ... and down (less than nothing: up)
  freeDrag: 1.2,      // how quickly something nothing is drawing comes to rest

  // 5. The ether
  nearby: 0.3,        // how close to a well the ether puts a particle for it
  sight: 0,           // how far from its place ANY travelling particle may be and still be seen in full.
                      // Twice as far, and it is not seen at all. 0: only one from the ether is seen as it nears; the rest at any distance.
  giveShare: 0.15,    // of the wells still waiting, the share it supplies at each look
  fadeSeconds: 2.5,   // how long paint with nowhere to go is in going, each particle at its own pace (nothing: as long as any paint takes to leave, "pathLeaves")
  pickAtOnce: Infinity,      // how many free particles may pick a place in one step (see look). Left so, all of them: the rule as written.
  lookEvery: 3,       // the books are done once in this many steps

  // 7. Density
  settle: 0.0168,     // at full density, how far from its well a particle settles (0.042 until the people did not read)
  follow: 0.2,        // how much of a swinging point's own motion its particle shares: 1 keeps up exactly, 0 trails behind and drifts
  takes: 0.042,       // at full density, how far round its points a shape counts as taking up room
  // Each of these is one curve over every density, below 1 and above it.
  spread: d => d < 1 ? 1 + 4.7 * (1 - d) ** 2 : 1 / d,      // the less dense, the farther out; the denser, the closer in
  pull: d => Math.min(1, 0.25 + 0.75 * d),                  // the less dense, the less strongly drawn
  faint: d => Math.min(1, 0.45 + 0.55 * d),                 // the less dense, the fainter
  perSpace: 16800,    // particles to one unit of space at full density
  room: 0.1,          // the size of the cells space is counted in
  probe: 3000,        // how many trial points are used to measure the space a shape takes
  budget: 30000,      // the most points a scene may have; past this, every shape is thinned alike
  spare: 20000,       // room for particles beyond that: those still fading beside the ones that have taken their places. (If it runs out, a place waits to be supplied.)
};

/* ============================================================
   THE JOURNEY between two scenes, as a pure function.

   Craig, 21 November: "I suspect that there's something really, really, really simple here that runs through almost
   something like a pure function."

   Nothing here keeps anything, and nothing here knows the engine. Given the same things it gives the same answer.

     journey.route    ONCE, as a particle leaves. From where it is, the way it was going, where its place is and the
                      wind, it writes the whole route as 14 numbers. This is the memory: it is never worked out again.
     journey.along    how far along the route it is (0 to 1), from how much of its time has gone (0 to 1)
     journey.at       where on the route that is
     (How much of it is seen on its way is not the journey's to say: being seen is one thing, the game's. See "seenToward".)

   So at any moment:   where = at(route, along(time gone / time in all))

   WHAT IS NOT HERE, and is the engine's: who goes where; the clock; the one draw by chance (which of the wind's lines);
   and a place that is itself moving, which "at" is simply told afresh each time.

   THE ROUTE is one smooth line past ten points. Before the wind draws its four aside, they are set EVENLY along the
   straight way, a seventh of it apart each.
     (They were not even at first. Then its speed along the line rose and fell with the spacing: it braked and surged
      for no cause. Craig: "it's just absolutely glitching ... I sense something deeper.")
     (It does NOT go along the line at an even speed, and an earlier note here said it did. Once the wind has drawn
      four of the points aside they are no longer evenly apart, and its speed follows their spacing. Astra, reviewing.)
     the start: where it is. If it is moving, the point before and the point after are a step behind and a step ahead of
                it, the way it is going: so it leaves the way it was going. If not, all three are where it is.
     the wind:  four points, two to five sevenths of the straight way to its place, each drawn toward the wind's line;
                and never back, measured along the way the particle was going.
     the end:   its place, three times over: so it comes to rest there. (See "at": at rest beside a place that moves.)
   How fast it sets out is what it has (as a share of the journey's even pace). One going faster than twice that pace
   simply takes less time over the journey.

   IN DEPTH it goes the same way: ten points, evenly from the depth it is at to the depth of its place, the first three
   and the last three as above. So it sets out in depth as it was going, and comes to rest at its place's depth.
     (In depth it went at one even speed from first to last, and so began and ended at a stroke. Astra, reviewing,
      22 November.)

   The 15 numbers of a route, from "q" in R:  0-2 where it set out;  3-10 the wind's four points;  11-12 a step the way
   it was going (before it leaves: the way it was going, as the engine put it there);  13 its pace as it sets out;
   14 that step, in depth.
   ============================================================ */
const journey = (() => {
  // a speed that counts as moving; how many numbers a route is; the most the wind draws a point aside, as a share of the whole way
  const BRISK = 0.03, ROOM = 15, ASIDE = 0.4;
  // HOW LONG it takes: the page's seconds, a little more or less for each particle ("own", 0 to 1), and less for a short way.
  const seconds = (base, own, far) => base * (0.8 + 0.4 * own) * Math.max(0.35, Math.min(1, far / 0.8));
  // THE ROUTE. (x, y, z) where it is; (hx, hy, hz) the way it was going; "speed" how fast it goes now, across the page; (tx, ty) its place;
  // "wind" the wind's lines; "apart" how far apart they are; "hold" how closely it keeps
  // to its line; "draw" which line, by chance, counted from the nearest; "takes" the seconds it has.
  // It gives back the seconds it will take.
  function route(R, q, x, y, z, hx, hy, hz, speed, tx, ty, wind, apart, hold, draw, takes) {
    const step = Math.max(0.005, Math.hypot(tx - x, ty - y) / 7), k = Math.round(wind.across((x + tx) / 2, (y + ty) / 2) / apart + draw);
    R[q] = x; R[q + 1] = y; R[q + 2] = z;
    for (let n = 0; n < 4; n++) { const f = (n + 2) / 7, sx = x + (tx - x) * f, sy = y + (ty - y) * f, pull = hold * (n === 0 || n === 3 ? 0.6 : 1), on = wind.onto(k, sx, sy, f);
      // (A short hop used to be drawn to a line far off and back, several times its own length, in the short time a short hop has: it whipped.)
      let ax = (on[0] - sx) * pull, ay = (on[1] - sy) * pull; const aside = Math.hypot(ax, ay), most = step * 7 * ASIDE; if (aside > most) { ax *= most / aside; ay *= most / aside; }
      R[q + 3 + n * 2] = sx + ax; R[q + 4 + n * 2] = sy + ay; }
    const was = Math.hypot(hx, hy); let m0 = 1;
    if (was > BRISK) { const ux = hx / was, uy = hy / was, end = (tx - x) * ux + (ty - y) * uy;
      if (end > step) { let last = step; for (let n = 0; n < 4; n++) { const o = q + 3 + n * 2, on = (R[o] - x) * ux + (R[o + 1] - y) * uy, want = Math.max(Math.min(end, last + (end - step) * 0.12), Math.min(end, on));
          R[o] += (want - on) * ux; R[o + 1] += (want - on) * uy; last = want; } }
      R[q + 11] = ux * step; R[q + 12] = uy * step; R[q + 14] = hz / was * step;
      m0 = speed * takes / (7 * step); if (m0 > 2) { takes = Math.fround(takes * (2 / m0)); m0 = 2; }
    } else { R[q + 11] = 0; R[q + 12] = 0; R[q + 14] = 0; }
    R[q + 13] = m0;
    return takes;
  }
  // HOW FAR ALONG (0 to 1), when "u" of its time has gone (0 to 1): slowly out and slowly in, unless it began moving (m0).
  const along = (u, m0) => { const u2 = u * u, u3 = u2 * u; return Math.max(0, Math.min(1, (u3 - 2 * u2 + u) * m0 + 3 * u2 - 2 * u3 + (u3 - u2))); };
  // One of a route's ten points, along one axis (q for x; one more, for y). "end" is its place: the last three are all there.
  const point = (R, q, n, end) => n <= 2 ? R[q] + (n - 1) * R[q + 11] : n >= 7 ? end : R[q + 3 + (n - 3) * 2];
  // WHERE IT IS, "e" of the way along: written into "out" (x, y, z). Its place is told afresh (tx, ty, tz), since it may
  // be moving: the end of the route is wherever its place now is.
  // IT ARRIVES AT REST BESIDE ITS PLACE. The route's last three points are all its place, so along the route it comes to
  // a stop there; and since the route's end moves as its place moves, coming to a stop there IS going as its place goes.
  //   (For most of 21 November the route also ended with a step the way its place was going, "so that it arrives going
  //    that way". That counted the place's motion twice: once in the end of the route moving, and again in that step.
  //    Toward a place going at 0.2 a particle arrived at 0.4. First the step had a fixed length, and when a swaying
  //    thing turned about it flipped: the boat's sail, where "the colors move past, jerk really quickly, and then they
  //    go back". Then it was sized by the place's speed, with two numbers settled by trying. Astra, reviewing, showed
  //    it should not be there at all.)
  function at(R, q, e, tx, ty, tz, out) {
    const s = Math.min(6.9999, e * 7), i = Math.floor(s), t = s - i, t2 = t * t, t3 = t2 * t;
    const b0 = (1 - 3 * t + 3 * t2 - t3) / 6, b1 = (4 - 6 * t2 + 3 * t3) / 6, b2 = (1 + 3 * t + 3 * t2 - 3 * t3) / 6, b3 = t3 / 6;
    out[0] = b0 * point(R, q, i, tx) + b1 * point(R, q, i + 1, tx) + b2 * point(R, q, i + 2, tx) + b3 * point(R, q, i + 3, tx);
    out[1] = b0 * point(R, q + 1, i, ty) + b1 * point(R, q + 1, i + 1, ty) + b2 * point(R, q + 1, i + 2, ty) + b3 * point(R, q + 1, i + 3, ty);
    const z = R[q + 2], deep = n => n <= 2 ? z + (n - 1) * R[q + 14] : n >= 7 ? tz : z + (tz - z) * (n - 1) / 7;
    out[2] = b0 * deep(i) + b1 * deep(i + 1) + b2 * deep(i + 2) + b3 * deep(i + 3);
    return out;
  }
  // HOW MUCH OF IT IS SEEN there (1: all of it). It dims and comes back with no corner in it, and BEGINS GENTLY: it used
  // to lose most of its light in the first tenth of its journey, which was a jerk at every change.
  return { route, along, at, seconds, ROOM, BRISK };
})();

function createGame(universe, changes) {
  const N = Object.assign({}, NUMBERS, changes);

  // ---------------------------------------------------------------
  // 1. PARTICLES: what there is.
  //    A particle is a dot with a colour. The universe is the palette:
  //    the colours a scene may ask for, each with a name.
  // ---------------------------------------------------------------
  const kinds = Object.keys(universe).map(name => {
    if (!universe[name].color) throw new Error('The particle ' + name + ' has no colour');
    return { name, color: universe[name].color };
  });
  const kindIndex = new Map(kinds.map((k, i) => [k.name, i]));
  const kindCalled = name => {
    const i = kindIndex.get(name);
    if (i === undefined) throw new Error('The universe has no particle called ' + name);
    return i;
  };

  // ---------------------------------------------------------------
  // THE STATE: everything the game remembers, in one place.
  //
  // Craig, 21 November: "this whole thing should be pretty much functional ... There should be like global state, no
  // hidden state within functions, that kind of thing."
  //
  // "S" is all of it. Nothing below keeps anything anywhere else from one step to the next: "show" and "step" are the
  // only things that change it, and everything else only reads it. So the same state, shown the same scene and stepped
  // by the same amounts, always gives the same state. A page may look at it (game.state).
  //
  //   S.time, S.swung, S.tick      the clock; the swings' own clock; how many steps there have been
  //   S.seed                       where the one source of chance has got to
  //   S.particles                  every particle: one row of numbers for each thing known of it (below)
  //   S.places                     every place (well) of the scene now showing: the same, for places
  //   S.shapes, S.count            the scene's shapes as measured, and how many places they have between them
  //   S.wind                       what the change of scene now going on was asked to be made by (see winds.js)
  //   S.pastAt, S.pastWhen         where every particle has lately been: which of its past places is the newest, and when each was
  //   S.stale, S.picking, S.kept   whether the books need doing; how far a round of picking has got; how many stayed at the last change
  //   S.nextFree                   where the ether next looks for room
  //
  // What is NOT state, and is not in it: what was asked for (the settings N, and the dials a page turns); and what is
  // worked out afresh whenever it is wanted (the lists of open places in "look", "nearestWas", SPOT).
  // ---------------------------------------------------------------
  const CAP = N.budget + N.spare, PAST_STEPS = 20;
  const S = {
    time: 0, swung: 0, tick: 0, steps: 0, share: 1, seed: 12345, stale: true, picking: 0, kept: 0, stood: 0, nextFree: 0,
    // WHERE EACH ENTITY IS (see ENTITIES, below): by its name, its frame. x, y, z and size: where it is now. fx.. and
    // tx..: where it set out from and where it is going; began and takes: when it set out, by the game's clock, and how
    // lens: how far off it is seen from, if its frame is in the picture and not in space (see "where").
    // long the move takes; vx..: how fast it was going when it set out; rise: how high its arc is. scale (with fscale, vscale, tscale): what share of its own size it is shown at. And paces and turns: for each thing in it that swings, its pace,
    // and how many times it has swung so far. Plain numbers, and nothing about an entity is kept anywhere else.
    entities: {},
    shapes: [], count: 0, wind: null,
    // WHAT FOLLOWS THE SCENE NOW SHOWING, if it says (see "show"): the scene, and when by the game's clock it is to be shown.
    follows: null, followsAt: 0,
    pastAt: 0, pastWhen: new Float64Array(PAST_STEPS).fill(-9),      // which of a particle's past places is the newest; and when each was (see PAST)
    // The particles. A particle is there while SHOWN is above nothing.
    particles: {
      X: new Float32Array(CAP), Y: new Float32Array(CAP), Z: new Float32Array(CAP),
      VX: new Float32Array(CAP), VY: new Float32Array(CAP), VZ: new Float32Array(CAP),
      AX: new Float32Array(CAP), AY: new Float32Array(CAP), AZ: new Float32Array(CAP),      // the pull on it: how its velocity is changing (evened out a little). For the drawing.
      KIND: new Uint16Array(CAP),               // its colour now
      SHOWN: new Float32Array(CAP),             // 0 = not there; 1 = there. Between, the ether is taking it back and it is fading
      WELL: new Int32Array(CAP).fill(-1),       // the place (well) it picked, or -1
      TIME: new Float32Array(CAP),              // how long it has been heading for that well
      ARRIVED: new Uint8Array(CAP),
      FROM_ETHER: new Uint8Array(CAP),          // came out of the ether and has not yet arrived
      SPENT: new Uint8Array(CAP),               // let go at the head of an arrow
      GOING: new Uint8Array(CAP),               // the ether is taking it back
      PACE: new Float32Array(CAP),              // its own pace of fading
      FAINT: new Float32Array(CAP).fill(1),     // how faint its shape makes it (7)
      // WHAT IS PAINTED BEHIND WHAT IS ITS OWN NUMBER. "BACK": how much farther back a dot is painted than it is. A shape may
      // say it for a point (the fourth thing "at" gives), and its dot comes to it over a moment. A drawing paints in the
      // order of how deep a dot is and this together; where it is, how big and how dark go by how deep it is alone.
      BACK: new Float32Array(CAP),
      TRAVELS: new Float32Array(CAP),           // how much it is paint in transit just now (0 to 1): it comes to that over a moment as it sets out, and leaves it over a moment as it arrives. For the drawing: see "moveParticles".
      JOINS: new Uint8Array(CAP),               // it has come into its entity in the step now going on, and joins when that step is done (see "joins"). Nothing, between steps.
      SCALE: new Float32Array(CAP).fill(1),     // what share of its own size its entity is shown at (9): its dab is drawn that share of the size. Let go, it keeps what it had.
      SEEN: new Float32Array(CAP).fill(1),      // how much of it is seen while it is on its way (5): 0 not at all, 1 in full
      // (path) a journey: its route (see "journey", above); whether it has left; where its place is, evened out; seconds gone; seconds in all (0: no journey)
      FROM: new Float32Array(CAP * journey.ROOM), LEFT: new Uint8Array(CAP), AIM: new Float32Array(CAP * 2), GONE: new Float32Array(CAP), LONG: new Float32Array(CAP),
      ROAM: new Float32Array(CAP),              // how fast it is moving about its own place, apart from that place's motion (units a second, smoothed); 1 if it has no place. For the drawing.
      WAITS: new Uint8Array(CAP),               // it was let go by a change of scene and is waiting its turn to pick a new place
      RUNS: new Uint8Array(CAP),                // whether it is moving on its own (along an arrow, on a journey, or free), and not only carried by its shape. For the drawing.
      WAS: new Uint16Array(CAP),                // the colour it is turning from
      TURN: new Float32Array(CAP),              // ... and how much of that is left (1 to 0)
      // WHERE IT HAS BEEN: its place (x, y, z) after each of the last PAST_STEPS steps, kept in a ring; S.pastAt is the newest.
      // A stroke is drawn back along these (see draw.js). It is a fact about the particle, so it is here and not in a drawing:
      // each drawing used to keep its own, and wiped a particle's whenever it went a picture undrawn. A stroke that faded
      // out of sight on its journey came back as a dot: thousands at every change (counted, 21 November).
      PAST: new Float32Array(CAP * PAST_STEPS * 3),
    },
    // The places (wells): the points of the shapes now showing. Made anew at every change of scene, in "show".
    //   WX, WY, WZ where each is; WVX, WVY, WVZ how it is moving; WKIND the colour it asks for; WSHAPE which shape it is of;
    //   WU how far along its arrow; WEND how far along it starts again (see ARROWS); WOFF where round it a particle settles; WSEED what its shape's "spot" gave for it;
    //   PICKW which particle picked it, or -1
    //   WBACK how much farther back it is PAINTED than it is (see BACK)
    places: { WX: null, WY: null, WZ: null, WBACK: null, WVX: null, WVY: null, WVZ: null, WKIND: null, WSHAPE: null, WU: null, WEND: null, WOFF: null, WSEED: null, PICKW: null, WSTRETCH: null, WROAM: null },
  };
  // (Names for the rows, so the rules below read as they are written in engine.md. They are the state's own rows, not
  //  copies. The particles' never change. The places' are made anew at each change of scene, and "hold" takes them up again.)
  const { X, Y, Z, VX, VY, VZ, AX, AY, AZ, KIND, SHOWN, WELL, TIME, ARRIVED, FROM_ETHER, SPENT, GOING, PACE, FAINT, BACK, TRAVELS, JOINS, SCALE, SEEN, FROM, LEFT, AIM, GONE, LONG, ROAM, WAITS, RUNS, WAS, TURN, PAST } = S.particles;
  let WX, WY, WZ, WBACK, WVX, WVY, WVZ, WKIND, WSHAPE, WU, WEND, WOFF, WSEED, PICKW, WSTRETCH, WROAM;
  const hold = () => { ({ WX, WY, WZ, WBACK, WVX, WVY, WVZ, WKIND, WSHAPE, WU, WEND, WOFF, WSEED, PICKW, WSTRETCH, WROAM } = S.places); };

  // WHAT IS ASKED FOR, which is not state. The dials a page turns:
  let pace = 1, strength = 1, growth = 1, thickness = 1, wandering = 1, closeness = 1, amount = 1, swinging = 1;
  // (When the game shows a scene by itself, it does so through this: whoever keeps the time may give it something that
  //  times the work. It is no part of what the game remembers. See THE CLOCK in stage.js.)
  let showing = work => work();
  // ... and the settings as they stand for the change of scene now going on: the page's own (N), with what the change's
  // wind says laid over them. (A wind used to be written into the page's settings, and stayed there.)
  let E = N;

  // What is worked out afresh whenever it is wanted, and remembers nothing:
  let open = [], grid = [];                  // the places still waiting, by kind, and where they are (made anew by "look")
  let any = [], gridAny = new Map(), POS = null, POSANY = null;      // the same, of every colour together; and each one's place in its lists
  const SPOT = new Float64Array(3);          // where journey.at puts its answer

  const random = () => { S.seed |= 0; S.seed = S.seed + 0x6D2B79F5 | 0; let t = Math.imul(S.seed ^ S.seed >>> 15, 1 | S.seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
  const seedFrom = id => { let h = 2166136261; for (const ch of String(id)) h = Math.imul(h ^ ch.charCodeAt(0), 16777619); return h >>> 0; };
  const randomIn = shape => { let s = shape.seedOf >>> 0; return () => { s |= 0; s = s + 0x6D2B79F5 | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; }; };

  function appear(kind, x, y, z, shown, seen = 1) {
    // (NO ROOM, NO PARTICLE: it says so with -1. It used to go on and take the place of one that was there, without
    //  letting go of that one's place: two places then held the same particle. Astra, reviewing, 21 November.)
    let looked = 0; while (looked < CAP && SHOWN[S.nextFree] > 0) { S.nextFree = (S.nextFree + 1) % CAP; looked++; }
    if (looked >= CAP) return -1;
    const p = S.nextFree;
    X[p] = x; Y[p] = y; Z[p] = z; VX[p] = VY[p] = VZ[p] = 0;
    KIND[p] = kind; SHOWN[p] = shown; WELL[p] = -1; TIME[p] = 0; SEEN[p] = seen;
    ARRIVED[p] = FROM_ETHER[p] = SPENT[p] = GOING[p] = 0;
    TURN[p] = 0; FAINT[p] = 1; SCALE[p] = 1; TRAVELS[p] = 0; BACK[p] = 0; PACE[p] = 0.4 + 1.4 * random();
    for (let k = 0, o = p * PAST_STEPS * 3; k < PAST_STEPS; k++, o += 3) { PAST[o] = x; PAST[o + 1] = y; PAST[o + 2] = z; }      // new here: it has been nowhere else
    return p;
  }
  // ASKED ANOTHER COLOUR, A PARTICLE TURNS TO IT FROM THE COLOUR IT IS SHOWING. One that is turning is drawn as some of
  // the colour it was and some of the one it is becoming (TURN: 1 just begun, 0 done). Asked a third while still turning:
  //   - if that is the colour it was turning FROM, it turns round where it is, and shows exactly what it showed;
  //   - if not, it starts from whichever of the two it is nearer to showing: the one it was becoming, if more than half
  //     turned; the one it was, if less.
  //   (It kept the colour it had BEGUN from, and began again from that. A turn takes 1.2 seconds and a boat coming round
  //    is another picture every second: most of her dots were asked a third colour while all but turned to the second,
  //    and were the first again in one picture. Craig, 22 November: "somewhere as it's moving from the first frame to the
  //    second, it flashes." Claude measured only that pictures were held still, and took that for all of it. Astra,
  //    reviewing, found this: 6,013 dots at the boat's second picture and 6,511 at her third.)
  const turnTo = (p, kind) => { if (kind === KIND[p]) return;
    if (TURN[p] > 0 && kind === WAS[p]) { WAS[p] = KIND[p]; KIND[p] = kind; TURN[p] = 1 - TURN[p]; return; }
    if (!(TURN[p] > 0.5)) WAS[p] = KIND[p];
    TURN[p] = 1; KIND[p] = kind; };
  // BEING SEEN IS ONE VALUE, GIVEN SOMEWHERE TO GO ("SEEN", 0 to 1), and this is the one way it gets there.
  // A MOVE HAS TWO ENDS, AND EITHER MAY BE NOTHING. Craig, 23 November: "One condition is moving one particle to another
  // point. Another condition is moving a particle to no point."
  //   Paint that comes FROM a point LEAVES it: it goes out of sight there, over "goes" seconds.
  //   Paint that goes TO a point ARRIVES: it comes up there, over "comes" seconds.
  //   With both, it travels between, as much out of sight as the journey has it.
  // So paint that is to be used again and paint that nobody has a place for leave the same way, by the same clock; and
  // paint that has travelled and paint new from the ether arrive the same way.
  //   (They were two. Paint on a journey went out of sight by how far along its way it was; paint with nowhere to go, by
  //    seconds, through another number, "SHOWN". And each came toward what it should be by a share of the difference,
  //    twice as quickly going as coming.)
  const seenToward = (p, want, dt, goes) => { SEEN[p] = want < SEEN[p] ? Math.max(want, SEEN[p] - dt / Math.max(1e-3, goes)) : Math.min(want, SEEN[p] + dt / Math.max(1e-3, N.comes)); };
  const freed = p => { WELL[p] = -1; TIME[p] = 0; ARRIVED[p] = 0; LONG[p] = 0; };

  // ---------------------------------------------------------------
  // 7. DENSITY: how present a thing is.
  //    One number for a shape. The less dense, the farther from their
  //    wells its particles settle, the less strongly they are drawn,
  //    and the fainter they show. How many particles it has is its
  //    density times the space it takes up; nobody chooses a count.
  // ---------------------------------------------------------------
  function measured(shape, index) {
    // "tight": a shape may hold its particles as close as a full one does, however faint and few it is.
    const density = Math.max(0.04, Math.min(4, (shape.density ?? 1) * thickness));
    const out = { ...shape, density, spread: shape.tight ? Math.min(1, N.spread(density)) : N.spread(density), pull: shape.tight ? 1 : N.pull(density), faint: N.faint(density), seedOf: shape.id !== undefined ? seedFrom(shape.id) : 1000 + index * 7919 };      // a shape with an id has the same points wherever it comes in a scene
    // A shape may say how much space it takes up ("space"). A painted layer does: it is its paint, and the bare canvas
    // round the paint is not counted. (A trial, 21 November. Without it a wide, thinly painted sky took most of a scene.)
    if (shape.space !== undefined) { out.space = shape.space; out.wanted = N.perSpace * amount * density * out.space; return out; }
    const R = randomIn(out), cells = new Set(), reach = N.takes * out.spread, span = Math.ceil(reach / N.room);
    for (let q = 0; q < N.probe; q++) {
      const at = shape.at(shape.spot(R, q));
      const cx = Math.floor(at[0] / N.room), cy = Math.floor(at[1] / N.room), cz = Math.floor(at[2] / N.room);
      for (let x = -span; x <= span; x++) for (let y = -span; y <= span; y++) for (let z = -span; z <= span; z++) {
        if (span && (x * x + y * y + z * z) * N.room * N.room > reach * reach + N.room * N.room * 0.25) continue;
        cells.add(((cx + x + 512) * 1024 + cy + y + 512) * 1024 + cz + z + 512);
      }
    }
    out.space = cells.size * N.room ** 3;
    out.wanted = N.perSpace * amount * density * out.space;
    return out;
  }

  // ---------------------------------------------------------------
  // 2. SHAPES: where things gather.
  //    A shape is a set of points. Each point asks for one colour,
  //    and while no particle has reached it, it is an empty well.
  // 4. DEATH: when a shape goes, its wells go, and all attraction to
  //    them with them. What was in them is free.
  //    STAY: a shape that is in the next scene too, under the same id,
  //    does not go. Its points keep their particles; if the shape has
  //    moved or changed, its particles go with it.
  // ---------------------------------------------------------------
  // (A change of scene may be given its WIND: the settings by which this change is made. See winds.js. They stand until
  //  another change says others.)
  function show(scene, by) {
    // THE SCENE THAT IS COMING: its shapes, each measured (7). IF IT CANNOT BE SHOWN IT IS REFUSED HERE, before anything
    // of the game is changed: the game goes on as it was. (A scene that does not fit lowers the share for all, here.)
    //   (It was refused half way in: the old places were left with the new shapes, and the next step failed. Astra, 22 November.)
    const coming = named((scene.shapes || []).map(measured)); S.share = Math.min(S.share, shareFor(coming));
    if (by) { S.wind = by; E = Object.assign(Object.create(N), by); }
    S.picking = 0;
    // THE SCENE THAT IS GOING: its shapes, and its places as they stand.
    const was = { shapes: S.shapes, count: S.count, ...S.places };
    // ... each in its entity (9), with its share of the points.
    S.shapes = coming; S.entities = framesOf(scene); for (const s of S.shapes) s.in = S.entities[s.entity];
    S.count = counted(S.shapes);
    // WHAT BECOMES OF THE PAINT, in five steps, each below: who takes whose; what is let go; the new places; a place
    // near it for each particle of a thing that is another picture of itself; and each particle that stays, its place.
    const who = whoTakesWhose(was.shapes), paint = letGo(was, who), n = S.count;
    S.places = { WX: new Float32Array(n), WY: new Float32Array(n), WZ: new Float32Array(n), WBACK: new Float32Array(n), WVX: new Float32Array(n), WVY: new Float32Array(n), WVZ: new Float32Array(n),
      WKIND: new Uint16Array(n), WSHAPE: new Uint16Array(n), WU: new Float32Array(n), WEND: new Float32Array(n).fill(1), WOFF: new Float32Array(n * 4), WSEED: new Array(n), PICKW: new Int32Array(n).fill(-1), WSTRETCH: new Float32Array(n), WROAM: new Float32Array(n * 12) };
    hold();
    fillPlaces(was, who); pairAgain(was, who, paint); keep(paint);
    // A SCENE MAY SAY WHAT FOLLOWS IT, AND WHEN ("follows": { scene, after: seconds }). The game shows that scene then,
    // of itself, as it shows any scene (see "step"). So a thing's picture can change in the course of a move, not only
    // when someone asks: a boat comes round a bend through the views between. Whatever is shown meanwhile, by anyone,
    // takes its place: what was to follow does not come.
    S.follows = scene.follows ? scene.follows.scene : null; S.followsAt = scene.follows ? S.time + scene.follows.after : 0;
    S.stale = true;
  }

  // ENTITIES: every shape is part of an entity (the one it names, or one of its own), and is in that entity's frame.
  // (One with neither an entity nor an id is NAMELESS: an entity for this scene only, which nothing carries on from.)
  const named = shapes => { shapes.forEach((s, index) => { if (s.entity !== undefined) return; if (s.id !== undefined) s.entity = s.id; else { s.entity = '#' + index; s.nameless = true; } }); return shapes; };
  // HOW MUCH PAINT A THING HAS IS ITS OWN (7). A shape has as many points as it wants for the space it takes up, times
  // ONE SHARE that is the game's ("S.share": 1 while everything fits). So a thing has as many points whatever else is
  // in the scene with it, and a thing that carries on from one scene to the next keeps every one of them.
  // Craig, 22 November, asked if a thing's count may be its own, settled when it is first shown: "Yes, its own."
  //   The share is LOWERED when a scene would not fit in the budget, to what makes it fit; it is never raised. A page
  //   that knows its scenes says them all before the first ("fits"), and it is settled then, once, for the whole story.
  //   A shape may say it is WHOLE: it is not thinned, and the rest make room for it. If what is whole in one scene is
  //   more than the budget by itself, the scene is REFUSED: there is no paint to give those places.
  //   (Every scene was shared out by itself, among whatever was in it. The same sky had one count in a valley and another
  //    over the sea, and 24 of its dots lost their places at the tap between; a bird had 259 points in one scene and 150
  //    in the next, which is what "whole" was first for. And a whole shape that asked for more than the budget was given
  //    places that nothing could fill. Astra, reviewing, 22 November.)
  //   A COUNT IS A WHOLE NUMBER, AND IS ROUNDED DOWN: so the counts of a scene never come to more than the share allowed
  //   them, and a share once settled is not unsettled by the rounding. (A shape that wants less than one, after
  //   thinning, has none.)
  //   (They were rounded to the nearest. Two shapes that each wanted 100.5 of 201 had 101 alone and 100 together: showing
  //    them together lowered the share that had been settled for the story. And a hundred shapes that each wanted one, of
  //    sixty, were given a hundred places. Astra, reviewing, 22 November.)
  const shareFor = shapes => { const kept = shapes.reduce((sum, s) => sum + (s.whole ? Math.round(s.wanted) : 0), 0), asked = shapes.reduce((sum, s) => sum + (s.whole ? 0 : s.wanted), 0);
    if (kept > N.budget) throw new Error('This scene asks for ' + kept + ' particles that may not be thinned, and there are ' + N.budget);
    return asked > 0 ? (N.budget - kept) / asked : 1; };
  const counted = shapes => { let count = 0; for (const s of shapes) { s.points = s.whole ? Math.round(s.wanted) : Math.floor(s.wanted * S.share + 1e-9); s.first = count; count += s.points; } return count; };
  // Every scene that will be shown, said before the first: the share is settled for them all. (A scene's "follows" is one too.)
  // (If one of them is refused, nothing is changed.)
  function fits(scenes) { let share = 1;
    for (let scene of scenes) for (; scene; scene = scene.follows && scene.follows.scene) share = Math.min(share, shareFor((scene.shapes || []).map(measured)));
    return S.share = share; }

  // AN ENTITY THAT STAYS BUT IS ANOTHER PICTURE. A shape may say what entity it is part of ("entity") and which picture
  // of it this is ("form"). If an entity is in the next scene too but as another picture (another version of it, or the
  // same one facing the other way, or another painting under the same name), its particles do NOT keep their points:
  // they are gathered here, and each is given a place NEAR it in the new picture (see "reformed", below).
  // Craig, 21 November: "if we do a rotation ... the particles actually just shift. It's not like an actual rotation,
  // it's the particles that move to the other direction."
  //   (They used to keep their points whatever the entity became. Turned to face the other way, the particle at the tip
  //    of a bird's beak went to the tip of her beak on the other side: every particle crossed her middle at once,
  //    and she closed to a line and opened again, like a card turned over. An entity that only MOVES still keeps its
  //    points, so that it travels as itself.)
  // WHO TAKES WHOSE PAINT, said one way only.
  //   AN ENTITY THAT CARRIES ON KEEPS ITS OWN PAINT, whatever its shapes are now called.
  //   AN ENTITY THAT IS GONE HANDS ITS PAINT OVER, to the entity of the shape that now has its shape's id. So a scene may
  //   give a shape the id of something else altogether, and the one becomes the other (a mountain's paint becomes a
  //   wave): a HAND-OVER between two entities.
  // "group": the entity in the next scene that an old shape's paint is for, by those two rules. Every place in the next
  // scene is of one entity, and every particle is for one group: so no place can be given twice.
  //   (Paint was sent on by its shape's id and by its entity both. Two entities that changed ids between them were
  //    each given the same places, and half the paint held places that held other paint. Astra, reviewing, 22 November.)
  // A group that is JUST AS IT WAS (the same entity, made of the same shapes: each with the id and the form it had)
  // keeps its paint point for point. Any other is paired again by nearness: another picture of the entity, its shapes
  // under other ids, or paint handed over.
  // It gives back: "groupOf" (above); and for each shape of a group that is just as it was, the shape it is in the next
  // scene ("next"), and the same the other way ("before").
  function whoTakesWhose(gone) {
    const entitiesNow = new Set(S.shapes.map(s => s.entity)), heirs = new Map(); for (const s of S.shapes) if (s.id !== undefined && !heirs.has(s.id)) heirs.set(s.id, s);
    const groupOf = from => from.nameless ? undefined : entitiesNow.has(from.entity) ? from.entity : from.id !== undefined && heirs.has(from.id) ? heirs.get(from.id).entity : undefined;
    const made = new Map(), wasMade = new Map(), put = (map, group, what) => { const list = map.get(group); if (list) list.push(what); else map.set(group, [what]); };
    const called = s => JSON.stringify([s.entity, s.id, s.form]);      // what a shape is: whose, under what id, which picture
    for (const s of S.shapes) put(made, s.entity, called(s));
    for (const s of gone) { const g = groupOf(s); if (g !== undefined) put(wasMade, g, called(s)); }
    const next = new Map(), before = new Map();
    for (const [group, list] of made) { const old = wasMade.get(group); if (!old || old.sort().join() !== list.sort().join()) continue;
      const mine = S.shapes.filter(s => s.entity === group); for (const s of gone) if (groupOf(s) === group) { const to = mine.find(n => !before.has(n) && n.id === s.id && n.form === s.form); next.set(s, to); before.set(to, s); } }
    return { groupOf, next, before };
  }

  // WHAT IS LET GO, AND WHAT STAYS. Every particle that holds a place in the scene that is going is one of three things:
  //   its shape is just as it was: it keeps its point ("carried": pairs, a particle and the place it keeps);
  //   its entity is another picture of itself, or its paint is handed over: it is gathered, to be given a place near
  //     it ("reforming": for each group, its particles);
  //   nobody takes its paint: it is let go.
  function letGo(was, who) {
    const { groupOf, next } = who, carried = [], reforming = new Map();
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const old = WELL[p];
      if (old >= 0) {
        const from = was.shapes[was.WSHAPE[old]], to = next.get(from), nth = old - from.first, group = groupOf(from);
        if (group !== undefined && was.PICKW[old] === p && !next.has(from)) { const mine = reforming.get(group); if (mine) mine.push(p); else reforming.set(group, [p]); continue; }
        if (to && nth < to.points && was.PICKW[old] === p) { carried.push(p, to.first + nth); continue; }
        // (With "path" set it gets no push: a stroke keeps the heading it had, and a push by chance was as large as many a stroke's own speed.)
        if (!(E.path > 0)) { VX[p] += (random() - 0.5) * N.loosen; VY[p] += (random() - 0.5) * N.loosen; VZ[p] += (random() - 0.5) * N.loosen; }
        if (was.PICKW[old] === p && !(LONG[p] > 0) && !FROM_ETHER[p]) leaves(p, from.in);      // (it was in an entity, and leaves it)
        if (FROM_ETHER[p]) unneeded(p);       // it had not arrived: the ether takes it back
      }
      freed(p); WAITS[p] = E.path > 0 && !GOING[p] ? 1 : 0;      // (with "path": it is only waiting its turn to pick; see WAITS)
    }
    return { carried, reforming, crossing: new Set() };
  }

  // THE NEW PLACES: where each is, what colour it asks, and where round it its particle will settle and roam.
  function fillPlaces(was, who) {
    let w = 0; S.stood = 0;
    S.shapes.forEach((shape, index) => {
      // WHAT IS THE SAME IS LEFT AS IT STANDS. A shape may say what it is inside ("inside": a name). One that says the
      // name it said before, in a group that is just as it was, with as many points: its places are taken over as they
      // stand, where they are and how they are moving, and nothing about them is worked out again. Only its entity's
      // frame is given somewhere to go, and carries them (9).
      //   (To change one thing's picture every place of the scene was made again: on Craig's computer three pictures
      //    lost each time a boat turned to another view. Then a shape was left alone if the scene gave the very same
      //    OBJECT. The same thing said twice was made again, and behaved otherwise; and a story says its layers afresh at
      //    every beat, so every tap made every place again. Astra, reviewing, 22 November.)
      const twin = who.before.get(shape);
      if (twin && shape.inside !== undefined && twin.inside === shape.inside && twin.points === shape.points) { const a = twin.first, n = shape.points; shape.length = twin.length; S.stood += n;
        for (const [k, per] of [['WX', 1], ['WY', 1], ['WZ', 1], ['WBACK', 1], ['WVX', 1], ['WVY', 1], ['WVZ', 1], ['WKIND', 1], ['WU', 1], ['WEND', 1], ['WSTRETCH', 1], ['WOFF', 4], ['WROAM', 12]]) S.places[k].set(was[k].subarray(a * per, (a + n) * per), w * per);
        for (let q = 0; q < n; q++) { WSEED[w + q] = was.WSEED[a + q]; WSHAPE[w + q] = index; } w += n; return; }
      const R = randomIn(shape);
      if (shape.arrow) {                       // 6: how long its arrow is, so that speed means the same on every path
        // (IN THE ENTITY'S OWN MEASURE, and at rest: so it is the shape's alone, the same whenever and at whatever size
        //  the scene is shown. It was measured on the page, at the size the entity had when the scene was shown; a moment
        //  saved while an entity grew, and put into a fresh game, then ran on differently. Astra, reviewing, 22 November.)
        const along = shape.spot(R, 0); let length = 0, last = shape.at([0, ...along.slice(1)]);
        for (let q = 1; q <= 400; q++) { const at = shape.at([q / 400, ...along.slice(1)]); length += Math.hypot(at[0] - last[0], at[1] - last[1], at[2] - last[2]); last = at; }
        shape.length = length || 1;
      }
      // A PLACE THAT CARRIES ON IS WHERE IT WAS ON ITS LINE. A shape that is just what it was (see "whoTakesWhose") keeps its
      // points; and a point that runs along a line is as far along it as it had got, on the line it had passed on to.
      //   (Every place was put back at its first spot whenever a scene was shown: shown again, or shown with something
      //    else changed, a river's every stroke leapt back to where it began. Astra, reviewing, 22 November.)
      //   (Only for a shape that SAYS which picture it is ("form"). One that does not may be another line altogether under
      //    the same id, a river that is now an ocean: it keeps its particles, as ever, and its points begin afresh.)
      const from = shape.arrow && shape.form !== undefined && who.before.get(shape), ran = from && from.arrow ? from.points : 0;
      for (let q = 0; q < shape.points; q++, w++) {
        const fresh = shape.spot(R, q), spot = q < ran ? was.WSEED[from.first + q].slice() : fresh, at = where(shape, spot, S.swung);      // (where it is now, in its swing. A shape is told which of its points this is: see "spot" in engine.md)
        WSEED[w] = spot; WU[w] = spot[0]; WX[w] = at[0]; WY[w] = at[1]; WZ[w] = at[2]; WBACK[w] = at[3];
        WKIND[w] = kindCalled(typeof shape.of === 'function' ? shape.of(spot) : shape.of); WSHAPE[w] = index;
        for (let c = 0; c < 3; c++) WOFF[w * 4 + c] = (R() + R() + R() - 1.5) * 1.15;
        WOFF[w * 4 + 3] = R() * 6.283;
        for (let j = 0; j < 6; j++) { WROAM[w * 12 + 2 * j] = Math.sin(WOFF[w * 4 + 3] * ROAM_OWN[j]); WROAM[w * 12 + 2 * j + 1] = Math.cos(WOFF[w * 4 + 3] * ROAM_OWN[j]); }      // (see ROAMING)
        // (An arrow whose points run only so far: each begins part of the way through its run, by chance, so that they
        //  do not all start again together.)
        if (shape.arrow && shape.arrow.run) WEND[w] = spot[0] + shape.arrow.run * R();
        if (q < ran) { WEND[w] = was.WEND[from.first + q]; WSTRETCH[w] = was.WSTRETCH[from.first + q]; }
      }
    });
  }

  // A PLACE NEAR IT, for each particle of a group that is to be paired again (see "reformed", below).
  // (Those of a group that is to be paired again: each takes a spot near its own. If it is still in its own entity, it
  //  goes straight there, drawn as to any place newly picked, gently at first. If it was handed over to another
  //  entity, it leaves the one and journeys to the other, by the wind. What there is no spot for leaves; and if
  //  nothing else has a place for it either, it is unneeded.)
  function pairAgain(was, who, paint) {
    const { groupOf } = who, { carried, reforming, crossing } = paint;
    for (const [group, particles] of reforming) { const places = [], old = []; for (const s of S.shapes) if (s.entity === group) for (let w = s.first; w < s.first + s.points; w++) places.push(w);
      for (let w = 0; w < was.count; w++) if (groupOf(was.shapes[was.WSHAPE[w]]) === group) old.push(w);
      const first = carried.length, over = reformed(particles, places, carried, old, was.WX, was.WY), wasIn = p => !(LONG[p] > 0) && !FROM_ETHER[p];
      for (let q = first; q < carried.length; q += 2) { const p = carried[q], from = was.shapes[was.WSHAPE[WELL[p]]];
        if (from.entity === group) TIME[p] = 0; else { if (wasIn(p)) leaves(p, from.in); crossing.add(p); } }
      for (const p of over) { if (wasIn(p)) leaves(p, was.shapes[was.WSHAPE[WELL[p]]].in); if (FROM_ETHER[p]) unneeded(p); freed(p); WAITS[p] = E.path > 0 && !GOING[p] ? 1 : 0; } }
  }

  // EACH PARTICLE THAT STAYS, ITS PLACE.
  function keep(paint) {
    const { carried, crossing } = paint;
    S.kept = carried.length / 2;
    for (let q = 0; q < carried.length; q += 2) {          // those that stay keep their wells, and turn colour if the point now asks another
      // PAINT THAT STAYS IN ITS ENTITY TAKES NO JOURNEY: the entity carries it, and inside the entity it goes straight to
      // its spot. (One already on its way there goes on with its journey, to wherever its place now is. One that came
      // from the ether and has not arrived is still on its way too.)
      // PAINT HANDED OVER TO ANOTHER ENTITY SETS OUT FOR IT: by the wind, if it has far to go.
      const p = carried[q], well = carried[q + 1]; WELL[p] = well; PICKW[well] = p;
      if (crossing.has(p) && !(LONG[p] > 0)) { setOut(p, well); if (isIn(p, well)) joins(p, frameOf(well)); if (!(LONG[p] > 0)) TIME[p] = 0; }      // (with no journey to make, it has its new place from now: it is drawn to it gently, and comes to its look over a moment)
      turnTo(p, WKIND[well]);
    }
  }

  // EACH PARTICLE OF AN ENTITY, A PLACE NEAR IT IN THE ENTITY'S NEW PICTURE. "Near" is in the entity's own frame, not on
  // the page: where a particle is in the picture as it was (how far across it, how far up it), and where a place is in
  // the picture as it will be. Both are told by ITS PLACES ("old": the places of the picture it was, with where they
  // were; and each particle is where the place it held was), not by where its paint happens to be.
  //   (Both were taken from the paint, at first. Then an entity caught half made, or with paint still coming in, had a
  //    frame that was not its picture's; and a particle that had strayed was given a place near where it had strayed
  //    to. Astra, reviewing, 22 November.) So an entity may be elsewhere in its new picture, or another size, and the pairing is the same.
  // Every place takes the nearest particle not yet taken; the places are gone through in a mixed order, so that no end
  // of it is served first. The pairs are added to "pairs" (a particle, its place); it gives back the particles
  // for which there was no place left.
  function reformed(particles, places, pairs, old, oldX, oldY) {
    const n = particles.length, m = places.length; if (!n || !m) return particles;
    // (A thing's frame is where nearly all of it is: from the fiftieth part to the forty-ninth fiftieth of it, across and
    //  up. Its very outermost were used at first; then one particle astray, still on its way in from elsewhere, stretched
    //  the frame, and everything else was paired as if the thing were that much wider.)
    const frame = (count, x, y) => { const xs = new Float32Array(count), ys = new Float32Array(count); for (let i = 0; i < count; i++) { xs[i] = x(i); ys[i] = y(i); } xs.sort(); ys.sort();
      const lo = Math.floor(count * 0.02), hi = Math.max(lo, Math.ceil(count * 0.98) - 1), x0 = xs[lo], x1 = xs[hi], y0 = ys[lo], y1 = ys[hi];
      return [(x0 + x1) / 2, (y0 + y1) / 2, Math.max(1e-6, (x1 - x0) / 2), Math.max(1e-6, (y1 - y0) / 2)]; };
    const A = frame(old.length, i => oldX[old[i]], i => oldY[old[i]]), B = frame(m, i => WX[places[i]], i => WY[places[i]]);
    const G = Math.max(1, Math.ceil(Math.sqrt(n) / 2)), cells = Array.from({ length: G * G }, () => []), px = new Float32Array(n), py = new Float32Array(n), cell = v => Math.max(0, Math.min(G - 1, Math.floor((v + 1) / 2 * G)));
    for (let i = 0; i < n; i++) { const held = WELL[particles[i]]; px[i] = (oldX[held] - A[0]) / A[2]; py[i] = (oldY[held] - A[1]) / A[3]; cells[cell(py[i]) * G + cell(px[i])].push(i); }
    const stride = m % 7919 ? 7919 : 7907; let left = n;
    for (let k = 0; k < m && left > 0; k++) { const w = places[(k * stride) % m], qx = (WX[w] - B[0]) / B[2], qy = (WY[w] - B[1]) / B[3], gx = cell(qx), gy = cell(qy);
      let best = -1, least = Infinity, where = null, at = 0, found = -1;
      for (let r = 0; r < G && (found < 0 || r <= found + 1); r++) for (let cy = gy - r; cy <= gy + r; cy++) { if (cy < 0 || cy >= G) continue;
        for (let cx = gx - r; cx <= gx + r; cx += (cy === gy - r || cy === gy + r) ? 1 : Math.max(1, 2 * r)) { if (cx < 0 || cx >= G) continue; const here = cells[cy * G + cx];
          for (let j = 0; j < here.length; j++) { const i = here[j], d = (px[i] - qx) ** 2 + (py[i] - qy) ** 2; if (d < least) { least = d; best = i; where = here; at = j; if (found < 0) found = r; } } } }
      if (best < 0) continue; pairs.push(particles[best], w); where[at] = where[where.length - 1]; where.pop(); left--; }
    const over = []; for (const here of cells) for (const i of here) over.push(particles[i]); return over;
  }
  // ---------------------------------------------------------------
  // 9. ENTITIES: what carries on.
  //    Every shape is part of an entity: the one it names ("entity"), or one of its own. An entity has a FRAME: where it
  //    is, how big, how deep. The game holds every frame, in its state, and nothing else does.
  //    A scene may say where an entity should be ("entities": by name, "at", "size", and if wanted "takes", how long the
  //    move may take, and "arc", that it goes on a low arc as a bird flies). The game takes it there from wherever it
  //    is. An entity the scene says nothing of is at the middle of the page, at its own size, and does not move.
  //    A shape says its points INSIDE its entity; where a point is on the page is worked out here, from the frame.
  //    AN ENTITY MAY BE SHOWN AT A SHARE OF ITS OWN SIZE ("scale", which a scene may say for it; 1 if it does not): a boat
  //    far up a river, a fifth of herself. Then it is that share in every way, as if it were that much farther off:
  //    its paint settles and roams that share as far from its spots, and its dabs are drawn that share of the size.
  //    It comes to a new share over its move, as it comes to a new size. (Its "size" is how big its frame is on the
  //    page; its "scale" is what share of ITSELF that is. A frame may be large and the thing in it small.)
  //    Craig, 22 November: "if the dots are to scale, then I think that would make a lot of sense."
  //    PAINT THAT IS IN AN ENTITY IS CARRIED WITH IT, at once and exactly (see "carry"): an entity that moves cannot
  //    leave its paint behind. Inside it, paint is drawn to its spot, roams, and trails a wing, as ever.
  // Craig, 22 November: "something is still alive, and so particles shouldn't leave that live entity."
  // ---------------------------------------------------------------
  // (A shape is told its entity's frame as well, in case where its points are inside depends on where the entity stands:
  //  a hill that makes way for a river. Few ask.)
  // AN ENTITY'S FRAME MAY BE IN THE PICTURE, AS SEEN FROM THE FRONT ("lens", which a scene may say: how far off it is
  // seen from). Then where it is, is where it is on the page as one looks at it, and how deep; and a point of it that is
  // deeper is that much farther from the middle of the page in space, so that it is seen where the picture has it
  // ("spreadOf": how much farther). Carried across the page, such an entity keeps the picture it is, whatever depths its
  // points are at: a hill that lies back slides by as the hill it was.
  //   (A hill's points were spread by how deep each was, when its shapes were made; and its frame was placed by one
  //    depth for the whole of it. So where it was GOING changed the shape of its inside, and at a change of scene
  //    nearly every place of it leapt sideways. Found by Astra, 22 November.)
  // With no lens a frame is in space itself, as it always was.
  const spreadOf = (f, z) => f.lens > 0 ? (f.lens + z) / f.lens : 1;
  const where = (shape, spot, time) => { const f = shape.in, at = shape.at(spot, time, f.turns, f), z = f.z + f.size * at[2], far = spreadOf(f, z); return [(f.x + f.size * at[0]) * far, (f.y + f.size * at[1]) * far, z, f.size * (at[3] || 0)]; };
  // (The paint that is IN an entity: it holds a place in it, and is not still on its way there.)
  const isIn = (p, w) => WELL[p] === w && !(LONG[p] > 0) && !FROM_ETHER[p];
  // (How long a move takes, if nobody says: by how far it is, a short hop quick and a long way in its time. And every
  //  entity that sets out at one change takes as long as the one with farthest to go: land that slides by at several
  //  depths arrives together. A scene may say "takes" for all of them, and an entity for itself.)
  const BRIEF = 1 / 120;      // a moment, for asking how fast an entity is going just now
  const secondsFor = far => Math.max(1.4, Math.min(3.4, 1.2 + 2.4 * far));
  const HOME = { at: [0, 0, 0], size: 1 };
  const framesOf = scene => { const said = scene.entities || {}, frames = {}, sets = []; let longest = 0;
    for (const s of S.shapes) { const name = s.entity; if (frames[name]) continue; const t = said[name] || HOME, at = t.at || HOME.at, tx = at[0], ty = at[1], tz = at[2] || 0, ts = t.size ?? 1, tk = t.scale ?? 1, was = s.nameless ? undefined : S.entities[name];
      // (New to the scene, it is where it should be. Already here, it sets out from where it IS, now. Asked again for
      //  where it is already going, it goes on as it was going: showing a scene twice does not start a move over.)
      if (!was) frames[name] = { x: tx, y: ty, z: tz, size: ts, scale: tk, fx: tx, fy: ty, fz: tz, fsize: ts, fscale: tk, vx: 0, vy: 0, vz: 0, vsize: 0, vscale: 0, tx, ty, tz, tsize: ts, tscale: tk, began: S.time, takes: 0, rise: 0 };
      else if (was.tx === tx && was.ty === ty && was.tz === tz && was.tsize === ts && was.tscale === tk) frames[name] = was;
      else { const far = Math.hypot(tx - was.x, ty - was.y); longest = Math.max(longest, secondsFor(far));
        // ("arc": it goes on a low arc, as a bird flies; how high is a share of how far. Without, level, as a boat goes on water.)
        // (It sets out at the speed it has: sent elsewhere part-way through a move, it does not stop first.)
        const now = poseAt(was, S.time, [0, 0, 0, 0, 0]), before = poseAt(was, S.time - BRIEF, [0, 0, 0, 0, 0]), v = k => (now[k] - before[k]) / BRIEF;
        sets.push(frames[name] = { x: was.x, y: was.y, z: was.z, size: was.size, scale: was.scale, fx: was.x, fy: was.y, fz: was.z, fsize: was.size, fscale: was.scale, vx: v(0), vy: v(1), vz: v(2), vsize: v(3), vscale: v(4), tx, ty, tz, tsize: ts, tscale: tk, began: S.time, takes: t.takes ?? scene.takes ?? 0, rise: t.arc ? Math.min(0.22, 0.3 * far) : 0 }); } }
    for (const f of sets) if (!(f.takes > 0)) f.takes = longest;
    for (const name in frames) frames[name].lens = scene.lens || 0;
    // WHAT SWINGS IN AN ENTITY KEEPS ITS PLACE IN ITS SWING. A shape may say the pace of each of its swings ("paces"). The
    // entity holds how far each has swung ("turns"), and a shape is told that when it is asked where a point is. So when
    // an entity begins to swing at another pace (a bird that glides, then beats), its wing goes on from where it is.
    //   (A wing was where it was by the clock and its pace. Told a new pace, it was at once wherever that pace would have
    //    had it by now, and snapped. The story page then worked out a new starting point for each wing, and kept it:
    //    the last thing about an entity that was kept outside the game.)
    for (const s of S.shapes) { const f = frames[s.entity], was = s.nameless ? undefined : S.entities[s.entity]; if (!s.paces || f.paces === s.paces) continue;
      f.turns = s.paces.map((pace, k) => was && was.turns && was.turns[k] !== undefined ? was.turns[k] : pace * S.swung); f.paces = s.paces; }
    for (const name in frames) if (!frames[name].paces) { frames[name].paces = []; frames[name].turns = []; }
    return frames; };
  // WHERE AN ENTITY IS AT A TIME: all there is to a move, and a pure function of the frame and the time.
  // It sets out at the speed it had (fx.. and vx..), and arrives at rest (tx..): one smooth curve from the one to the
  // other. From rest, that is an easing in and an easing out. Its arc rises with how far along it is, so it too begins
  // and ends gently.
  //   (The arc rose with the clock: it began and ended at its full speed, at a stroke. And a move cut short began again
  //    from rest. Craig, 22 November: "a little bit jerky. Like the seagull, it's like a linear transition.")
  const poseAt = (f, time, out) => { const T = f.takes, u = T > 0 ? Math.max(0, Math.min(1, (time - f.began) / T)) : 1, u2 = u * u, u3 = u2 * u;
    const stay = 2 * u3 - 3 * u2 + 1, go = (u3 - 2 * u2 + u) * T, there = 1 - stay;      // how much of where it was, of the speed it had, and of where it is going
    out[0] = stay * f.fx + go * f.vx + there * f.tx; out[1] = stay * f.fy + go * f.vy + there * f.ty - f.rise * Math.sin(Math.PI * there);
    out[2] = stay * f.fz + go * f.vz + there * f.tz; out[3] = Math.max(1e-6, stay * f.fsize + go * f.vsize + there * f.tsize); out[4] = Math.max(1e-6, stay * f.fscale + go * f.vscale + there * f.tscale); return out; };
  // HOW AN ENTITY IS CARRYING WHAT IS AT A PLACE IN IT, just now: its own going, and its growing about its middle.
  const POSE = [0, 0, 0, 0, 0], POSE_WAS = [0, 0, 0, 0, 0], MOTION = [0, 0, 0];
  // (Where what is at that place was a moment ago, by where the entity then was; and so how fast it is being carried.)
  const motionOf = (f, x, y, z) => { poseAt(f, S.time, POSE); poseAt(f, S.time - BRIEF, POSE_WAS); const k = POSE_WAS[3] / (POSE[3] || 1), far = spreadOf(f, z), zWas = POSE_WAS[2] + k * (z - POSE[2]), farWas = spreadOf(f, zWas);
    MOTION[0] = (x - (POSE_WAS[0] + k * (x / far - POSE[0])) * farWas) / BRIEF; MOTION[1] = (y - (POSE_WAS[1] + k * (y / far - POSE[1])) * farWas) / BRIEF; MOTION[2] = (z - zWas) / BRIEF; return MOTION; };
  // CROSSING. Paint is in an entity, or on its way to one, or free; and it crosses from one to another in three ways only.
  // At each, where it is on the page and how it is moving there are the same just before and just after.
  //   IT JOINS an entity: from now its speed is its speed inside it, so the entity's own motion is taken out of it.
  //   IT LEAVES an entity: its speed is its speed on the page again, so the entity's motion is put back. Let go by a boat
  //     that is sailing, it goes on with her a moment, and falls behind. (It used to stop dead where she let it go.)
  //   NOBODY HAS A PLACE FOR IT: the ether takes it back, and it drifts apart as it fades, each its own way (one that was moving: the way it was going). Whoever let
  //     it go: an entity that turned and needs less, one that ended, a whole scene. Craig, 22 November: "they should
  //     just, you know, go somewhere, drift apart. Kinda like dust."
  //       (It was slowed where it stood and faded there, so what an entity had been stood behind it as its outline.)
  //   WHEN, IN A STEP. An entity carries what is in it at the start of each step. So paint that comes into one in the
  //   course of a step (its journey ends, it arrives from the ether, it picks a place it is already at) is moved through
  //   that step as what it was, on the page, and JOINS WHEN THE STEP IS DONE (see JOINS): from the next step it is carried.
  //     (It joined in the middle of the step. Its journey's last step then put its speed on the page back over the
  //      join, and the entity carried it as well: for a moment it went at twice the entity's speed. Astra, reviewing,
  //      22 November.)
  const joins = (p, f) => { const m = motionOf(f, X[p], Y[p], Z[p]); VX[p] -= m[0]; VY[p] -= m[1]; VZ[p] -= m[2]; };
  const leaves = (p, f) => { const m = motionOf(f, X[p], Y[p], Z[p]); VX[p] += m[0]; VY[p] += m[1]; VZ[p] += m[2]; };
  const unneeded = p => { if (GOING[p]) return;      // (once: one already going is looked at again at every round of the books, and was pushed again each time. Found by Astra.)
    // (ONE THAT IS MOVING GOES ON THE WAY IT WAS GOING, and slows, and fades: it is given no push. The push is for paint at
    //  rest, that it should not stand where it was as an outline; and it is several times a stroke's own speed. Given to a
    //  stroke, the stroke flew off any way at all. Craig, 22 November: "they kind of just explode.")
    GOING[p] = 1; WAITS[p] = 0; if (Math.hypot(VX[p], VY[p], VZ[p]) >= BRISK) return;
    // (HOW IT GOES IS THE CHANGE'S TO SAY: how hard each is pushed by chance ("drift"), which way all of it is sent
    //  ("driftX", "driftY"), and how long it is in going ("fadeSeconds"). A wind may say them: winds.js, "away".)
    VX[p] += (random() - 0.5) * E.drift + E.driftX; VY[p] += (random() - 0.5) * E.drift + E.driftY; VZ[p] += (random() - 0.5) * E.drift * 0.3; };
  const frameOf = w => S.shapes[WSHAPE[w]].in;

  // EACH ENTITY IS TAKEN ON ITS WAY, and what is in it with it. A place of the entity, and a particle that is in it, are
  // put where the entity's new frame has them: the same spot inside it. A particle's own speed is its speed inside the
  // entity, and is not touched (but for the entity's growing). Paint still on its way to it is not carried: it is
  // not in it yet.
  // (It gives back, for each entity that this step has moved, where it was and how much it grew; or nothing, if none has.)
  function carry() {
    let moved = null;
    for (const name in S.entities) { const f = S.entities[name]; poseAt(f, S.time, POSE); const x = POSE[0], y = POSE[1], z = POSE[2], size = POSE[3]; f.scale = POSE[4];
      if (x === f.x && y === f.y && z === f.z && size === f.size) continue;
      (moved || (moved = new Map())).set(f, [f.x, f.y, f.z, size / f.size]); f.x = x; f.y = y; f.z = z; f.size = size; }
    if (!moved) return null;
    // (In the picture, if the frame is: each is taken back from where it is in space to where it is seen, carried there,
    //  and put out again by its new depth. Its own speed goes with it.)
    for (let w = 0; w < S.count; w++) { const f = S.shapes[WSHAPE[w]].in, m = moved.get(f); if (!m) continue; const k = m[3];
      { const was = spreadOf(f, WZ[w]), z = f.z + k * (WZ[w] - m[2]), far = spreadOf(f, z); WX[w] = (f.x + k * (WX[w] / was - m[0])) * far; WY[w] = (f.y + k * (WY[w] / was - m[1])) * far; WZ[w] = z; WBACK[w] *= k; }
      const p = PICKW[w]; if (p < 0 || !isIn(p, w)) continue;
      const was = spreadOf(f, Z[p]), z = f.z + k * (Z[p] - m[2]), far = spreadOf(f, z), grown = k * far / was;
      X[p] = (f.x + k * (X[p] / was - m[0])) * far; Y[p] = (f.y + k * (Y[p] / was - m[1])) * far; Z[p] = z; VX[p] *= grown; VY[p] *= grown; VZ[p] *= k; }
    return moved;
  }

  // ROAMING, worked out cheaply. A particle's spot roams by six slow waves, each a sine of (the time at some rate, plus
  // the place's own angle times some number). A sine of a sum is made of the sines and cosines of its two parts. The
  // time's part is the same for every particle, so it is worked out six times a step; the place's part never changes,
  // so it is worked out once, when the scene is shown (WROAM). Each particle then needs no sine at all, and roams
  // exactly as before. (It took twelve sines and cosines for every particle at every step: a quarter of the step.)
  const MEASURE_EVERY = 6;      // how many steps between measurings of how much line there is at a place (see WSTRETCH)
  const ROAM_RATE = [0.9, 0.37, 0.8, 0.29, 0.7, 0.41], ROAM_OWN = [1, 2.3, 1.7, 3.1, 2.9, 1.3], ROAM_S = new Float64Array(6), ROAM_C = new Float64Array(6);

  const cellOf = (x, y, z) => (Math.floor((x + 8) / 0.2) * 256 + Math.floor((y + 8) / 0.2)) * 256 + Math.floor((z + 8) / 0.2);
  const away2 = (p, w) => (WX[w] - X[p]) ** 2 + (WY[w] - Y[p]) ** 2 + (WZ[w] - Z[p]) ** 2;

  // THE NEAREST WELL THAT NO PARTICLE HAS PICKED, among those in "list", which "cells" holds by where they are.
  // (How far it was, squared, is left in nearestWas.) It looks in the cell the particle is in and the cells round it
  // (LOOK rings of them). If nothing is free there, it takes the best of a handful from anywhere.
  // So for a particle with far to go it is ROUGHLY the nearest. Looking farther out was tried on 21 November (8 rings,
  // which is exact for most): a change of scene's flight was 1.4% shorter, and its first step three times as long.
  const LOOK = 1; let nearestWas = Infinity;      // (nearestWas: how far the nearest was, for whoever just asked; nothing is kept in it)
  function nearestIn(p, list, cells) {
    nearestWas = Infinity; if (!list || !list.length) return -1;
    const px = X[p], py = Y[p], pz = Z[p], ix = Math.floor((px + 8) / 0.2), iy = Math.floor((py + 8) / 0.2), iz = Math.floor((pz + 8) / 0.2);
    let best = -1, least = Infinity;
    // A STROKE KEEPS ITS HEADING (with "path" set). Craig, 21 November: "the direction of all where the strokes are headed
    // should remain persistent through all transitions. So if I have a stroke moving to the right, then it should
    // continue to move to the right as it continues to find its own path." So one that is moving counts a place as
    // farther the more it lies off the way it is going: straight behind it, "pathAhead" times as far again (squared).
    // It still takes the nearest; but nearest as a thing in motion finds it.
    const speed = E.path > 0 ? Math.hypot(VX[p], VY[p]) : 0, keeps = speed > BRISK ? E.pathAhead : 0, hx = keeps ? VX[p] / speed : 0, hy = keeps ? VY[p] / speed : 0;
    const consider = w => { if (PICKW[w] >= 0) return; const dx = WX[w] - px, dy = WY[w] - py; let d = dx * dx + dy * dy + (WZ[w] - pz) ** 2;
      if (keeps) { const flat = Math.hypot(dx, dy) || 1; d *= 1 + keeps * (1 - (dx * hx + dy * hy) / flat) / 2;
        // (and a place that is itself moving against the particle's heading counts as farther too: it would have to turn to join it)
        const its = Math.hypot(WVX[w], WVY[w]); if (its > BRISK * 0.3) d *= 1 + keeps * 0.5 * (1 - (WVX[w] * hx + WVY[w] * hy) / its) / 2; }
      if (d < least) { least = d; best = w; } };
    for (let r = 0; r <= LOOK; r++) {
      if (best >= 0 && least <= ((r - 1) * 0.2) ** 2) break;       // nothing in this ring or beyond can be nearer
      for (let x = ix - r; x <= ix + r; x++) for (let y = iy - r; y <= iy + r; y++) {
        const edge = Math.abs(x - ix) === r || Math.abs(y - iy) === r;      // only the shell of the cube: its inside was looked at before
        for (let z = iz - r; z <= iz + r; z += edge ? 1 : Math.max(1, 2 * r)) { const here = cells.get((x * 256 + y) * 256 + z); if (here) for (const w of here) consider(w); }
      }
    }
    if (best < 0) for (let t = 0; t < 96; t++) consider(list[Math.floor(random() * list.length)]);
    // (One that is moving, and found nothing ahead of it close by, looks farther: a place behind it is the last it will take.)
    else if (keeps && (WX[best] - px) * hx + (WY[best] - py) * hy < 0) for (let t = 0; t < 160; t++) consider(list[Math.floor(random() * list.length)]);
    nearestWas = least; return best;
  }
  const nearest = (p, kind) => nearestIn(p, open[kind], grid[kind]), nearestOfAny = p => nearestIn(p, any, gridAny);
  // A well that has just been picked leaves the lists of open wells at once, so that nothing looks at it again.
  function taken(w) {
    if (!POS) return;
    const list = open[WKIND[w]], i = POS[w];
    if (i >= 0 && list && list[i] === w) { const last = list.pop(); if (last !== w) { list[i] = last; POS[last] = i; } POS[w] = -1; }
    const j = POSANY[w];
    if (j >= 0 && any[j] === w) { const last = any.pop(); if (last !== w) { any[j] = last; POSANY[last] = j; } POSANY[w] = -1; }
  }
  function pick(p, w) {
    PICKW[w] = p; WELL[p] = w; TIME[p] = 0; ARRIVED[p] = 0; GOING[p] = 0; WAITS[p] = 0; taken(w); setOut(p, w); if (isIn(p, w)) JOINS[p] = 1;      // (one with no journey to make is in the entity when this step is done)
  }
  // (PATH, a trial.) A particle with far to go sets out on a journey, from here to its place, by the wind: four points on the
  // straight way there, each drawn toward the wind's line that passes nearest the middle of the journey, the middle two most.
  const RIBBONS = { across: (x, y) => y, onto: (k, x) => [x, k * E.pathApart + 0.16 * Math.sin(1.7 * x + 2.1 * k) + 0.07 * Math.sin(4.1 * x + k)] };
  // NO STROKE CHANGES DIRECTION ABRUPTLY. Craig, 21 November: "when transitioning out, the brush stroke should follow the
  // path it was already on and transition over into the new path that it's following ... That way, it's not abruptly
  // changing direction." So a journey BEGINS THE WAY THE PARTICLE WAS GOING, at the speed it had, and ENDS THE WAY ITS
  // PLACE IS GOING, at the speed that has. And one that waits before it sets out is not held: it goes on as it was, slowing.
  const EVEN = 0.047;      // seconds: how quickly the place a journey is going to is followed, evened out
  const BRISK = journey.BRISK;      // a speed that counts as moving: the journey's own measure of it
  function setOut(p, w) {
    LONG[p] = 0; if (!(E.path > 0) || FROM_ETHER[p]) return;
    const x = X[p], y = Y[p], tx = WX[w], ty = WY[w], far = Math.hypot(tx - x, ty - y, WZ[w] - Z[p]); if (far < E.pathOver) return;
    GONE[p] = E.pathWait ? -Math.max(0, E.pathWait(x, y, tx, ty, random())) * E.path : 0; LONG[p] = journey.seconds(E.path, ((p * 2654435761) >>> 0) / 4294967296, far);      // (a wind's wait is a share of the journey's time)
    // It has not left yet: its route is drawn when it does, from where it then is.
    LEFT[p] = 0;
    // But the way it was going is kept from now: one that waits slows, and would forget it.
    FROM[p * journey.ROOM + 11] = VX[p]; FROM[p * journey.ROOM + 12] = VY[p]; FROM[p * journey.ROOM + 14] = VZ[p];
  }
  // IT LEAVES. Everything a journey is, is settled here, once, by journey.route (at the top of this file): the engine
  // only gathers what that needs. The one thing drawn by chance is which of the wind's lines it takes.
  function leave(p, w) {
    const q = p * journey.ROOM, tx = WX[w], ty = WY[w], draw = (random() + random() - 1) * E.pathChance;
    LONG[p] = journey.route(FROM, q, X[p], Y[p], Z[p], FROM[q + 11], FROM[q + 12], FROM[q + 14], Math.hypot(VX[p], VY[p]), tx, ty, E.pathWind || RIBBONS, E.pathApart, E.pathHold, draw, LONG[p]);
    LEFT[p] = 1; AIM[p * 2] = tx; AIM[p * 2 + 1] = ty;
  }

  // The books, done every few steps.
  function look() {
    // 2. A point that no particle has picked is an empty well for its colour.
    open = kinds.map(() => []); grid = kinds.map(() => new Map()); any = []; gridAny = new Map();
    POS = new Int32Array(S.count).fill(-1); POSANY = new Int32Array(S.count).fill(-1);      // where each open well is in its lists, so it can be taken out at once
    for (let w = 0; w < S.count; w++) {
      if (PICKW[w] >= 0) continue;
      const kind = WKIND[w]; POS[w] = open[kind].length; open[kind].push(w); POSANY[w] = any.length; any.push(w);
      const c = cellOf(WX[w], WY[w], WZ[w]), here = grid[kind].get(c); if (here) here.push(w); else grid[kind].set(c, [w]);
      const all = gridAny.get(c); if (all) all.push(w); else gridAny.set(c, [w]);
    }

    // 3. LEAN: a free particle picks one well that no other particle has picked: the nearest that asks for its own
    //    colour, and if there is none, the nearest of any colour. It turns to that colour on the way.
    // 5. FIRST WHAT EXISTS: what is already free on the canvas picks before the ether gives anything.
    //    TAKE: a free particle with no well left to pick, the ether takes back.
    //    (NOT ALL IN ONE STEP, if "pickAtOnce" is set. At a change of scene every particle is free at once, and all 48,000
    //     picking in one step held the picture still for a fifth of a second. With it set, so many pick at each step and
    //     the rest at the steps after, in the same order; and the ether gives nothing until every one has had its turn, so
    //     "first what exists" holds as before. A particle may wait a few steps to pick; it never waits to be shown.)
    let p = S.picking, done = 0;
    for (; p < CAP && done < N.pickAtOnce; p++) {
      if (SHOWN[p] <= 0 || WELL[p] >= 0 || SPENT[p]) continue;
      done++;
      let w = nearest(p, KIND[p]);
      if (w < 0) { w = nearestOfAny(p); if (w >= 0) turnTo(p, WKIND[w]); }
      if (w >= 0) pick(p, w); else unneeded(p);
    }
    S.picking = p < CAP ? p : 0;
    if (S.picking) { S.stale = true; return; }      // the rest pick at the next step, before the ether gives anything

    // 5. GIVE: a well still left that nothing has picked, the ether supplies: one particle of its colour, out of
    //    nothing, close to the well that asked for it.
    for (let kind = 0; kind < kinds.length; kind++) {
      const left = open[kind].filter(w => PICKW[w] < 0);
      for (let n = Math.ceil(left.length * N.giveShare); n > 0; n--) {
        const w = left[Math.floor(random() * left.length)]; if (PICKW[w] >= 0) continue;
        let x, y, z; do { x = random() * 2 - 1; y = random() * 2 - 1; z = random() * 2 - 1; } while (x * x + y * y + z * z > 1);
        const p = appear(kind, WX[w] + x * N.nearby, WY[w] + y * N.nearby, WZ[w] + z * N.nearby, 1, 0);      // there, and not yet seen
        if (p < 0) break;      // no room for another just now: the place waits, and is supplied when there is
        FROM_ETHER[p] = 1; pick(p, w);
      }
    }
    S.stale = false;
  }

  function step(dt) {
    // (No time, no step. With none gone by, how fast a place is moving cannot be told: it came out as not a number, and
    //  spoiled every particle it carried.)
    if (!(dt > 0)) return;
    S.time += dt; S.swung += dt * swinging; S.steps++;
    for (const name in S.entities) { const f = S.entities[name]; for (let k = 0; k < f.turns.length; k++) f.turns[k] += f.paces[k] * dt * swinging; }
    S.pastAt = (S.pastAt + 1) % PAST_STEPS; S.pastWhen[S.pastAt] = S.time; const pastAt = S.pastAt * 3;

    if (S.follows && S.time >= S.followsAt - dt / 2) { const next = S.follows; showing(() => show(next)); }      // (the scene that follows this one, when its time has come: to the nearest step)
    const moved = carry();      // 9. ENTITIES: each is taken on its way, and what is in it with it

    runLines(dt);      // 6. ARROWS
    swingPlaces(dt);      // 8. SWING
    if (S.stale || ++S.tick % N.lookEvery === 0) look();
    moveParticles(dt, moved, pastAt);      // 3. ATTRACTION, and all that a particle does
  }

  // THE THREE PARTS OF A STEP, in the order "step" takes them: places that run along lines; places that swing; and the particles.
  function runLines(dt) {
    // ---------------------------------------------------------------
    // 6. ARROWS: where things run.
    //    A shape may have an arrow, with a speed. Its points travel
    //    along it, carrying the particles that picked them. A point
    //    that passes the arrow's head starts again at its tail; what
    //    it carried is let go there, spent, and the ether takes it
    //    back. (A whole shape travels the same way: its points are
    //    bunched together on the arrow and keep their places.)
    // ---------------------------------------------------------------
    for (let w = 0; w < S.count; w++) {
      const shape = S.shapes[WSHAPE[w]]; if (!shape.arrow) continue;
      // Speed is distance along the arrow, wherever on it a point is. So how far along it moves (from 0 to 1) depends on
      // how much path there is just there: through a tight curl a point covers less of the arrow, not more ground.
      // (HOW MUCH LINE THERE IS JUST THERE is measured for each place every few steps, and kept (WSTRETCH); and at once
      //  when it starts again somewhere else. It changes slowly, and measuring it meant asking the shape where a point a
      //  little farther on would be: one or two more askings for every place on a line, at every step.
      //  It is IN THE ENTITY'S OWN MEASURE, as an arrow's speed is: what runs in an entity runs inside it, and the size
      //  the entity is on the page does not come into it. Kept in the page's measure, it was up to six steps old while
      //  an entity grew, and its paint ran faster than was asked. Astra, reviewing, 22 November.)
      const spot = WSEED[w], here = WU[w], size = shape.in.size * spreadOf(shape.in, shape.in.z); let stretch = WSTRETCH[w];      // ("size": how big its entity is in space)
      if (!(stretch > 0) || (S.steps + w) % MEASURE_EVERY === 0) { const ahead = Math.min(1, here + 0.002);
        if (shape.arrow.line) {                  // a whole shape travelling: measured on the line itself, so that all of it keeps step round a bend
          spot[0] = here; const a = shape.arrow.line(spot); spot[0] = ahead; const b = shape.arrow.line(spot);
          stretch = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) / (ahead - here || 1) || shape.length;
        } else {
          let fx = WX[w], fy = WY[w], fz = WZ[w];
          if (shape.swing) { spot[0] = here; const now = where(shape, spot, S.swung); fx = now[0]; fy = now[1]; fz = now[2]; }      // a point that also swings: measure the path alone
          spot[0] = ahead;
          const next = where(shape, spot, S.swung); stretch = Math.hypot(next[0] - fx, next[1] - fy, next[2] - fz) / size / (ahead - here || 1) || shape.length;
        }
        WSTRETCH[w] = stretch; }
      const moved = shape.arrow.speed * pace / Math.max(stretch, shape.length * 0.2) * dt; let u = here + moved, around = false;
      // FORK: at the end of its line a point may pass on to another line, if the arrow forks; if not, it has come to the head.
      // WHEN A POINT HAS RUN ITS COURSE. One rule, said once:
      //   its course is as far as the arrow's head, or less if the arrow says how far its points run ("run", a share
      //   of the line);
      //   at the head, if the arrow forks there, it may pass on to another line, with what it carries;
      //   if not, it STARTS AGAIN: at the arrow's tail, or where the shape says ("again"). What it carried is let go.
      // Craig, 21 November, of a spiral whose start grew fat: "it's still gravitating towards ... a well that is in the
      // beginning ... all we need to do is find random places ... on that spiral and just place it there."
      //   (A painted line is not the same all along: a galaxy's arm is dense and wide at the heart and thin at the tip.
      //    Every point started again at the tail, as itself; so the heart's dense paint came round and entered at the
      //    tip, and the start of the line filled with the look of its end.)
      // (A point that a particle is still on its way to does not stop short of the head: it waits for it.)
      const A = shape.arrow, awaited = PICKW[w] >= 0 && LONG[PICKW[w]] > 0;
      if (u >= 1 || (u >= WEND[w] && !awaited)) {
        if (u >= 1 && A.pass && A.pass(spot, random)) { u -= 1; WSTRETCH[w] = 0; }      // FORK: it passes on (and is on another line: to be measured again)
        else { around = true; if (A.again) { A.again(spot, random); u = spot[0]; } else u = u >= 1 ? u - 1 : 0; WEND[w] = u + (A.run || 1); } }
      WU[w] = u; WSEED[w][0] = u; if (around) WSTRETCH[w] = 0;
      if (A.pass || A.again) {                 // the line it is now on, or the place it has started again at, may ask for another colour: what it carries turns to it
        const kind = kindCalled(shape.of(WSEED[w]));
        if (kind !== WKIND[w]) { WKIND[w] = kind; const p = PICKW[w]; if (p >= 0 && !around) turnTo(p, kind); }
      }
      const at = where(shape, WSEED[w], S.swung);
      WVX[w] = around ? 0 : (at[0] - WX[w]) / dt; WVY[w] = around ? 0 : (at[1] - WY[w]) / dt; WVZ[w] = around ? 0 : (at[2] - WZ[w]) / dt;
      WX[w] = at[0]; WY[w] = at[1]; WZ[w] = at[2]; WBACK[w] = at[3];
      if (!around) continue;
      const let_go = p => { if (p >= 0) { if (isIn(p, w)) leaves(p, shape.in); freed(p); SPENT[p] = 1; } };
      let_go(PICKW[w]); PICKW[w] = -1;
    }

  }

  function swingPlaces(dt) {
    // ---------------------------------------------------------------
    // 8. SWING: how a thing moves itself.
    //    A shape may say that some of its points swing about a line, at
    //    a pace: a wing about a shoulder. The game only asks the shape
    //    where each point is now. The point's own motion carries its
    //    particle, as an arrow's does.
    // ---------------------------------------------------------------
    for (let w = 0; w < S.count; w++) {
      const shape = S.shapes[WSHAPE[w]]; if (!shape.swing || shape.arrow) continue;      // with an arrow, it was moved above
      const at = where(shape, WSEED[w], S.swung);
      WVX[w] = (at[0] - WX[w]) / dt; WVY[w] = (at[1] - WY[w]) / dt; WVZ[w] = (at[2] - WZ[w]) / dt;
      WX[w] = at[0]; WY[w] = at[1]; WZ[w] = at[2]; WBACK[w] = at[3];
    }

  }

  // ("moved": the entities this step has moved, from "carry". "pastAt": where in each particle's past this step is kept.)
  function moveParticles(dt, moved, pastAt) {
    // (How much of the way a thing that is "evened out" goes toward where it should be, in this step. Said as a time,
    //  so that it is the same at any number of steps a second. It was a share of the way at each step: at half as
    //  many steps a second, twice as slow.)
    const evened = 1 - Math.exp(-dt / EVEN);
    { const tw = S.time * N.wanderPace; for (let j = 0; j < 6; j++) { ROAM_S[j] = Math.sin(tw * ROAM_RATE[j]); ROAM_C[j] = Math.cos(tw * ROAM_RATE[j]); } }      // (see ROAMING)
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const w = WELL[p]; let ax, ay, az;
      if (TURN[p] > 0 && !(LONG[p] > 0)) TURN[p] = Math.max(0, TURN[p] - dt / N.shift);      // (on a journey it turns colour as it goes: see PATH)

      if (w >= 0) {
        // ---------------------------------------------------------------
        // 3. ATTRACT: a particle is drawn toward the well it picked. The
        //    longer it has been heading there, the more strongly it is
        //    drawn. Nothing else moves it, apart from a little drag,
        //    measured against the well's own motion, so that it settles.
        //    WANDER: and once there it is never inert. It roams a little
        //    around the spot where it settled.
        //    (7: a less dense shape draws less strongly, and its
        //    particles settle farther out.)
        // ---------------------------------------------------------------
        const shape = S.shapes[WSHAPE[w]], o = w * 4, share = shape.in.scale, out = N.settle * closeness * shape.spread * share;      // (9: "share": what share of its own size its entity is shown at)
        const k = Math.min(N.most, N.start * (1 + N.grow * growth * TIME[p])) * shape.pull * strength, c = 2 * Math.sqrt(k) * N.damping;
        // WANDER: it never quite rests. The spot it settles at roams slowly around its well, each point's in its own way,
        // and farther for a less dense shape. (The parts of one point roam together, so they can still join.)
        const r = w * 12, roam = N.wander * wandering * shape.spread * share;
        const dx = WX[w] + WOFF[o] * out + roam * ((ROAM_S[0] * WROAM[r + 1] + ROAM_C[0] * WROAM[r]) + 0.6 * (ROAM_S[1] * WROAM[r + 3] + ROAM_C[1] * WROAM[r + 2])) - X[p];
        const dy = WY[w] + WOFF[o + 1] * out + roam * ((ROAM_C[2] * WROAM[r + 5] - ROAM_S[2] * WROAM[r + 4]) + 0.6 * (ROAM_S[3] * WROAM[r + 7] + ROAM_C[3] * WROAM[r + 6])) - Y[p];
        const dz = WZ[w] + WOFF[o + 2] * out + roam * ((ROAM_S[4] * WROAM[r + 9] + ROAM_C[4] * WROAM[r + 8]) + 0.6 * (ROAM_C[5] * WROAM[r + 11] - ROAM_S[5] * WROAM[r + 10])) - Z[p];
        const trails = shape.swing ? N.follow : 1;      // (8: a particle on a swinging point trails it a little)
        let lx = dx, ly = dy, lz = dz, kk = k, cc = c, dim = 1, left = 0;      // (left: on a journey, how far through the part of it that comes after it has left)
        let lvx = WVX[w] * trails, lvy = WVY[w] * trails, lvz = WVZ[w] * trails, riding = false; const onJourney = LONG[p] > 0;      // what its drag is measured against: its place's own motion
        if (LONG[p] > 0 && (GONE[p] += dt) < 0) {      // (PATH: it is waiting to set out. Nothing draws it; it goes on as it was going, and slows.)
          lx = ly = lz = 0; kk = 0; cc = N.freeDrag; lvx = lvy = lvz = 0;
        } else if (LONG[p] > 0) {      // (PATH, a trial: on a journey it is on its route. Where that is, is journey.at: a pure function of how far along it is.)
          const q = p * journey.ROOM, j = p * 2;
          // (It sets out with this step already gone: at no time gone it would stand still for one step.)
          if (!LEFT[p]) { leave(p, w); GONE[p] = dt; }
          // (Where its place is, is taken a little evened out: a place on an arrow does not move by quite the same amount at every step.)
          AIM[j] += (dx + X[p] - AIM[j]) * evened; AIM[j + 1] += (dy + Y[p] - AIM[j + 1]) * evened;
          let u = Math.min(1, GONE[p] / LONG[p]), e = journey.along(u, FROM[q + 13]);
          journey.at(FROM, q, e, AIM[j], AIM[j + 1], dz + Z[p], SPOT);
          lx = SPOT[0] - X[p]; ly = SPOT[1] - Y[p]; lz = SPOT[2] - Z[p];
          // ITS OWN CLOCK RUNS SLOW WHERE ITS ROUTE WOULD BE TOO FAST. If that is farther than it may go in one step, less
          // of this step's time has gone by for its journey; and where it is on its route is worked out again for that time.
          // So it is on its route, not on a straight line toward where its route has got to.
          //   (Its clock used to run on regardless. It fell behind its route, chased it at the limit, and when it caught up
          //    its speed dropped in one step. Two ways were tried first, in the route itself: more time for a far journey
          //    (some took 36 seconds), and a straighter route (a sixth still ran long). Then the clock was turned back but
          //    the particle put part-way along the straight line; and a journey that was held on its last step was ended
          //    before its clock was put right, and stopped short. Both found by Astra, reviewing.)
          const asked = Math.sqrt(lx * lx + ly * ly + lz * lz) / dt;
          if (asked > E.pathFastest) { GONE[p] -= dt * (1 - E.pathFastest / asked); u = Math.min(1, GONE[p] / LONG[p]); e = journey.along(u, FROM[q + 13]);
            journey.at(FROM, q, e, AIM[j], AIM[j + 1], dz + Z[p], SPOT); lx = SPOT[0] - X[p]; ly = SPOT[1] - Y[p]; lz = SPOT[2] - Z[p]; }
          dim = 1 - E.pathFade;      // (on its way it is seen this much: see SEEN, below)
          // (It turns colour over the journey, not where it stood.)
          // IT LEAVES AS IT WAS, AND ARRIVES AS IT WILL BE. Its size, how faint it is and its colour are those of the thing
          // it was in until it has left (the first of its way, "pathLeaves", over which it fades from sight); it takes
          // those of the thing it is going to over the rest of the way.
          //   (It took them from the moment it set out, most in the first quarter of the way. The boat leaving the book
          //    is drawn at 0.57 of her dots' size: those given places in the tree were 0.66 in a tenth of a second and
          //    0.88 in six tenths, in plain sight. Craig, 23 November: "it looks like the particle sizes change ... they
          //    should just fade out.")
          //   ("Has left" is that it is as far out of sight as the journey takes it.)
          left = SEEN[p] <= dim ? e : 0;
          if (TURN[p] > 0) TURN[p] = Math.max(0.001, 1 - left);
          if (u >= 1) { LONG[p] = 0; TIME[p] = 2; TURN[p] = 0; if (!FROM_ETHER[p]) JOINS[p] = 1; }      // (its journey over, it is in the entity when this step is done)
          riding = true;
        } else if (moved && (FROM_ETHER[p] || JOINS[p])) {
          // (9: IT IS NOT IN ITS ENTITY YET: still coming in from the ether, or in it only when this step is done. To it
          //  its place is a place on the page, moving as the entity carries it; and what slows it is measured against that.)
          const f = shape.in, m = moved.get(f);
          if (m) { const far = spreadOf(f, WZ[w]), zWas = m[2] + (WZ[w] - f.z) / m[3], farWas = spreadOf(f, zWas);      // (where its place was before this step carried it)
            lvx += (WX[w] - (m[0] + (WX[w] / far - f.x) / m[3]) * farWas) / dt; lvy += (WY[w] - (m[1] + (WY[w] / far - f.y) / m[3]) * farWas) / dt; lvz += (WZ[w] - zWas) / dt; }
        }
        RUNS[p] = shape.arrow || onJourney ? 1 : 0;      // (for the drawing: a stroke is drawn out only for what moves on a path)
        ROAM[p] = RUNS[p] ? 0 : ROAM[p] + (Math.sqrt((VX[p] - WVX[w]) ** 2 + (VY[p] - WVY[w]) ** 2 + (VZ[p] - WVZ[w]) ** 2) - ROAM[p]) * Math.min(1, dt * 2);      // (and how much one that is held is roaming)
        ax = kk * lx - cc * (VX[p] - lvx); ay = kk * ly - cc * (VY[p] - lvy); az = kk * lz - cc * (VZ[p] - lvz);
        // ON A JOURNEY THE PARTICLE IS ON ITS CURVE, not chasing a spot that is. (21 November. It used to be drawn after
        // the leading spot by a stiff pull, "as a particle follows a point an arrow carries". But whatever chases, lags and
        // is jolted: whenever the spot set out at another speed than the particle had, the particle was snatched up to
        // it in a few steps. In the gust, where they set out one after another for seconds, that was jolt after jolt.
        // Craig: "it's just absolutely glitching ... I sense something deeper." The curve already begins where the
        // particle is, the way it is going, at the speed it has. So the particle is simply put on it: the pull on it is
        // whatever takes it to the curve's next place, and its speed and its bend are the curve's own.)
        // (A LAST GUARD. Its route can still leap, when its place does: a place on an arrow that forks goes to another line
        //  at once. Put exactly on a route that leaps, a particle was thrown across the scene. So it never goes more than
        //  half as fast again as the top speed in one step; it falls behind such a route, and catches it up.)
        if (riding) { const asked = Math.sqrt(lx * lx + ly * ly + lz * lz) / dt, most = 1.5 * E.pathFastest, by = asked > most ? most / asked : 1;
          ax = (lx * by / dt - VX[p]) / dt; ay = (ly * by / dt - VY[p]) / dt; az = (lz * by / dt - VZ[p]) / dt; }
        TIME[p] += dt;
        // HOW FAINT IT IS comes to what its shape says by degrees: over its journey, if it is on one; over a moment, if it
        // is in place. (One not yet seen is simply as its shape says.)
        //   (In place it was set at once. A sky that the next scene says is denser, and so less faint, had 7,665 dots go
        //    from 0.78 to full strength in one step. Astra, 22 November; it is one of Craig's two flashes.)
        FAINT[p] = LONG[p] > 0 ? (left > 0 ? FAINT[p] + (shape.faint - FAINT[p]) * Math.min(1, 4 * dt / LONG[p]) : FAINT[p]) : SEEN[p] < 0.05 ? shape.faint : FAINT[p] + (shape.faint - FAINT[p]) * Math.min(1, dt / N.moment);
        // HOW MUCH IT IS PAINT IN TRANSIT. The dots know this, and say it; the drawing only draws by it (paint in transit
        // gives no more light than it did at rest: draw-card.js). It comes and goes over a moment ("moment"), so that nothing
        // about how a dot is drawn changes at a stroke when it sets out or arrives.
        //   (The drawing worked it out for itself, from whether a dot was on a journey: yes or no. A wave's stroke was at
        //    full strength, then at a fifth of it the moment it set out; and paint arriving on a wave came to full
        //    strength in one picture. Craig, 22 November: "the pills are kind of coming in, kind of chunking a little
        //    bit. There's no transparency fading in or fading out.")
        // (It goes toward what it should be, by no more than a step's share of a moment: whatever ends a journey, and
        //  however suddenly, how a dot is drawn does not change at a stroke.)
        { const should = LONG[p] > 0 && GONE[p] > 0 ? Math.min(1, (LONG[p] - GONE[p]) / N.moment) : 0, by = dt / N.moment; TRAVELS[p] += Math.max(-by, Math.min(by, should - TRAVELS[p])); }
        BACK[p] += (WBACK[w] - BACK[p]) * Math.min(1, dt / N.moment);      // (what it is painted behind: it comes to its place's over a moment)
        // (And its size, the same way: over the part of a journey after it has left. Paint given a place with no journey
        //  to make comes to it over a moment; after that it is its thing's share exactly, as its thing grows or shrinks.)
        SCALE[p] = LONG[p] > 0 ? (left > 0 ? SCALE[p] + (share - SCALE[p]) * Math.min(1, 4 * dt / LONG[p]) : SCALE[p]) : TIME[p] < N.moment ? SCALE[p] + (share - SCALE[p]) * Math.min(1, 4 * dt / N.moment) : share;
        const away = Math.sqrt(dx * dx + dy * dy + dz * dz);
        ARRIVED[p] = away < N.reach ? 1 : 0;       // 2. FULL: a well is full when the particle that picked it has reached it
        // 5. SEEN ONLY WHEN IT IS THERE. New paint from the ether is not seen until it has arrived at its place, and then
        //    comes up where it is. Paint on a journey is seen as much as the journey leaves of it ("dim"), and comes up the
        //    same way when the journey is over. (If the game's "sight" is set, any other is seen only within that of its
        //    place, and not at all at twice that.) This is the one place that decides it. It changes only what is seen,
        //    never where a particle goes.
        //      (New paint was seen as it neared, from half the way in: with a whole scene of it arriving, the picture was
        //       all dots drifting into place. Craig, 22 November: "once they fade into position, they should fade in.")
        const want = FROM_ETHER[p] ? 0 : (N.sight > 0 ? Math.max(0, Math.min(1, 2 - away / N.sight)) : 1) * dim;
        seenToward(p, want, dt, E.pathLeaves);
        // (ARRIVAL IS CERTAIN. New paint has arrived when it is that near, or has had long enough to be ("settles"),
        //  whichever is first. A place that is moving, or holds its paint loosely, may never have it "that near": such
        //  paint was never counted as arrived, and since paint is seen only when it is there, was never seen.)
        if ((ARRIVED[p] || TIME[p] >= N.settles) && FROM_ETHER[p]) { FROM_ETHER[p] = 0; if (!(LONG[p] > 0)) JOINS[p] = 1; }
        if (SHOWN[p] < 1) SHOWN[p] = Math.min(1, SHOWN[p] + dt);      // one the ether was taking back, that found a well after all
      } else {
        // (WAITS: at a change of scene every particle is let go at once, and then each waits a few steps for its turn to pick
        //  its new place. While it waits it is not treated as loose: it goes on as it was going, hardly slowed, and is still
        //  what it was to the drawing, a stroke if it was a stroke. Treated as loose, every stroke in the picture shrank to
        //  a dot at the click and grew again a moment later: the picture lost a third of its brightness in four pictures.
        //  Craig: "there's still a little bit of a flash as soon as I click an item to transition; it just jerks a little bit.")
        TRAVELS[p] = Math.max(0, TRAVELS[p] - dt / N.moment);
        if (WAITS[p]) { const hold = N.freeDrag * 0.15; ax = -hold * VX[p]; ay = -hold * VY[p]; az = -hold * VZ[p]; }
        // (One the ether is taking back is slowed, and is still what it was to the drawing while it goes: a stroke fades out
        //  as a stroke, shortening as it slows. Made a dot at once, a quarter of the picture's strokes snapped to dots
        //  together a moment after a change, when they found there was no place left for them.)
        else { ax = -N.freeDrag * VX[p]; ay = -N.freeDrag * VY[p]; az = -N.freeDrag * VZ[p]; if (!GOING[p] && !SPENT[p]) { RUNS[p] = 0; ROAM[p] = 1; } }      // (free: on no path, and loose in space)
        if (SPENT[p] || GOING[p]) {
          // 5. TAKE: the ether takes it back. It fades, at its own pace.
          //    It LEAVES, as any paint leaves the place it was: it goes out of sight (see SEEN). When it is out of sight
          //    it is gone. (A way of going that says its own time takes that, each particle at its own pace.)
          seenToward(p, 0, dt, E.fadeSeconds > 0 ? E.fadeSeconds * PACE[p] : E.pathLeaves);
          if (SEEN[p] <= 0) { SHOWN[p] = 0; continue; }
        }
      }
      AX[p] += (ax - AX[p]) * 0.35; AY[p] += (ay - AY[p]) * 0.35; AZ[p] += (az - AZ[p]) * 0.35;
      VX[p] += ax * dt; VY[p] += ay * dt; VZ[p] += az * dt;
      X[p] += VX[p] * dt; Y[p] += VY[p] * dt; Z[p] += VZ[p] * dt;
      if (JOINS[p]) { JOINS[p] = 0; joins(p, frameOf(w)); }      // (9: it came into its entity in this step)
      { const o = p * PAST_STEPS * 3 + pastAt; PAST[o] = X[p]; PAST[o + 1] = Y[p]; PAST[o + 2] = Z[p]; }      // where it has been (see PAST)
    }
  }

  function tally() {
    let alive = 0, full = 0;
    for (let p = 0; p < CAP; p++) if (SHOWN[p] > 0) alive++;
    for (let w = 0; w < S.count; w++) if (PICKW[w] >= 0 && ARRIVED[PICKW[w]]) full++;
    return {
      points: S.count, full, particles: alive, kept: S.kept, stood: S.stood,      // kept: how many particles stayed with their shape at the last change
      shapes: S.shapes.map(s => ({ name: s.name, density: s.density, space: s.space, wanted: Math.round(s.wanted), points: s.points })),
    };
  }

  // SAVE AND LOAD. Since the state is all the game remembers, a copy of it is the game at that moment: put back (into
  // this game or another one made the same and shown the same scene), it goes on exactly as it would have. This is how
  // a moment can be kept and played again. What was asked for goes with it, so that it can be put back as it was: the
  // wind of the change going on, the settings, the dials; and which scene it is of, by its shapes' names and sizes, so
  // that it cannot be put back into another. (The shapes themselves are not copied: show the scene, then load.)
  // A STROKE IS WHERE A PARTICLE HAS JUST BEEN: back through its last steps (PAST: twenty of them), and no further than
  // half a second. It is the dots' to say, and every drawing asks: "stroke(p, most)" gives how long particle p's stroke
  // is, no longer than "most"; and leaves in "strokeAt" the place half way back along it (x, y, z) and the place at
  // its end (x, y, z). The stroke begins where the particle is.
  //   (Each drawing walked back through the past by itself, in three places. Now it is said once, here.)
  //   (NOT PUT RIGHT: twenty steps is a third of a second at 60 steps a second and a sixth at 120, so the same motion
  //    draws a stroke half as long on a faster screen. Astra, 22 November. It was made a length of time the same day,
  //    and longer for slowed water; Craig: "that's actually incorrect ... kind of like inchworms almost", and: "My
  //    thinking was that it was a function of drag and velocity." Brought back to this. See particle-studio.md.)
  const TAIL = 0.5;
  const strokeAt = new Float32Array(6), WAY = new Float32Array((PAST_STEPS + 1) * 4);      // (WAY: the places back along it, each with how far along it is)
  function stroke(p, most) {
    const base = p * PAST_STEPS * 3, now = S.time; let n = 0, came = 0, px = X[p], py = Y[p], pz = Z[p], before = 0;
    for (let k = 0; k < PAST_STEPS && came < most; k++) { const s = (S.pastAt - k + PAST_STEPS) % PAST_STEPS, age = now - S.pastWhen[s]; if (age > TAIL) break; if (!(age > before) && k > 0) continue;
      let qx = PAST[base + s * 3], qy = PAST[base + s * 3 + 1], qz = PAST[base + s * 3 + 2];
      let d = Math.hypot(qx - px, qy - py, qz - pz);
      if (came + d > most) { const f = d > 0 ? (most - came) / d : 0; qx = px + (qx - px) * f; qy = py + (qy - py) * f; qz = pz + (qz - pz) * f; d = most - came; }
      came += d; WAY[n * 4] = qx; WAY[n * 4 + 1] = qy; WAY[n * 4 + 2] = qz; WAY[n * 4 + 3] = came; n++; px = qx; py = qy; pz = qz; before = age; }
    strokeAt[0] = strokeAt[3] = X[p]; strokeAt[1] = strokeAt[4] = Y[p]; strokeAt[2] = strokeAt[5] = Z[p]; if (!n) return 0;
    strokeAt[3] = px; strokeAt[4] = py; strokeAt[5] = pz;
    px = X[p]; py = Y[p]; pz = Z[p]; let gone = 0;
    for (let k = 0; k < n; k++) { const to = WAY[k * 4 + 3]; if (to >= came / 2) { const f = to > gone ? (came / 2 - gone) / (to - gone) : 0;
        strokeAt[0] = px + (WAY[k * 4] - px) * f; strokeAt[1] = py + (WAY[k * 4 + 1] - py) * f; strokeAt[2] = pz + (WAY[k * 4 + 2] - pz) * f; break; }
      gone = to; px = WAY[k * 4]; py = WAY[k * 4 + 1]; pz = WAY[k * 4 + 2]; }
    return came;
  }

  // TUNE: any of the game's numbers (NUMBERS, above), by name, while it plays. A DIAL is another thing: it multiplies
  // something over the whole scene (pace, strength, growth, thickness, wandering, closeness, amount, swinging), and is
  // set by its own name. Two numbers decide how much room the game was made with, and cannot be turned after.
  //   (Anything at all could be written in: a name there is no number of, and "budget", which then let a scene ask for
  //    places there was no room to fill. And two numbers had a second copy that the game went by. Astra, 22 November.)
  function tune(changes) { for (const k in changes) { if (k === 'budget' || k === 'spare') throw new Error(k + ' is settled when the game is made'); if (!(k in NUMBERS)) throw new Error('The game has no number called ' + k); }
    Object.assign(N, changes); }

  const MEASURES = ['density', 'spread', 'pull', 'faint', 'space', 'wanted'];      // what a shape measures when it is shown (7): part of a moment
  const NUMBERS_OF_STATE = ['time', 'swung', 'tick', 'steps', 'share', 'seed', 'stale', 'picking', 'kept', 'stood', 'nextFree', 'count', 'pastAt', 'followsAt'];
  const sceneNow = () => S.shapes.map(s => [s.id ?? s.name ?? '', s.entity, s.form ?? '', s.inside ?? '', s.points].join(':')).join('|');
  function save() {
    const saved = { particles: {}, places: {}, entities: Object.fromEntries(Object.entries(S.entities).map(([name, f]) => [name, { ...f, paces: f.paces.slice(), turns: f.turns.slice() }])), scene: sceneNow(), wind: S.wind, settings: { ...N }, dials: { pace, strength, growth, thickness, wandering, closeness, amount, swinging } };
    for (const k of NUMBERS_OF_STATE) saved[k] = S[k]; saved.follows = S.follows; saved.measures = S.shapes.map(s => MEASURES.map(k => s[k]));      // (and the scene that is to follow: the scene itself, as the shapes are themselves and not copies)
    saved.pastWhen = S.pastWhen.slice(); for (const k in S.particles) saved.particles[k] = S.particles[k].slice();
    for (const k in S.places) saved.places[k] = k === 'WSEED' ? S.places[k].map(spot => spot.slice()) : S.places[k].slice();
    return saved;
  }
  function load(saved) {
    if (saved.scene !== sceneNow()) throw new Error('What was saved is of another scene: show the scene it was saved in first');
    Object.assign(N, saved.settings); ({ pace, strength, growth, thickness, wandering, closeness, amount, swinging } = saved.dials);
    S.wind = saved.wind; E = S.wind ? Object.assign(Object.create(N), S.wind) : N;
    for (const k of NUMBERS_OF_STATE) S[k] = saved[k]; S.follows = saved.follows || null;
    // (What each shape measures, how dense and faint and closely held, was worked out when the scene was shown, under the
    //  dials of that time. The moment brings those measures themselves: not what this game measured, nor what the dials
    //  it brings would measure now.
    //  Astra, 22 November: saved at half the thickness and twice the amount, it loaded and went on otherwise. Then, the
    //  shapes measured again under the dials brought: and a dial turned AFTER the scene was shown, and before saving, made
    //  it go on otherwise the other way.)
    if (saved.measures) S.shapes.forEach((s, index) => MEASURES.forEach((k, n) => { s[k] = saved.measures[index][n]; }));
    S.pastWhen.set(saved.pastWhen); for (const k in S.particles) S.particles[k].set(saved.particles[k]);
    for (const k in S.places) S.places[k] = k === 'WSEED' ? saved.places[k].map(spot => spot.slice()) : saved.places[k].slice();
    for (const name in S.entities) { const f = (saved.entities || {})[name]; if (f) Object.assign(S.entities[name], f, { paces: f.paces.slice(), turns: f.turns.slice() }); }      // (into the frames the shapes are in)
    hold();
  }

  return {
    save, load, fits,
    show, step, stroke, strokeAt, tally, kinds, kindCalled, CAP, PAST_STEPS, get time() { return S.time; },      // (time: the game's own clock, in seconds)
    get state() { return S; },      // all that the game remembers (see THE STATE). For looking: only "show" and "step" change it.
    particles: { X, Y, Z, VX, VY, VZ, AX, AY, AZ, KIND, SHOWN, FAINT, SCALE, TRAVELS, BACK, SEEN, WAS, TURN, RUNS, ROAM, WELL, PAST },
    // WHICH POINT OF WHICH SHAPE EACH PARTICLE HOLDS, for a drawing that wants to ask the shape something about that point
    // (WELL[p] is the point, or -1; shapeOf[point] is its shape's place in "shapes"; spotOf[point] is what the shape's own
    // "spot" gave for it). The game knows nothing of what is asked. (It used to carry such things itself, one array for
    // each: on 21 November a stroke's whole brush went through it packed into one number. Craig: "tell me if I have a
    // sense that some of this is really bolted on". It was.)
    get held() { return { shapes: S.shapes, shapeOf: WSHAPE, spotOf: WSEED }; },
    set pace(v) { pace = v; }, set strength(v) { strength = v; }, set growth(v) { growth = v; },
    set thickness(v) { thickness = v; }, set wandering(v) { wandering = v; }, set closeness(v) { closeness = v; }, set amount(v) { amount = v; }, set swinging(v) { swinging = v; }, set showing(f) { showing = f; }, tune, get numbers() { return E; }, 
  };
}


return { createGame, NUMBERS, journey };
})();

// ---------------------------------------------------------------- layers.js
const { layersFile } = (() => {
/* ============================================================
   A SCENE AS PAINTED LAYERS  (a trial, 21 November)

   Craig: "There are canvases ... that we paint to. Then we send
   back on the z-axis. The whole panels can move from left to
   right." A scene here is a list of layers, like the flats of a
   toy theatre. Each layer is one painting, set at a distance.
   The whole of it may move, and its particles may run along
   arrows drawn on it.

   What a layer says:
     id, label   as for any shape
     painting    its dots: { width, height, painted, palette, x, y, c }
                 (written by demos/layers/tools/paintings-to-dots.py)
     only        the name of one of the painting's parts: the layer is
                 that part alone. So one painting of a tree can be a
                 trunk on one layer and each cloud of its leaves on
                 another, each at its own depth.
     depth       how far back it is. 0 is the middle of the scene;
                 more is farther, less is nearer.
     lies        IT LIES BACK, like ground: { far, near }. The top of the
                 painting is at the depth "far" and the bottom at
                 "near", and it slopes evenly between. Craig, of the
                 river: "it needs to flow from a Z index." A river on
                 a layer that lies back runs from far off to the
                 front, not only down the page.
     tilted      IT IS TILTED IN SPACE: { pitch, yaw }, turned about its
                 own middle. Craig: "3D this time." A layer that lies
                 back still looks as painted from the front; a tilted
                 one does not, it is seen at its angle, like a disc.
     bulge       it is thick in the middle: { size, amount }, both
                 as shares of its width. A galaxy's heart.
     under       the id of another layer, or several. IT MAKES WAY: where
                 that layer's paint is, this one sinks to just behind
                 it. A hill parts for a river so.
     swell       its middle is nearer than its sides, by this share of
                 its width: a rounded hill, where "lies" alone is a
                 sloping board. (A trial.)
     stroke      from 0 to 1 (a trial). ITS STILL DOTS SLIDE ALONG THE
                 WAY THE BRUSH WENT, a little, to and fro. Craig: "if
                 they're going to move ... we should be having those
                 dots follow a little path instead of just kind of
                 like floating around. Otherwise, it doesn't look
                 like brush strokes." Dots near one another slide
                 together, so it passes over the paint like a breath.
                 A scene may say it for all its layers.
     size        how large it is painted on the scene: 1 fills the
                 scene's width. (1 if not given)
     at          where its middle is, [x, y]. ([0, 0] if not given)
     density     how present it is, as for any shape. (2 if not given)
     slide       the whole layer slides sideways at this speed; to
                 the right if more than 0, to the left if less. What
                 leaves one side comes in at the other.
     across      how wide the stretch is that it slides over. (Its
                 own width, or a little more than the scene's,
                 whichever is more: so the join is out of sight.)
     runs        EACH DOT RUNS A SHORT ARROW OF ITS OWN: { by: [x, y],
                 speed }. From its place it goes "by" that much, is
                 let go, and its point starts again (rule 6), each
                 at its own moment. Nothing new: but a very short run
                 makes a star come and go, and a long slow one makes
                 a speck rise.
     loose       it is not held closely. A layer is "tight" unless it
                 says this; a loose one of low density is faint, few
                 and far-wandering, as rule 7 makes it: mist.
     swing       it swings to and fro (rule 8): { about: [x, y] in the
                 painting, from 0 to 1; angle; pace; and, if wanted,
                 phase and lag as in rule 8 }. All of it turns together
                 about that place. Or A PART OF IT swings: give "part",
                 the name of one of the painting's parts, and only that
                 part turns. Several may be given, as a list: a bird's
                 two wings, each about its own shoulder. (Which dots
                 are which part is said by the doodle: see
                 paintings-to-dots.py, --parts.)
     arrows      ARROWS DRAWN ON THE PAINTING. Craig: "I want the
                 particles to move on the wave ... swirly arrows
                 with particles going in the direction." A list of
                 { path, speed, reach }. "path" is the drawn line,
                 [[x, y], ...] in the painting, from 0 to 1. The
                 layer's dots within "reach" of the line (a share
                 of the painting's width; all of them if not given)
                 run along it, each keeping its place across the
                 stream, which is as wide at each place as it was
                 painted there. A
                 dot belongs to the nearest arrow that reaches it;
                 one that no arrow reaches stays where it is.
                 "swirl": { at: [x, y], size, turns, inward } may be
                 given in place of a path: a spiral.
                 "vary", from 0 to 1 (a trial): each particle runs
                 a little faster or slower, and drifts a little, by
                 its own measure. "yoyo", a number of seconds (a
                 trial): the flow goes one way and then comes back.
                 "run", a share of the line (a trial): a dot runs
                 so far and then starts again as another dot of the
                 painting, taken by chance, where that one was
                 painted. So the painting keeps its own shape while
                 its strokes run. Without it every dot starts again
                 at the start of the line, and the start fills with
                 what was painted at the end.

     versions,   A THING WITH VERSIONS. "versions": { name: { ... }, ... },
     as          each a picture of the same thing, saying anything a
                 layer may say (its painting, what swings). "as" names
                 the one shown; left out, the first. Shown as another
                 version, it keeps its id and so its particles, which
                 go to their places in the new picture.
     faces       'left' or 'right': which way it faces. Its picture is
                 taken to face right, unless it says "painted": 'left'.
     on          the id of another layer: IT STANDS ON THAT ONE. Its depth
                 is the depth the other has where this one's foot is,
                 and a little nearer, so it is in front of the other
                 there and behind what of the other is nearer us. A
                 boat on a river that lies back. "foot": how far down
                 its own picture its foot is (0.8 if not said).
     still       true: what would swing is held at rest. (A pause,
                 without another picture.)
     through     versions of itself it passes through on its way, in turn,
                 before the one it is shown as: see "scene", below.
     paint       its paint is its own: { size, as }. "size" is THE SIZE
                 IT IS ITSELF AT, and one thing follows from it two
                 ways. Its paint is counted there, so it is the same
                 particles whatever size it is shown (and never
                 thinned to make room in a full scene). And every
                 length inside it is written for there, so shown at
                 another size it is that share of itself in every
                 way: its strokes, its lag, its dabs. If "as" names
                 one of its versions, it has that version's amount of
                 paint in all of them. For a character, who should be
                 all there, and the same, from one scene to the next.
     entity      who it is, if that is not its id. A layer's id says
                 whose paint it takes: a layer with the id of one in
                 the scene before is handed that one's paint. Given
                 the id of something else altogether, it should say
                 who it really is: then the paint is handed over from
                 the one entity to the other, and journeys there by
                 the wind. (A mountain's paint becomes a wave.)
     arc         true: when it goes from one place to another it goes
                 on a low arc, as a bird flies. (Without, level, as a
                 boat goes on water.)
     takes       how long its move to where a scene has it may take,
                 in seconds. (Without, by how far it is.)

   Nothing here is a rule of the game. A layer becomes ordinary
   shapes: its sliding, its running and each of its arrows is an
   arrow (rule 6), and its swinging is swing (rule 8). Two things are
   done for it that a shape does not do for itself:

     - A far layer is made LARGER by as much as distance makes it
       look smaller, so that seen from the front the scene is as
       it was painted. Only when the view tilts do layers part.
     - It says HOW MUCH SPACE IT TAKES UP: the paint on it, and
       not the canvas round the paint. (See "space" in game.js.)
   ============================================================ */
const layersFile = (() => {
  const EYE = 4.2;          // how far the view stands from the middle of the scene: the same number as in draw.js
  const THICK = 0.2;        // a painting has no thickness of its own; in counting its particles it is taken to be this thick
  const TAU = Math.PI * 2, STEPS = 240;

  // A colour's name. With a shared palette ("names", from share below) it is the shared colour that stands for the
  // painting's own; without one, each layer's colours are its own, named for the layer.
  const kind = (layer, c, names) => names ? names.get(layer.painting.palette[c]) : layer.id + '_' + c;
  // The universe for ONE scene by itself, every layer bringing its own colours. (For several scenes together, use share.)
  // (Every painting a layer may show: its own, or each of its versions'. A palette is made from all of them, so that a
  //  thing can be shown as any version of itself with the colours already there.)
  const paintingsOf = l => l.versions ? Object.values(l.versions).map(v => ({ ...l, ...v })) : [l];
  const universe = scene => Object.fromEntries(scene.layers.flatMap(paintingsOf).flatMap(l => l.painting.palette.map((color, c) => [kind(l, c), { color, label: (l.label || l.id) + ' ' + (c + 1) }])));

  // ONE PALETTE FOR EVERY SCENE. "The universe is a palette" (part 1). Left to itself each painting brings ten colours of
  // its own, and four scenes came to 314 colours; the engine was made for a few dozen. This reduces all of them to "many"
  // colours that every layer shares. It returns two things: the universe to give the game, and "names", which says for
  // each painting's colour which shared colour stands for it. Give "names" to shapes, below.
  function share(scenes, many = 40) {
    const hexes = [...new Set(scenes.flatMap(sc => sc.layers.flatMap(paintingsOf).flatMap(l => l.painting.palette)))], rgb = h => [1, 3, 5].map(n => parseInt(h.slice(n, n + 2), 16));
    const pts = hexes.map(rgb), far = (a, b) => 2 * (a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2 + 3 * (a[2] - b[2]) ** 2;      // green counts most to the eye
    let centres = [pts[0]];                                      // begin with colours as far from one another as can be found
    while (centres.length < Math.min(many, pts.length)) { let best = pts[0], most = -1; for (const p of pts) { const d = Math.min(...centres.map(c => far(p, c))); if (d > most) { most = d; best = p; } } centres.push(best); }
    const nearest = p => { let n = 0, least = Infinity; centres.forEach((c, i) => { const d = far(p, c); if (d < least) { least = d; n = i; } }); return n; };
    for (let round = 0; round < 8; round++) {                    // then each shared colour settles to the middle of those it stands for
      const sums = centres.map(() => [0, 0, 0, 0]); for (const p of pts) { const s = sums[nearest(p)]; s[0] += p[0]; s[1] += p[1]; s[2] += p[2]; s[3]++; }
      centres = centres.map((c, i) => sums[i][3] ? sums[i].slice(0, 3).map(v => v / sums[i][3]) : c); }
    return { names: new Map(hexes.map((h, i) => [h, 'colour_' + (nearest(pts[i]) + 1)])),
      universe: Object.fromEntries(centres.map((c, i) => ['colour_' + (i + 1), { color: '#' + c.map(v => Math.round(v).toString(16).padStart(2, '0')).join(''), label: 'colour ' + (i + 1) }])) };
  }

  // A drawn line, smoothed and measured: where it is at any share of its length, and which way it is going there.
  function line(points) {
    const at = t => { const n = points.length - 1, f = Math.max(0, Math.min(n - 1e-9, t * n)), i = Math.floor(f), u = f - i;      // a curve through every point (Catmull-Rom)
      const p0 = points[Math.max(0, i - 1)], p1 = points[i], p2 = points[i + 1], p3 = points[Math.min(n, i + 2)];
      return [0, 1].map(k => 0.5 * (2 * p1[k] + (p2[k] - p0[k]) * u + (2 * p0[k] - 5 * p1[k] + 4 * p2[k] - p3[k]) * u * u + (3 * p1[k] - p0[k] - 3 * p2[k] + p3[k]) * u * u * u)); };
    const pts = Array.from({ length: STEPS + 1 }, (_, i) => at(i / STEPS)), far = [0];
    for (let i = 1; i <= STEPS; i++) far.push(far[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
    const length = far[STEPS] || 1;
    // WHICH WAY IS "TO ONE SIDE" TURNS SMOOTHLY ALONG THE LINE. The line is kept as many short straight pieces. Which way is
    // sideways used to be each piece's own, so it turned all at once where two pieces met; and a dot riding beside the
    // line was swung round that corner in one step: a kick every five or six steps, half as fast again, for every dot on
    // every arrow that was not dead on its line. A particle chasing its place with a pull blurred the kicks; they came
    // out as "glitching" on 21 November, when a stroke began to be drawn from the pull on its particle. Now the way
    // sideways is worked out at each joint (from the pieces either side) and turns evenly between one joint and the next.
    const sides = pts.map((_, i) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(STEPS, i + 1)], dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1; return [-dy / d, dx / d]; });
    // (Which piece that is on, is found by halving: the pieces' ends are in order. It was looked for from the first piece
    //  on, every time: a hundred and twenty looks, on the average, for each place on a line at each step.)
    const where = u => { const want = Math.max(0, Math.min(1, u)) * length; let i = 1, top = STEPS; while (i < top) { const mid = (i + top) >> 1; if (far[mid] < want) i = mid + 1; else top = mid; }
      const a = pts[i - 1], b = pts[i], f = (want - far[i - 1]) / ((far[i] - far[i - 1]) || 1), sa = sides[i - 1], sb = sides[i];
      const sx = sa[0] + (sb[0] - sa[0]) * f, sy = sa[1] + (sb[1] - sa[1]) * f, d = Math.hypot(sx, sy) || 1;
      return { p: [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], side: [sx / d, sy / d] }; };
    // The place on the line nearest a point: how far along (0 to 1), and how far to one side.
    const nearest = (x, y) => { let best = 0, least = Infinity; for (let i = 0; i <= STEPS; i++) { const d = (pts[i][0] - x) ** 2 + (pts[i][1] - y) ** 2; if (d < least) { least = d; best = i; } }
      const u = far[best] / length, w = where(u), a = pts[best === 0 ? 0 : STEPS - 1], b = pts[best === 0 ? 1 : STEPS], e = pts[best === 0 ? 0 : STEPS];
      // ("beyond": the point lies past one end of the line, not beside it. It is nearest the line's last point only because the line stops there.)
      const along = (x - e[0]) * (b[0] - a[0]) + (y - e[1]) * (b[1] - a[1]), beyond = best === 0 ? along < 0 : best === STEPS ? along > 0 : false;
      return { u, beside: (x - w.p[0]) * w.side[0] + (y - w.p[1]) * w.side[1], away: Math.sqrt(least), beyond }; };
    return { where, nearest, length };
  }
  const spiral = ({ at, size, turns = 1.75, inward = true }, shape) => { const pts = [], n = 40;
    for (let i = 0; i <= n; i++) { const f = i / n, r = size * (inward ? 1 - 0.85 * f : 0.15 + 0.85 * f), a = TAU * turns * f; pts.push([at[0] + r * Math.cos(a), at[1] - r * Math.sin(a) * shape]); }
    return pts; };

  // WHERE A LAYER'S PAINT IS, as it stands on the canvas, and how far back it is there: a function of a place that gives
  // the depth, or nothing where there is no paint. (Only for an upright layer or one that lies back; kept once worked out.)
  const PAINT = new WeakMap(), CELL = 0.03;
  function paintOf(layer, scene) {
    if (!layer || !layer.painting) return null; if (PAINT.has(layer)) return PAINT.get(layer);
    const p = layer.painting, wide = (scene.wide ?? 2.4) * (layer.size ?? 1), tall = wide * p.height / p.width, [ox, oy] = layer.at || [0, 0], lies = layer.lies, cells = new Map();
    for (let i = 0; i < p.x.length; i++) { const x = (p.x[i] / p.width - 0.5) * wide + ox, y = (p.y[i] / p.height - 0.5) * tall + oy;
      const d = lies ? lies.far + (lies.near - lies.far) * Math.max(0, Math.min(1, (y - oy) / tall + 0.5)) : layer.depth || 0, cx = Math.floor(x / CELL), cy = Math.floor(y / CELL);
      for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const key = (cx + a) * 4096 + cy + b, was = cells.get(key); if (was === undefined || d > was) cells.set(key, d); } }      // (a little wider than the paint, so no edge shows)
    const at = (x, y) => cells.get(Math.floor(x / CELL) * 4096 + Math.floor(y / CELL)); PAINT.set(layer, at); return at;
  }

  // EACH DOT IN TURN. A shape's points are taken from its painting's dots. They used to be taken by chance, any dot any
  // number of times: of the mountain's 7,700 points a quarter fell on a dot another point already had, and a fifth of
  // its dots had none, so paint lay in piles with gaps between. Now the dots are gone through in a mixed order, each
  // once before any twice. WHICH DOT A POINT HAS depends only on which point it is (the first of its shape, the second ...):
  // so a shape shown again has the same dot at every point, and a thing that stays keeps its points.
  //   (It was said to be so before it was. This kept count for itself of how many it had given out, and went on from
  //    there each time the shape was shown: shown twice, every point of the galaxy had another dot. Astra, reviewing,
  //    21 November: a counter hidden in a function, outside the state.)
  const inTurn = (count, name) => { const order = Array.from({ length: count }, (_, i) => i); let seed = 7; for (const ch of String(name)) seed = (seed * 31 + ch.charCodeAt(0)) >>> 0;
    for (let i = count - 1; i > 0; i--) { seed = (seed * 1664525 + 1013904223) >>> 0; const j = seed % (i + 1), was = order[i]; order[i] = order[j]; order[j] = was; }
    return nth => order[nth % (count || 1)]; };

  // How many times its own size a layer is shown at: 1 for one that says no size of its own. (See "own", below.)
  const ownSizes = layer => (layer.size ?? 1) / ((layer.paint && layer.paint.size) || (layer.size ?? 1));
  // (See "WHICH LINE EACH DOT IS ON", in shapesOf. Kept by the painting, then by its lines, then by which part of it.)
  const GIVEN = new WeakMap(), NO_LINES = [];
  // (LINES ONCE GIVEN ARE NOT CHANGED: what is kept here is true only while they are as they were. So they are FIXED when
  //  first given: a page that then moves a line, or adds one, is told at once, and does not get an old answer.
  //  Astra, reviewing, 22 November: a line moved after it was first used still had the dots of where it had been.)
  //  (All the way down, whatever of it was fixed already: an array fixed by the page may still have lines in it that are not.)
  const fixed = (thing, seen = new Set()) => { if (thing && typeof thing === 'object' && !ArrayBuffer.isView(thing) && !seen.has(thing)) { seen.add(thing); Object.freeze(thing); for (const k in thing) fixed(thing[k], seen); } return thing; };
  function givenTo(p, lines = NO_LINES, part) {
    let byLines = GIVEN.get(p); if (!byLines) GIVEN.set(p, byLines = new Map()); let byPart = byLines.get(lines); if (!byPart) { byLines.set(lines, byPart = new Map()); fixed(lines); }
    if (byPart.has(part)) return byPart.get(part);
    const tall = p.height / p.width, drawnOf = a => { const drawn = a.swirl ? spiral(a.swirl, p.width / p.height) : a.path; return a.speed < 0 ? [...drawn].reverse() : drawn; };
    const ways = lines.map(a => ({ line: line(drawnOf(a).map(([fx, fy]) => [fx - 0.5, (fy - 0.5) * tall])), reach: a.reach ?? 9 })), on = lines.map(() => []), rest = []; let mine = 0;
    for (let i = 0; i < p.x.length; i++) { if (part >= 0 && p.p[i] !== part) continue; mine++; let best = -1, least = Infinity, at = null; const x = p.x[i] / p.width - 0.5, y = (p.y[i] / p.height - 0.5) * tall;
      // (PAINT PAST THE END OF A LINE IS NOT ON IT, and stays where it was painted. It used to be put at the line's last
      //  point; and a dot at the very end was then counted as at the very start, since "how far along" was taken round
      //  from 1 to 0. So the paint beyond a line's end appeared in a row across its START. On the galaxy, whose arms run
      //  in to the heart, that was the heart's brightest paint in a bar at each arm's tip: 391 places at one point,
      //  where an even share would be 115. Found 21 November, looking for why the start of the spiral was fat.)
      for (let k = 0; k < ways.length; k++) { const n = ways[k].line.nearest(x, y); if (!n.beyond && n.away <= ways[k].reach && n.away < least) { least = n.away; best = k; at = n; } }
      if (best >= 0) on[best].push([i, at.u, at.beside]); else rest.push(i); }
    const out = { on, rest, mine }; byPart.set(part, out); return out;
  }
  function shapesOf(layer, scene, names) {
    const p = layer.painting, wide = (scene.wide ?? 2.4) * (layer.size ?? 1), tall = wide * p.height / p.width, [ox, oy] = layer.at || [0, 0];
    const depth = layer.depth || 0, lies = layer.lies;
    // LENGTHS INSIDE AN ENTITY ARE THE ENTITY'S OWN. An entity that says the size it is itself at ("paint": { size }) has
    // every length inside it written for that size: how far a dab is nudged, how far a stroke slides, how much a wing's
    // tip lags, how fast its water runs. Shown at another size, each is the same share of it ("own": how many times its
    // own size it is shown at). So it is the same thing inside at any size, and told to grow it does not change inside.
    //   (They were all the page's. A bird shown small had the same lag across a wing a quarter the size; and since her
    //    shapes are made at the size she is going to, told to grow she changed inside at once. Astra, reviewing, 22 November.)
    // The game is told the same share ("scale", in "scene" below), and does the same with how far its paint settles and
    // roams, and a drawing with how big its dabs are: so it is that share in every way, as if that much farther off.
    // A layer that says no size of its own is part of the scene, and is measured as it stands in it.
    const own = ownSizes(layer);
    // How far back a place on the layer is: one depth for an upright layer; for one that lies back, by how far down the painting it is.
    // And if it swells, its middle is nearer than its sides: a hill, not a board.
    // And it may make way for another layer ("under"): where that one's paint is, this one sinks to just behind it. A hill
    // parts for a river so: it has a valley where the water runs. Craig, of solid paint: "it looks like the water is
    // actually being covered by the hills"; and asked how they should be arranged: "Hills part for river".
    const over = [].concat(layer.under || []).map(id => paintOf((scene.layers || []).find(l => l.id === id), scene)).filter(Boolean);
    const swell = (layer.swell || 0) * wide, deep = (y, x) => (lies ? lies.far + (lies.near - lies.far) * Math.max(0, Math.min(1, (y - oy) / tall + 0.5)) : depth)
      - (swell ? swell * Math.max(0, 1 - ((x - ox) / (wide / 2)) ** 2) : 0);
    // (Whether a dab is where the other's paint is, is asked of where the dab BELONGS ("hx, hy"), not of where it is just
    //  then in its stroke. A dab at the river's edge slid to and fro along its stroke, in and out of the river's paint;
    //  so its place leapt back behind the river and out again, a long way in depth, for ever, and the particle on it
    //  never stopped chasing. Craig, 22 November: "some crazy particles that are kind of moving across the screen randomly.")
    // WHAT IS PAINTED BEHIND WHAT IS SAID BY ITSELF ("behind": how much farther back a dab is PAINTED than it is). Where
    // the other layer's paint is, a dab of this one is painted just behind it; and it is not moved, nor made smaller or
    // darker, to say so.
    //   (It was said by moving the dab back, to just behind the other. How deep a dab is, is also how big and how dark
    //    it is drawn: so a hill's dab that came to the river's edge leapt back most of a unit, and shrank and dimmed on
    //    the way. Craig, 22 November: "Literally same hill. Same dot.")
    const behind = over.length ? (d, hy, hx) => { let back = 0; for (const o of over) { const there = o(hx, hy); if (there !== undefined && there + 0.08 - d > back) back = there + 0.08 - d; } return back; } : () => 0;
    const runs = !layer.slide && layer.runs, slide = layer.slide || 0, across = layer.across ?? Math.max(wide, (scene.wide ?? 2.4) * 1.3);
    // What swings: each swing with the place it turns about, and for each dot, which swing (if any) carries it.
    const swings = [].concat(layer.swing || []).map((sw, k) => ({ ...sw, k, pivot: [(sw.about[0] - 0.5) * wide + ox, (sw.about[1] - 0.5) * tall + oy], which: sw.part === undefined ? -1 : (p.parts || []).indexOf(sw.part) }));
    const paces = swings.map(sw => sw.pace);
    // (Which swing carries each dot is worked out once, and kept.)
    const carrier = new Int8Array(p.x.length).fill(-2), swingOf = i => { let k = carrier[i]; if (k === -2) { k = swings.findIndex(sw => sw.which < 0 || (p.p && p.p[i] === sw.which)); carrier[i] = k; } return k < 0 ? undefined : swings[k]; }, turn = swings.length > 0;
    const x0 = i => (p.x[i] / p.width - 0.5) * wide + ox, y0 = i => (p.y[i] / p.height - 0.5) * tall + oy;
    const tilted = layer.tilted, bulge = layer.bulge, tp = tilted ? [Math.cos(tilted.pitch || 0), Math.sin(tilted.pitch || 0), Math.cos(tilted.yaw || 0), Math.sin(tilted.yaw || 0)] : null;
    // ("stands": where the layer's entity is at this moment, if the game says: its middle, in the layer's own plane, and
    //  how many times the size it is. A layer that makes way for another asks where each dab is NOW, not where it will
    //  be when its entity has arrived. Craig, 22 November, of hills sliding by: "Literally same hill. Same dot." Asked
    //  of where the hill was going, hundreds of its places leapt in depth at the tap, and their dots after them.)
    const placed = (x, y, i, hx = x, hy = y, stands) => { const jitter = (i * 7919) % 1000 / 1000 - 0.5;
      if (stands) { hx = stands.x + (hx - ox) * stands.k; hy = stands.y + (hy - oy) * stands.k; }
      if (tilted) {                                                // turned about its own middle: first tipped back, then swung round
        const lx = x - ox, ly = y - oy, grow = (EYE + depth) / EYE;
        const lz = jitter * 0.03 * own + (bulge ? ((i * 104729) % 1000 / 1000 - 0.5) * 2 * bulge.amount * wide * Math.exp(-(lx * lx + ly * ly) / (bulge.size * wide) ** 2) : 0);
        const y1 = ly * tp[0] - lz * tp[1], z1 = ly * tp[1] + lz * tp[0], x2 = lx * tp[2] + z1 * tp[3], z2 = -lx * tp[3] + z1 * tp[2];
        return [(ox + x2) * grow, (oy + y1) * grow, depth + z2 * grow]; }
      // (It is spread by the depth it is really at, its small nudge in depth and all: so it is SEEN exactly where its
      //  painting has it. The nudge is a share of the thing, whatever depth the thing is at.)
      const d = deep(y, x), z = d + jitter * 0.03 * own, grow = (EYE + z) / EYE; return [x * grow, y * grow, z, behind(d, hy, hx)]; };
    // The way the brush went under a dot, if the painting says (see paintings-to-dots.py): as an angle, or not a number where the paint is flat.
    const lieOf = i => p.a && p.a[i] !== 255 ? p.a[i] * Math.PI / 180 : NaN;
    // THE BRUSH AT EACH POINT, for a drawing that asks ("brush"). The painting has it for every dot, worked out from the
    // illustration by tools/brush-for-dots.py; here it is only put into the scene's own measure:
    //   way     which way a stroke lies there (an angle)
    //   across  how far the paint stays this colour to either side of the stroke: a mark wider than twice this lies over what is beside it
    //   along   the same along the stroke: how long a stroke may be
    //   bend    how much the way turns for each unit along the stroke
    // Nothing if the painting has no brush, or cannot tell the way at that dot.
    const brushes = p.w ? new Array(p.x.length) : null, measure = wide / p.width;
    const brushAt = i => !brushes || p.w[i] === 255 ? null : brushes[i] || (brushes[i] = { way: p.w[i] * Math.PI / 180, across: p.ra[i] * measure, along: p.rl[i] * measure, bend: p.b[i] * Math.PI / 180 / (12 * measure) });
    // ("thing" and "form": what thing this shape is part of, and which picture of it this is. The game uses them only to
    //  tell a thing that has moved from a thing that has become another picture: see game.js, "reformed".)
    // ("entity" and "form": what entity this shape is part of, and which picture of it this is. "paces": the pace of each
    //  of its swings, for the game, which holds how far each has swung.)
    // ("paint": an entity may say that its paint is its own. Then it is never thinned to make room; it is counted at the
    //  size it says ("size"), so it is the same particles whatever size it is shown; and as the version it says ("as"),
    //  so it has the same paint in every version of it. Without that a boat had 9,175 particles from one side and 16,679
    //  from another, and at every turn a third of her left or arrived. Craig, 22 November: "the sailboat is still like
    //  really explosive as it moves through the scene.")
    const itsOwn = layer.paint, countedAs = itsOwn && layer.paintOf ? layer.paintOf : p, sized = itsOwn && itsOwn.size ? (itsOwn.size / (layer.size ?? 1)) ** 2 : 1;
    const common = (tag, share) => ({ id: layer.id + tag, name: layer.label || layer.id, density: layer.density ?? 2, tight: !layer.loose, whole: !!itsOwn,
      entity: layer.entity ?? layer.id, form: (p.picture || '') + '|' + (layer.as || '') + '|' + (layer.faces || '') + '|' + (layer.only ?? ''), ...(swings.length ? { paces } : {}),
      space: countedAs.painted * wide * wide * countedAs.height / countedAs.width * sized * THICK * share() });      // the paint, not the canvas, and this part's share of it

    // ARROWS DRAWN ON THE PAINTING. Each dot goes to the nearest arrow that reaches it, and remembers its place on that line.
    const arrows = (layer.arrows || []).map(a => { const drawn = a.swirl ? spiral(a.swirl, p.width / p.height) : a.path, way = a.speed < 0 ? [...drawn].reverse() : drawn;
      return { ...a, line: line(way.map(([fx, fy]) => [(fx - 0.5) * wide + ox, (fy - 0.5) * tall + oy])), reach: (a.reach ?? 9) * wide, dots: [] }; });
    // WHICH LINE EACH DOT IS ON, AND WHERE ON IT, IS THE PAINTING'S AND ITS LINES' ALONE: it does not depend on where the
    // layer is put, nor how big. So it is worked out once for a painting and its lines, in the painting's own measure (as
    // wide as one), and kept ("given"); a layer only puts it into the scene's measure.
    //   (It was worked out afresh every time a scene was made: for every dot, every line, 241 places along each. That
    //    was most of the 80 thousandths of a second a scene took to make, in which the picture stood still at a tap.)
    const part = layer.only === undefined ? -1 : (p.parts || []).indexOf(layer.only);      // ("only": the layer is one part of its painting)
    const given = givenTo(p, layer.arrows, part), rest = given.rest, mine = given.mine;
    arrows.forEach((a, k) => { a.dots = given.on[k].map(([i, u, beside]) => [i, u, beside * wide]); });
    // HOW WIDE THE STREAM IS at each place along its arrow, read from the painting itself: a river painted narrow far off
    // and wide near to keeps that as it runs. A dot remembers its place ACROSS the stream as a share of the width there,
    // so in the narrows it is drawn in and in the wide water it spreads out. (Without this, every dot kept its first
    // distance from the line, and the river ran at one width from end to end.)
    const BINS = 24;
    for (const a of arrows) { const bins = Array.from({ length: BINS }, () => []);
      for (const [, u, beside] of a.dots) bins[Math.min(BINS - 1, Math.floor(u * BINS))].push(Math.abs(beside));
      let width = bins.map(b => b.length > 4 ? b.sort((x, y) => x - y)[Math.floor(b.length * 0.9)] : 0), most = Math.max(...width, 1e-6);
      width = width.map((w, n) => { if (w) return w; for (let k = 1; k < BINS; k++) { const near = width[n - k] || width[n + k]; if (near) return near; } return most; });      // an empty stretch takes its neighbour's
      width = width.map((w, n) => (width[Math.max(0, n - 1)] + 2 * w + width[Math.min(BINS - 1, n + 1)]) / 4);
      a.wide = u => { const f = Math.max(0, Math.min(BINS - 1, u * BINS - 0.5)), n = Math.floor(f), m = Math.min(BINS - 1, n + 1); return Math.max(1e-6, width[n] + (width[m] - width[n]) * (f - n)); };
      for (const d of a.dots) d[2] = Math.max(-1.25, Math.min(1.25, d[2] / a.wide(d[1]))); }

    // TWO THINGS AN ARROW ON A LAYER MAY SAY (trials, 21 November), or a scene for all its arrows:
    //
    //   vary    from 0 to 1. EACH PARTICLE IS A LITTLE ITS OWN AS IT RUNS. Craig: "make particles following a path to be
    //           a bit variable as it moves." Some run a little faster and some a little slower (five speeds, given out
    //           by chance, up to a quarter either way), and each drifts a little to one side and back along the way, by
    //           its own measure. The stream as a whole is held as closely as before.
    //           (First tried as "wind": the stream faster in its middle, weaving and gusting all together. Craig: "I
    //           think what we had before was better. Closer.")
    //
    //   strung  a share of the arrow's length. A THING THAT TRAVELS WHOLE IS DRAWN OUT ALONG ITS PATH. Craig, of a falling
    //           leaf: "They should be following a path ... It's kind of coming out like a blob." See below.
    //
    //   yoyo    a number of seconds. THE FLOW GOES ONE WAY AND THEN COMES BACK. Craig: "would be good to be able to
    //           reverse flow. Maybe something like a yoyo effect." Every dot is carried along the arrow and back again,
    //           all together, once in that many seconds, as fast at its fastest as the arrow's speed. Nothing is let go
    //           and nothing starts again: this is not an arrow of rule 6 but a point moving to and fro of itself, which
    //           is rule 8. A dot that comes to an end of the line turns back there.
    const out = [], SPEEDS = 5, fold = u => { u = ((u % 2) + 2) % 2; return u > 1 ? 2 - u : u; };      // back and forth between 0 and 1
    arrows.forEach((a, k) => { if (!a.dots.length) return;
      const vary = Math.max(0, Math.min(1, a.vary ?? scene.vary ?? 0)), yoyo = a.yoyo ?? scene.yoyo ?? 0, long = a.line.length / own, strung = a.strung || 0;      // ("long": how long the line is, at the entity's own size)
      const ownOf = i => ((i * 2654435761) >>> 0) / 4294967296;                    // a number from 0 to 1 that is each dot's own
      const drift = (u, i) => vary ? vary * 0.12 * Math.sin(TAU * (u * long / (0.3 + 0.5 * ownOf(i)) + ownOf(i + 7))) : 0;      // to one side and back, each by its own measure
      // ("home": how far along the line the dab belongs, if it only goes to and fro about that: see "behind".)
      // (Where a dab belongs never changes, so it is worked out once for each, and kept: "homes".)
      const homes = new Map(), homeOf = (home, i, across) => { let at = homes.get(i); if (!at) { const h = a.line.where(home), by = (across + drift(home, i)) * a.wide(home); homes.set(i, at = [h.p[0] + h.side[0] * by, h.p[1] + h.side[1] * by]); } return at; };
      const there = (u, i, across, home, stands) => { const w = a.line.where(u), beside = (across + drift(u, i)) * a.wide(u), x = w.p[0] + w.side[0] * beside, y = w.p[1] + w.side[1] * beside;
        if (home === undefined || !over.length) return placed(x, y, i, x, y, stands); const h = homeOf(home, i, across); return placed(x, y, i, h[0], h[1], stands); };
      if (yoyo) {      // to and fro, all together: one shape, with no arrow
        const reach = Math.abs(a.speed) * yoyo / (TAU * long);
        out.push({ ...common('~' + (k + 1), () => a.dots.length / p.x.length), swing: true,
          of: ([, n]) => kind(layer, p.c[a.dots[n][0]], names), brush: ([, n]) => brushAt(a.dots[n][0]),
          spot: (take => (R, nth = 0) => { const n = take(nth); return [a.dots[n][1], n]; })(inTurn(a.dots.length, layer.id + '/arrow')),
          at([u, n], time = 0, turns, stands) { const [i, , across] = a.dots[n]; return there(fold(u + reach * Math.sin(TAU * time / yoyo)), i, across, u, stands); } });
        return; }
      // The speeds of the stream. With no variation: one speed, and one shape.
      // STRUNG OUT: a thing that travels whole along an arrow may be drawn out along it, so that it follows its path as a
      // short line and not as a lump. Each dot sets out a little behind its place, by its own measure, up to "strung" of
      // the arrow's length. Such a thing must hold together, so its dots all keep one speed; "vary" then only lets each drift.
      const behind = i => strung ? ownOf(i + 11) * strung : 0;
      const groups = vary && !strung ? Array.from({ length: SPEEDS }, (_, g) => ({ faster: 1 + vary * 0.25 * (g / (SPEEDS - 1) * 2 - 1), dots: a.dots.filter(d => Math.floor(ownOf(d[0] + 3) * SPEEDS) === g), tag: '.' + (g + 1) })) : [{ faster: 1, dots: a.dots, tag: '' }];
      for (const group of groups) { if (!group.dots.length) continue;
        // A spot is [how far along the arrow, which of this group's dots]. The dot keeps its place across the stream all the way.
        out.push({ ...common('~' + (k + 1) + group.tag, () => group.dots.length / p.x.length), arrow: { speed: Math.abs(a.speed) * group.faster * own,      // (as fast as it says, at its own size)
            // ("run": a dot runs so far and starts again as another dot of the painting, taken by chance. Its run is set about
            //  where that dot was painted: it starts half a run before it and ends half a run after. Started AT its painted
            //  place, every dot ran on from there, and the paint as a whole drifted toward the end of the line.)
            ...(a.run > 0 && !strung ? { run: a.run, again(spot, random) { const n = Math.floor(random() * group.dots.length); spot[0] = Math.max(0, group.dots[n][1] - a.run / 2); spot[1] = n; } } : {}) },
          of: ([, n]) => kind(layer, p.c[group.dots[n][0]], names), brush: ([, n]) => brushAt(group.dots[n][0]),
          spot: (take => (R, nth = 0) => { const n = take(nth); return [(Math.min(0.99999, group.dots[n][1]) - behind(group.dots[n][0]) + 1) % 1, n]; })(inTurn(group.dots.length, layer.id + '/run' + group.tag)),
          at([u, n], time, turns, stands) { const [i, , across] = group.dots[n]; return there(u, i, across, undefined, stands); } }); } });

    // STROKE: how far a still dot slides along the way the brush went there, and when. (A point moving of itself, to and fro: rule 8.)
    const stroke = Math.max(0, Math.min(1, layer.stroke ?? scene.stroke ?? 0)), reachOf = 0.022 * (scene.wide ?? 2.4) * stroke * own;
    const slid = (i, x, y, time) => { const lie = lieOf(i); if (!stroke || lie !== lie) return 0; return reachOf * Math.sin(TAU * (0.09 * time + (x - ox) / own * 0.55 + (y - oy) / own * 0.4 + ((i * 2654435761) >>> 0) / 4294967296 * 0.25)); };
    if (rest.length) {      // What no arrow reaches: the layer as a whole, still, or sliding, or swinging.
      const whole = { ...common('', () => rest.length / p.x.length),
        of: ([, n]) => kind(layer, p.c[rest[n]], names), brush: ([, n]) => brushAt(rest[n]),
        // A spot is [how far along its slide, which dot, two small nudges]. A layer that does not slide stays at 0.
        spot: (take => (R, nth = 0) => { const n = take(nth), i = rest[n], u = runs ? R() : ((x0(i) - ox) / across + 0.5) % 1; return [slide < 0 ? 1 - u : u, n, (R() - 0.5) * 0.01, (R() - 0.5) * 0.01]; })(inTurn(rest.length, layer.id + '/rest')),      // a dot that runs begins anywhere along its run
        at([u, n, a, b], time = 0, turns, stands) { const i = rest[n];
          let x = x0(i) + a * own, y = y0(i) + b * own, shift = 0;
          if (slide) { const f = slide < 0 ? 1 - u : u; shift = (f - 0.5) * across + ox - x0(i); }       // how far the slide has carried this dot
          if (runs) { x += runs.by[0] * own * u; y += runs.by[1] * own * u; }                                      // how far along its own short arrow it is
          const hx = x + shift, hy = y;                                                                // where it belongs, before its stroke carries it
          if (stroke) { const by = slid(i, x, y, time), lie = lieOf(i); if (by) { x += Math.cos(lie) * by; y += Math.sin(lie) * by; } }      // along the brush's way
          const sw = turn && swingOf(i);
          if (sw) {                                                // swing: it turns about its place, to and fro; the farther from that place, the later, if it says "lag"
            const dx = x - sw.pivot[0], dy = y - sw.pivot[1], angle = layer.still ? 0 : sw.angle * Math.sin(TAU * ((turns && turns[sw.k] !== undefined ? turns[sw.k] : sw.pace * time) + (sw.phase || 0) - (sw.lag ? sw.lag * Math.hypot(dx, dy) / own : 0)));      // ("still": what would swing is held at rest)
            const c = Math.cos(angle), s = Math.sin(angle); x = sw.pivot[0] + dx * c - dy * s; y = sw.pivot[1] + dx * s + dy * c;
          }
          return placed(x + shift, y, i, hx, hy, stands); } };
      if (slide) whole.arrow = { speed: Math.abs(slide) };
      if (runs) whole.arrow = { speed: runs.speed * own };
      if (turn || stroke || over.length) whole.swing = true;      // (one that makes way for another is asked where its points are at every step: that depends on where it stands)
      out.unshift(whole);
    }
    return out;
  }

  // Far layers first, so the list reads from the back of the stage to the front.
  const back = l => l.lies ? (l.lies.far + l.lies.near) / 2 : (l.depth || 0);
  // Two things a SCENE may say about all its layers at once:
  //   apart   every depth is multiplied by this: 1 is as written, more sets the layers further from one another.
  //   vary    from 0 to 1, and yoyo, a number of seconds: for every arrow drawn on a layer, unless the arrow says its own.
  //           See where arrows are made into shapes, above. (Trials.)
  //   stroke  from 0 to 1: every layer's still dots slide along the brush's way, unless the layer says its own. (A trial.)
  //   haze    from 0 to 1: the farther back a layer is, the less dense it is made (part 7), so that distance shows as
  //           faintness and looseness. 0, or not given, leaves every layer as dense as it says.
  // A THING WITH VERSIONS. A layer may be several pictures of one thing ("versions", each with a name), of which one is
  // shown ("as"). A version is whatever a layer is: its painting, what moves in it, and so on; what the layer says for
  // itself (its id, where it is, how large) holds for every version. Craig, 21 November: "I may have a bird. I define
  // the first version of the bird, and ... within that first version ... it flaps its wings, and then I create a second
  // version ... that doesn't flap its wings ... a side profile ... a fourth version where it's drinking water."
  // Nothing in the game knows of versions. A thing shown as another version is the same id with another shape, and
  // what keeps its id keeps its particles (Stay, rule 4): they go to their places in the new picture.
  const versionOf = l => { if (!l.versions) return l; const as = l.as ?? Object.keys(l.versions)[0], version = l.versions[as];
    if (!version) throw new Error('The layer ' + l.id + ' has no version called ' + as); const { versions, ...rest } = l;
    // ("paint": { as }: the version whose amount of paint the entity has, whichever version of it is showing.)
    const counted = l.paint && l.paint.as, measure = counted !== undefined ? versions[counted] : null; if (counted !== undefined && !measure) throw new Error('The layer ' + l.id + ' has no version called ' + counted + ' to be counted as');
    return { ...rest, ...version, as, ...(measure ? { paintOf: measure.painting } : {}) }; };
  // WHICH WAY A THING FACES ("faces": 'left' or 'right'). A painting faces one way; shown facing the other, it is turned
  // half way round about its own upright ("tilted", which any layer may be). Its picture is taken to face right unless it
  // says otherwise ("painted": 'left'). Craig, 21 November: "can we rotate her horizontally too? This should be possible
  // with any entity." It was, but only by saying a tilt of half a turn, which nobody would think to say.
  const facing = l => { if (!l.faces || l.faces === (l.painted || 'right')) return l; return { ...l, tilted: { ...(l.tilted || {}), yaw: ((l.tilted && l.tilted.yaw) || 0) + Math.PI } }; };
  // A THING THAT STANDS ON ANOTHER ("on": the other's id). It is given the depth the other has at the place where this
  // one's foot is, and a little nearer. Craig, 22 November: "I'm hardly able to actually see the boat going down the
  // river. The river is hiding the boat completely."
  //   (The river lies back: it is far off at the top of its picture and close to us at the bottom. The boat stood at
  //    one depth, said by hand, wherever on the river it was. Most of the river that crossed it on the page was nearer
  //    us than it was, and was painted over it.)
  const NEARER = 0.2;
  const standing = (scene, layers, among) => layers.map(l => { const under = l.on && among.find(o => o.id === l.on); if (!under) return l;
    const wide = (scene.wide ?? 2.4), tallOf = o => wide * (o.size ?? 1) * o.painting.height / o.painting.width, foot = (l.at ? l.at[1] : 0) + ((l.foot ?? 0.8) - 0.5) * tallOf(l);
    const there = under.lies ? under.lies.far + (under.lies.near - under.lies.far) * Math.max(0, Math.min(1, (foot - (under.at ? under.at[1] : 0)) / tallOf(under) + 0.5)) : (under.depth || 0);
    return { ...l, depth: there - NEARER }; });
  // (A scene may be asked for only some of its layers ("layers"), while the rest are still there to stand on ("among").)
  const settled = scene => { const apart = scene.apart ?? 1, haze = scene.haze || 0;
    const set = l => { l = facing(versionOf(l)); return { ...l, depth: (l.depth || 0) * apart, lies: l.lies && { far: l.lies.far * apart, near: l.lies.near * apart },
      density: (l.density ?? 2) * (1 - haze * Math.max(0, Math.min(1, (back(l) + 0.7) / 2.2))) }; };
    const all = scene.layers.map(set); return standing(scene, all, scene.among ? scene.among.map(set) : all); };
  const shapes = (scene, names) => { const all = settled(scene), as = { ...scene, layers: all };      // (the layers as they stand, for one that makes way for another)
    return [...all].sort((a, b) => back(b) - back(a)).flatMap(l => shapesOf(l, as, names)); };
  // A SCENE WITH ITS ENTITIES, for the game, which holds where each one is (game.js, part 9). Every layer is an entity.
  // Its frame is where it is and how big, as it really stands in this scene (on its river, at its depth). Its shapes
  // are given as they stand in this scene too, but said INSIDE that frame; so the game, putting them back by the frame,
  // has them exactly where the scene has them, and on the way from one scene to the next has them wherever the entity
  // is. A layer that is in the next scene too, in another place or at another size, is taken there with its paint.
  // ("shapes", above, gives the same shapes on the page, with no frames said: for a tool that only wants to see them.)
  // WHAT A LAYER MAKES HAS A NAME ("inside"): everything it is made from, said as words. All the layer says; what the
  // scene says for all its layers; the colours' names. WHERE IT STANDS IS LEFT OUT ONLY FOR A LAYER THAT STANDS UPRIGHT
  // AND BY ITSELF: such a layer is the same inside wherever it is put. One that lies back is not (where it stands goes
  // into how its depth is seen), nor one that stands on another or makes way for one, whose name has all the other says too.
  //   (Every layer's place was left out. A layer that lies back, set down one unit to the side, was named as before and
  //    was 0.07 otherwise inside. Astra, reviewing, 22 November.)
  //   So the same layer in two beats of a story is named alike, though each beat says it afresh, and the game leaves it
  //   as it stands (game.js, "fillPlaces"). The name is true: test/forms.test.mjs holds that what is named alike is
  //   alike, point for point.
  //   (A painting, a function, a row of numbers is known by which it is, not by what is in it: these are not changed
  //    once given.)
  // AND WHAT IS NAMED ALIKE AND STANDS IN THE SAME PLACE IS MADE ONCE ("MADE"), for every scene that asks.
  //   (It was known by being the very same object, and only among the pictures a layer passes through on its way.)
  const WHICH = new WeakMap(); let which = 0; const whichOf = thing => { if (!WHICH.has(thing)) WHICH.set(thing, '#' + ++which); return WHICH.get(thing); };
  const words = said => JSON.stringify(said, (k, v) => typeof v === 'function' || (v && typeof v === 'object' && (k === 'painting' || ArrayBuffer.isView(v))) ? whichOf(v) : v);
  // (Kept with the palette it was made for, and let go with it: a page that makes many stages does not keep them all.)
  const MADE_FOR = new WeakMap(), NO_NAMES = {};
  const standsAs = (of, names) => { const all = settled(of), as = { ...of, layers: all }, entities = {}; const palette = names || NO_NAMES; if (!MADE_FOR.has(palette)) MADE_FOR.set(palette, new Map()); const MADE = MADE_FOR.get(palette);
    const { layers, among, takes: _t, follows: _f, apart: _a, ...forAll } = of, scenewide = whichOf(palette) + words(forAll) + (among ? whichOf(among) : '');
    const shapes = [...all].sort((a, b) => back(b) - back(a)).flatMap(l => {
      // ITS FRAME IS IN THE PICTURE: where the layer is on the page as one looks at it, how deep, and how big it is there.
      // (See "lens" in game.js. Its shapes are worked out in space, as ever, and said inside that frame: each point
      //  taken back to where it is SEEN, by its own depth. So a layer that lies back is the same inside wherever on the
      //  page it is put.)
      const d = l.depth || 0, g = (EYE + d) / EYE, s = l.size ?? 1, c = [l.at ? l.at[0] : 0, l.at ? l.at[1] : 0, d];
      // ("scale": what share of its own size it is shown at. The game makes its paint, and a drawing its dabs, that share.)
      entities[l.entity ?? l.id] = { at: c, size: s, scale: ownSizes(l), ...(l.arc ? { arc: true } : {}), ...(l.takes ? { takes: l.takes } : {}) };
      const leans = [].concat(l.under || [], l.on || []).map(id => all.find(o => o.id === id)).filter(Boolean), { at, takes, arc, ...rest } = l;
      const inside = scenewide + words(leans.length || l.lies ? { ...rest, at } : rest) + leans.map(words).join(''), known = inside + words(at || 0);
      if (MADE.has(known)) return MADE.get(known);
      // (What runs in an entity runs inside it: the game is told an arrow's speed in the entity's own measure, as it is its points.)
      // (A layer that makes way for another is told where its entity stands at that moment: see "placed". No other asks.)
      const asks = [].concat(l.under || []).length > 0;
      const shapes = shapesOf(l, as, names).map(shape => ({ ...shape, inside: inside + '|' + shape.id, ...(shape.arrow ? { arrow: { ...shape.arrow, speed: shape.arrow.speed / (s * g) } } : {}), at: (spot, time, turns, f) => { const p = shape.at(spot, time, turns, asks && f ? { x: f.x, y: f.y, k: f.size / s } : undefined), seen = EYE / (EYE + p[2]); return [(p[0] * seen - c[0]) / s, (p[1] * seen - c[1]) / s, (p[2] - c[2]) / s, (p[3] || 0) / s]; } }));
      MADE.set(known, shapes); return shapes; });
    return { entities, shapes, lens: EYE, ...(of.takes ? { takes: of.takes } : {}) }; };
  // A LAYER MAY PASS THROUGH OTHER PICTURES OF ITSELF ON ITS WAY ("through": versions of it, in turn, before the one it is
  // shown "as"). A boat that was bow-on and is to be side-on comes round through the views between, as she goes.
  // Craig, 22 November: "If it can move, sway, or change shapes, that would be awesome."
  // Nothing new is asked of the game for it but that a scene may say what follows it (game.js, "follows"). The scene is
  // made once for each picture on the way, each the same but for that; each says the next follows it, after an even
  // share of the time the move takes ("takes", which the scene says: 2.4 seconds if it does not). The game goes from
  // one to the next as it goes from any scene to any other: what is the same stays, and what is another picture of
  // itself has its paint shift to spots near it. (What does not change on the way is named alike in each, and made once.)
  const scene = (of, names) => { const passing = of.layers.filter(l => l.through && l.through.length); if (!passing.length) return standsAs(of, names);
    const steps = Math.max(...passing.map(l => l.through.length)) + 1, takes = of.takes ?? 2.4;
    const at = k => ({ ...of, takes, layers: of.layers.map(l => { if (!l.through || !l.through.length) return l; const { through, ...rest } = l, all = [...through, l.as]; return { ...rest, as: all[Math.min(all.length - 1, Math.floor(k * all.length / steps))] }; }) });
    let made = null; for (let k = steps - 1; k >= 0; k--) { const one = standsAs(at(k), names); if (made) one.follows = { scene: made, after: takes / steps }; made = one; }
    return made; };
  return { universe, shapes, scene, share, back, EYE, versionOf };
})();


return { layersFile };
})();

// ---------------------------------------------------------------- winds.js
const { WINDS, WINDS_LIST, windsFile } = (() => {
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


return { WINDS, WINDS_LIST, windsFile };
})();

// ---------------------------------------------------------------- draw.js
const { createView } = (() => {
/* ============================================================
   THE DRAWING

   How the game is shown. None of this is rules: a different way
   of drawing would leave every particle exactly where it is.

   A particle is a small round dot, with no glow. What is far
   off is drawn smaller and dimmer, and its colour goes over
   toward the pale blue of distance. Nothing hides anything.
   ============================================================ */

function createView(canvas, game, universe) {
  const ctx = canvas.getContext('2d'), { X, Y, Z, KIND, SHOWN, FAINT, SCALE, TRAVELS, BACK, SEEN, WAS, TURN, RUNS } = game.particles, CAP = game.CAP, kinds = game.kinds;
  const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));

  // A particle shows its colour.
  const shown = kinds.map(k => hex(k.color));
  const css = c => 'rgb(' + c.map(Math.round).join(',') + ')';
  const colour = shown.map(css), distant = shown.map(c => css(c.map((v, i) => v * 0.62 + [150, 170, 205][i] * 0.38)));

  // Going from one colour to another is done in OKLab, where even steps look even, so a shift does not dip through mud.
  const lin = v => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const unlin = v => Math.round(255 * Math.max(0, Math.min(1, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)));
  const toLab = c => { const r = lin(c[0]), g = lin(c[1]), b = lin(c[2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]; };
  const fromLab = (L, a, b) => { const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
    return 'rgb(' + unlin(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s) + ',' + unlin(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s) + ',' + unlin(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s) + ')'; };
  const labShown = shown.map(toLab);

  const PAGE = [11, 12, 15], far = c => c.map((v, i) => v * 0.62 + [150, 170, 205][i] * 0.38);      // the page's own colour; and a colour as it is far off
  let SOLID = [], SOLIDRGB = [];                            // (no transparency) the colour each colour is drawn in at each step of fading, worked out when first wanted
  const LEVELS = 24, STEPS = 8,      // how many steps of faintness a particle is drawn in; and, for one turning colour, of faintness and of the turn
        SX = new Float32Array(CAP), SY = new Float32Array(CAP), SIZE = new Float32Array(CAP);
  // (no transparency) the scene is painted from the back to the front, in this many slices of depth.
  //   (There were eight, each as deep as five eighths of a unit. Two things closer together in depth than that were
  //    painted in whichever order their colours came, not by which was in front. So a boat set just in front of the
  //    water was painted under it. Forty, an eighth of a unit each, since 22 November.)
  const SLICES = 40, ZFAR = 3, ZNEAR = -2;
  const buckets = Array.from({ length: (SLICES + 1) * kinds.length * 2 * LEVELS }, () => []);
  const view = { yaw: 0.6, pitch: 0.18, spin: true, perspective: true, depth: true, size: 0.65, at: [0, 0, 0], zoom: 1, width: 0, height: 0, dpr: 1, glow: 0, trail: 0, dab: 0, dark: 0, darkFrom: -0.7, darkOver: 2.2 };

  let frameNo = 0, looked = '';
  // For dabs of paint: two places that follow behind each particle, one after the other, and when it was last drawn. They
  // are places IN THE SCENE, not on the screen, so that turning the view does not draw every dab out into a streak.
  const F1 = new Float32Array(CAP * 3), F2 = new Float32Array(CAP * 3), DRAWN = new Int32Array(CAP).fill(-9);
  // Where each particle was after each of the last few steps, and when those were (for dabs). The game's own: its state. This keeps none.

  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }

  function draw() {
    // TRAILS, if the page asks (view.trail, 0 to 1; 0 unless set). The picture before is not wiped away but dimmed, so a
    // particle that is moving leaves a fading streak behind it, and one that is still leaves nothing. It moves no particle.
    // (A second way, thin lasting lines, was tried on 21 November. Craig: "what you had before was better." It was taken out.)
    // THE VIEW'S OWN MOVEMENT LEAVES NO TRAIL. Craig: "There's still this blurring effect when panning that I don't like."
    // When the view turns or moves, everything shifts on the screen though no particle has moved. So in any picture in
    // which the view is not where it was, the picture before is wiped away whole.
    const looking = [view.yaw, view.pitch, view.zoom, view.at[0], view.at[1], view.at[2], view.width, view.height, view.size].join(), turned = looking !== looked; looked = looking;
    const streaks = view.trail > 0 && !turned;
    ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalAlpha = streaks ? Math.max(0.05, 1 - view.trail) : 1; ctx.fillStyle = '#0b0c0f'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    if (streaks) {
      // Dimming alone never quite reaches the page's own dark: a faint grey mark was left behind every moving particle
      // ("a faint, faint shadow", Craig). So every other picture, everything is also taken down by one step of
      // brightness, and then nothing is allowed darker than the page. What is left of a trail now goes out completely.
      if (frameNo % 2 === 0) { ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'difference'; ctx.fillStyle = 'rgb(1,1,1)'; ctx.fillRect(0, 0, canvas.width, canvas.height); }
      ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'lighten'; ctx.fillStyle = '#0b0c0f'; ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.globalCompositeOperation = 'source-over';
    }
    const cy = Math.cos(view.yaw), sy = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch);
    const scale = Math.min(view.width, view.height * 1.1) * 0.36 * view.dpr * view.zoom, [ax, ay, az] = view.at,      // the camera looks at a place, from an angle, from nearer or farther
       mx = canvas.width / 2, my = canvas.height * 0.47, CAMERA = 4.2, turning = [];
    // Where a place in the scene is on the screen, as the view now stands.
    const onScreen = (wx, wy, wz) => { const px = wx - ax, py = wy - ay, pz = wz - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp, f = view.perspective ? CAMERA / (CAMERA + z) : 1; return [mx + x * f * scale, my + y * f * scale]; };
    // (Dabs.) The two places behind a particle, which follow it: they are what a moving dab is drawn out along.
    // If the page caps a dab's length (view.dabMost), the two places follow from much farther back: most of a second of
    // the path, not a sixth. The dab is then that stretch of path drawn small, so a short dab shows the bend it is on.
    // (Craig: "some of the strokes are still stiff. 5px pills still need to bend around curves.")
    const ownLag = view.dabMost > 0 ? (view.dabLag || 0.06) : 0.34 - 0.24 * view.dab;      // how quickly they catch up: the more dab, the longer the stroke
    // ONLY WHAT MOVES ON ITS OWN IS DRAWN OUT. Craig, 21 November, of the boat's sail smearing as the boat rocked: "for
    // things that are stationary, the dots should not stretch ... colors only stretch if they follow a path, if they are
    // moving independently." The game says which those are (RUNS): on an arrow, on a journey, or free. One that is only
    // carried by its shape stays a dot: its two places keep close behind it, so a stroke it arrived with closes up in a
    // moment and is not drawn out again.
    // A STROKE IS THE PATH ITS PARTICLE HAS JUST TRAVELLED. Not a path worked out for it: the very places it was at.
    // Where a page caps a dab's length, the drawing keeps, for every particle, where it was at each of the last few
    // pictures (PAST). The dab of a particle on a path is laid back along those places from where it is now: as far as the
    // dab is long, or as far as it came in the last half second if that is less. So a dab bends exactly as its particle
    // turned, is as long as it is fast, and cannot leap, because where a thing has been does not leap.
    //   Craig, 21 November: "the strokes should follow curve to exactly the path that they're currently on"; "some strokes
    //   bend hard, and the dots need to bend that much too"; and of a change of scene: "there's still a little bit of a
    //   flash as soon as I click".
    //   Four ways came before this one, each in use for part of that day:
    //     two places that caught up with the particle in time: the dab pointed where it had been going a moment ago;
    //     two places towed behind it on a string: a dab through three places turns half as much as the path through them;
    //     the path worked out from its velocity and the pull on it at that instant: exact while the pull is steady, and
    //       wrong at the instant the pull changes (a journey beginning), where every stroke was cut short or hooked;
    //     the same, with the dab's length changed only by degrees: it hooked the more.
    //   Each of the last two needed limits and special cases round it. This needs none: it does not ask how a particle is
    //   being moved, only where it has been.
    //   (Where it has been is the game's to know, and is in its state: game.particles.PAST. Until 21 November each drawing
    //   kept its own, and wiped a particle's whenever it went one picture undrawn: a stroke that faded from sight on its
    //   journey came back as a dot.)
    const worked = view.dabMost > 0, string = 1 / (scale || 1), T = game.strokeAt;
    const follow = p => { const q = p * 3, lag = RUNS[p] ? ownLag : 0.5;
      if (worked) { const x = X[p], y = Y[p], z = Z[p];
        if (!RUNS[p]) { F1[q] = F2[q] = x; F1[q + 1] = F2[q + 1] = y; F1[q + 2] = F2[q + 2] = z; DRAWN[p] = frameNo; return; }      // not on a path: a dot
        const own = (p * 2654435761) >>> 0, most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255);      // how long its dab may be (its own length, as any dab has)
        // Where it has been, for as long as its tail and no longer than its dab may be: the dots say (game.js, "stroke").
        game.stroke(p, most); const mx = T[0], my = T[1], mz = T[2], ex = T[3], ey = T[4], ez = T[5];
        F2[q] = ex; F2[q + 1] = ey; F2[q + 2] = ez;
        F1[q] = 2 * mx - (x + ex) / 2; F1[q + 1] = 2 * my - (y + ey) / 2; F1[q + 2] = 2 * mz - (z + ez) / 2;
        DRAWN[p] = frameNo; return; }
      if (DRAWN[p] === frameNo - 1) { for (let c = 0; c < 3; c++) { const now = c === 0 ? X[p] : c === 1 ? Y[p] : Z[p]; F1[q + c] += (now - F1[q + c]) * lag; F2[q + c] += (F1[q + c] - F2[q + c]) * lag; } }
      else { F1[q] = F2[q] = X[p]; F1[q + 1] = F2[q + 1] = Y[p]; F1[q + 2] = F2[q + 2] = Z[p]; }      // new here: no path yet
      DRAWN[p] = frameNo; };
    // The line of one particle's dab, added to the path being made. ("own" is the particle's own number, for what is its alone.)
    const dabOf = (p, own, ctx) => {      // ("ctx" here is whatever the line is added to: the canvas's path, or a path kept aside)
              const x = SX[p], y = SY[p], q = p * 3, long = worked && RUNS[p] ? 1 : 0.55 + 0.9 * ((own >>> 8) % 256) / 255;      // its own length for the same speed
              const [mx1, my1] = onScreen(F1[q], F1[q + 1], F1[q + 2]), [mx2, my2] = onScreen(F2[q], F2[q + 1], F2[q + 2]);      // where those two places are, as the view now stands
              const gone = Math.hypot(x - mx2, y - my2) * long;
              // (One on a path is never the little oval lying its own way: as it slows its dab only shortens, down to a round
              //  dot. It used to change to the oval below a certain speed, and back, and so flickered.)
              if (!(worked && RUNS[p]) && gone < (RUNS[p] ? 0.6 : 4 * view.dpr)) { const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab;      // still: a dot, a little longer one way
                ctx.moveTo(x - Math.cos(turn) * bit, y - Math.sin(turn) * bit); ctx.lineTo(x + Math.cos(turn) * bit, y + Math.sin(turn) * bit + 0.01); }
              else { const l = worked && RUNS[p] ? 1 : view.dabMost > 0 ? long * Math.min(1, view.dabMost * SIZE[p] / gone) : long;      // (a page may say the longest a dab is drawn, in dab-widths: a stroke, not a hair)
                // (One on a path that is hardly moving is NEVER SMALLER THAN A DOT AT REST. A dot at rest is a little longer one way
                //  than the other; one on a path was a bare round point until it moved, which is less paint. So at a change
                //  of scene every dot shrank as it was given its new place, and the picture dimmed by a fifth in an eighth
                //  of a second. Now what its stroke lacks of a resting dot's length is made up, along the dot's own way;
                //  and less of it as the stroke grows, so that the one becomes the other with no step.)
                let ox = 0, oy = 0, grown = 1; if (worked && RUNS[p]) { const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab, lack = Math.max(0, Math.min(1, 1 - (gone - 1.5 * view.dpr) / (3 * view.dpr))); ox = Math.cos(turn) * bit * lack; oy = Math.sin(turn) * bit * lack; grown = 1 - lack; }
                // (Until it has moved a pixel or two it is the resting dot EXACTLY, not nearly: a dot in place that is given a
                //  journey must not change at all until it goes. Then the one becomes the other over the next few pixels.)
                ctx.moveTo(x + (mx2 - x) * l * grown - ox, y + (my2 - y) * l * grown - oy); ctx.quadraticCurveTo(x + (mx1 - x) * l * grown, y + (my1 - y) * l * grown, x + ox, y + oy + 0.01); } };      // (the hundredth: a dab of no length at all is still drawn, as a dot)
    // THE DABS OF ONE COLOUR, PAINTED. Three sizes, each in one go.
    //   (Three looks were tried here on 21 November and taken out: no two dabs quite one colour, thick paint with its
    //    shadow and its light, and a flat brush. Craig: "The oil painting has gone a little bit too far, and I think what
    //    we had was just perfect.")
    function paintDabs(list, rgb, alpha) {
      // (Dabs of one width are drawn together. A width is one of three, by chance, times the particle's own size, to the
      //  quarter of a dot: it was the size of whichever particle came last in the list, for all of them.)
      const paths = new Map();
      for (const p of list) { const own = (p * 2654435761) >>> 0, key = (own % 3) + 3 * Math.max(1, Math.round(SIZE[p] * 4)); let path = paths.get(key); if (!path) paths.set(key, path = new Path2D()); dabOf(p, own, path); }
      ctx.lineCap = 'round'; ctx.lineJoin = 'round'; ctx.globalAlpha = alpha;
      for (const [key, path] of paths) { const size = key % 3;
        ctx.lineWidth = Math.floor(key / 3) / 4 * (1 + 0.9 * view.dab) * [0.72, 1, 1.38][size]; if (rgb) ctx.strokeStyle = css(rgb.map(v => Math.max(0, Math.min(255, v)))); ctx.stroke(path); }
    }
    for (const b of buckets) b.length = 0;
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const px = X[p] - ax, py = Y[p] - ay, pz = Z[p] - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp;
      const f = view.perspective ? CAMERA / (CAMERA + z) : 1; SX[p] = mx + x * f * scale; SY[p] = my + y * f * scale;
      const near = view.depth ? Math.max(0, Math.min(1, 0.5 - z / 3.2)) : 0.75;
      // (view.deep, 0 to 1: how much a dab's size follows how far off it is. As in draw-card.js, so that the two drawings agree.)
      const settledSize = Math.max(0.8, Math.min(1, 1.3 * CAMERA / (CAMERA + Math.max(0, z))));
      SIZE[p] = 2.4 * (view.depth ? 0.7 + 0.75 * near : 1.1) * (view.deep > 0 ? settledSize + (f - settledSize) * view.deep : settledSize) * view.dpr * view.size * SCALE[p];      // (and by what share of its own size its entity is shown at: game.js, part 9)
      // DARKER FURTHER BACK, if the page asks (view.dark, 0 to 1; 0 unless set): what is nearest is at full strength, and
      // the farther back a thing is, the more it sinks into the dark of the page.
      const sunk = view.dark > 0 ? 1 - view.dark * Math.max(0, Math.min(1, (z - view.darkFrom) / view.darkOver)) : 1;
      const alpha = SHOWN[p] * FAINT[p] * SEEN[p] * (view.depth ? 0.62 + 0.38 * near : 0.95) * sunk;      // there, as faint as its shape makes it, and as much as is seen of it on its way
      // PAINT THAT IS TRAVELLING GIVES NO MORE LIGHT THAN IT DID AS A DOT: drawn out into a stroke, it is as much fainter
      // as it covers more. Paint that runs along its own line is as strong as ever. (As draw-card.js, where the reasons
      // are. How long it is drawn: how far it has come, within its own length and its tail.)
      let seenAs = alpha;
      if (worked && RUNS[p] && TRAVELS[p] > 0) { const own = (p * 2654435761) >>> 0, most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255), came = game.stroke(p, most);
        const long = came * scale * f, half = SIZE[p] * (1 + 0.9 * view.dab) * [0.72, 1, 1.38][own % 3] / 2, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab;
        if (long > 2 * bit) seenAs *= 1 - TRAVELS[p] * (1 - (4 * half * bit + Math.PI * half * half) / (2 * half * long + Math.PI * half * half)); }
      if (seenAs < 0.03) continue;                // too faint to be seen: not drawn at all (it used to be drawn at the faintest step)
      // (No transparency: which slice of depth it is painted in. Every particle is painted at its own depth, one on its way
      //  too. First those on their way were painted under everything, and each came out on top at once as it arrived:
      //  Craig, "colors are still chunking in from transparent to light. It's abrupt.")
      const slice = !view.solid ? 0 : 1 + Math.max(0, Math.min(SLICES - 1, Math.floor((ZFAR - z - BACK[p]) / (ZFAR - ZNEAR) * SLICES)));      // (painted in the order of how deep it is and how much farther back it is painted: as draw-card.js)
      // WHAT IS IN PLACE DOES NOT CHANGE AT A CLICK. Craig, 21 November: "everything that was in place, as soon as I click
      // a transition, it just briefly changes. That's the issue." At a change every particle is told its new colour at
      // once, and from that moment was drawn the other way, as one turning colour: in other steps of faintness, and laid
      // under its neighbours where it had lain among them. Nothing about it had changed yet, and half the picture
      // shifted. Now one that has not yet begun to turn (still all but wholly its old colour) is drawn exactly as before,
      // in its old colour, among the rest.
      const fresh = TURN[p] >= 0.97;
      if (TURN[p] > 0 && !fresh) { turning.push(p, seenAs, slice > 0 ? 1 + 2 * Math.floor((slice - 1) / 2) : 0); continue; }      // (those turning colour are painted in fewer, thicker slices of depth: see STEPS)
      const far = view.depth && z > 1.6 ? 1 : 0;
      buckets[((slice * 2 * kinds.length + (fresh ? WAS[p] : KIND[p]) + far * kinds.length) * LEVELS) + Math.min(LEVELS - 1, Math.floor(seenAs * LEVELS))].push(p);
    }
    frameNo++;
    // NO TRANSPARENCY, if the page asks (view.solid; off unless set). Craig, 21 November: "Fading out means increasing
    // contrast until it matches the background." A faded particle is then not drawn thinner: it is drawn whole, in a
    // colour that much nearer the page's own. So paint covers paint, and nothing shows through anything.
    // PAINT THAT COVERS MUST BE LAID FROM THE BACK. Craig: "it looks like the water is actually being covered by the
    // hills." So the scene is painted in slices of depth, the farthest first; and within a slice the faintest first.
    const solid = !!view.solid, K2 = kinds.length * 2;
    let turnGroups = null;
    {
      for (let n = 0; n < (solid ? SLICES + 1 : 1) * K2 * LEVELS; n++) {
        const slice = Math.floor(n / (K2 * LEVELS)), r = n % (K2 * LEVELS), c = solid ? r % K2 : Math.floor(r / LEVELS), level = solid ? Math.floor(r / K2) : r % LEVELS;
        if (solid && r === 0) paintTurning(slice);      // those of this slice that are turning colour, under the rest of it
        const list = buckets[(slice * K2 + c) * LEVELS + level], seenAs = (level + 0.5) / LEVELS, alpha = solid ? 1 : seenAs; if (!list.length) continue;
        if (solid && !SOLID[c * LEVELS + level]) SOLID[c * LEVELS + level] = css(SOLIDRGB[c * LEVELS + level] = (c < kinds.length ? shown[c] : far(shown[c - kinds.length])).map((v, i) => PAGE[i] + (v - PAGE[i]) * seenAs));
        ctx.fillStyle = solid ? SOLID[c * LEVELS + level] : c < kinds.length ? colour[c] : distant[c - kinds.length];
        if (view.glow > 0) {                   // EACH PARTICLE'S OWN GLOW, if the page asks for one (view.glow, 0 to 1; 0 unless set): a wider, faint disc under the dot
          ctx.beginPath(); for (const p of list) { const r = SIZE[p] * 1.5; ctx.moveTo(SX[p] + r, SY[p]); ctx.arc(SX[p], SY[p], r, 0, 6.2832); }
          ctx.globalCompositeOperation = 'lighter'; ctx.globalAlpha = Math.min(1, seenAs * 0.2 * view.glow); ctx.fill(); ctx.globalCompositeOperation = 'source-over';      // light adds up where glows overlap
        }
        if (view.dab > 0) {
          // DABS OF PAINT, if the page asks (view.dab, 0 to 1; 0 unless set). Craig: "If these dots are there, they should
          // feel like oil paint." A particle is drawn as a dab with round ends. It moves no particle.
          //   - A STILL particle is a dot. ("If they are motionless then my sense is they should just be dots.") Not a
          //     perfect round one: each is a little longer one way than the other, at an angle of its own, as a touch of
          //     a loaded brush is.
          //   - A MOVING particle's dab is drawn out along the path it has just taken: a curve from where it was a moment
          //     ago to where it is, so on a bend it bends. The faster, the longer: its length is how fast it is going.
          //   - NO TWO ARE ALIKE. Each particle has its own size (three sizes) and its own length for the same speed.
          // Dabs are thicker than dots, so that they touch and overlap as paint does.
          for (const p of list) follow(p);
          ctx.strokeStyle = ctx.fillStyle; paintDabs(list, solid ? SOLIDRGB[c * LEVELS + level] : null, alpha);
          continue;
        }
        ctx.beginPath(); for (const p of list) { const r = SIZE[p] / 2; ctx.moveTo(SX[p] + r, SY[p]); ctx.arc(SX[p], SY[p], r, 0, 6.2832); }
        ctx.globalAlpha = alpha; ctx.fill();
      }
    }
    if (!solid) paintTurning(0);
    // One on its way from one colour to another.
    function paintTurning(slice) {
    if (view.dab > 0 && turning.length) {
      // As dabs, like any other: a particle does not change its shape while it changes its colour. There may be tens of
      // thousands at a change of scene, so they are drawn together: all that go between the same two colours, are as far
      // along, as much seen (each in STEPS steps) and of one size, in one go.
      const K = kinds.length;
      if (!turnGroups) { turnGroups = Array.from({ length: SLICES + 1 }, () => new Map());
        for (let q = 0; q < turning.length; q += 3) { const p = turning[q], own = (p * 2654435761) >>> 0, groups = turnGroups[turning[q + 2]]; follow(p);
          const key = (((KIND[p] * K + WAS[p]) * STEPS + Math.min(STEPS - 1, Math.floor(TURN[p] * STEPS))) * STEPS + Math.min(STEPS - 1, Math.floor(turning[q + 1] * STEPS))) * 3 + own % 3;
          const g = groups.get(key); if (g) g.push(p); else groups.set(key, [p]); } }
      const groups = turnGroups[slice]; if (!groups.size) return;
      ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      const PAGELAB = toLab(PAGE), each = solid ? [...groups].sort((a, b) => Math.floor(a[0] / 3) % STEPS - Math.floor(b[0] / 3) % STEPS) : groups;      // (no transparency: the faintest first)
      for (const [key, list] of each) { const size = key % 3, seen = Math.floor(key / 3) % STEPS, step = Math.floor(key / 3 / STEPS) % STEPS, pair = Math.floor(key / 3 / STEPS / STEPS), a = labShown[Math.floor(pair / K)], b = labShown[pair % K];
        const v = (step + 0.5) / STEPS, u = v * v * (3 - 2 * v);
        const as = (seen + 0.5) / STEPS, back = solid ? as : 1, lab = n => { const v = a[n] + (b[n] - a[n]) * u; return PAGELAB[n] + (v - PAGELAB[n]) * back; };
        ctx.globalAlpha = solid ? 1 : as; ctx.strokeStyle = fromLab(lab(0), lab(1), lab(2));
        // (The colour as three numbers. A canvas gives back '#rrggbb' for a colour set as 'rgb(r, g, b)', and this read it
        //  as that alone: anything that gave it back as it was set had every turning dab near black. Astra, 22 November.)
        const set = String(ctx.strokeStyle), rgb = set[0] === '#' ? [1, 3, 5].map(n => parseInt(set.slice(n, n + 2), 16)) : (set.match(/[\d.]+/g) || [0, 0, 0]).slice(0, 3).map(Number);
        paintDabs(list, solid ? rgb : null, solid ? 1 : as); }
    } else if (slice === 0) for (let q = 0; q < turning.length; q += 3) {
      const p = turning[q], a = labShown[KIND[p]], b = labShown[WAS[p]], v = TURN[p], u = v * v * (3 - 2 * v), r = SIZE[p] / 2;
      ctx.globalAlpha = turning[q + 1]; ctx.fillStyle = fromLab(a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u);
      ctx.beginPath(); ctx.arc(SX[p], SY[p], r, 0, 6.2832); ctx.fill();
    }
    }
  }

  // The colours may be changed as a whole after the view is made: "change" is given each colour as [r, g, b] and gives
  // back the colour to draw it in. (So a brighter or stronger look is in the colours themselves, not a filter laid over.)
  function recolour(change) {
    SOLID = []; SOLIDRGB = []; kinds.forEach((k, i) => { const c = change(hex(k.color)); shown[i] = c; colour[i] = css(c); distant[i] = css(c.map((v, n) => v * 0.62 + [150, 170, 205][n] * 0.38)); labShown[i] = toLab(c); });
  }

  return { draw, resize, view, colour, recolour };
}

return { createView };
})();

// ---------------------------------------------------------------- dabs.js
const { createDabs, createDabView } = (() => {
/* ============================================================
   THE DABS: what is to be painted, said once.

   Every particle that is seen becomes one DAB: three places on the screen (a curve: its start, what it bends toward,
   its end), half its width, and its colour; and the dabs are in the order they are to be painted, the first under
   the last. Everything about how a particle LOOKS is decided here, and nowhere else: where it is on the screen, how
   large, how much of it is seen, which colour that makes it, what is painted over what, and the stroke of one that is
   moving (the places it has really been, which the game says: game.stroke).

   Whoever paints only paints. There are two: the graphics card (draw-card.js: every dab at once) and the browser
   (createDabView, below: a line stroked for each). They are given the very same dabs.

     (There were two drawings that each decided all of this for themselves, draw.js and draw-card.js, and they did not
      agree: a dot on its way was fainter in the one than the other, by 77 to 240 in Astra's measure. Astra, reviewing
      the design, 23 November: "The first step I would actually build is shared dab preparation." What is here is the
      card's own, moved; nothing in it was changed in the moving. draw.js is still there, for the older pages that
      ask for what only it draws: trails, see-through paint, a glow.)

   IT CHANGES NOTHING IN THE GAME. It reads the game's state and asks it for strokes; it keeps nothing from one
   picture to the next.
   ============================================================ */
function createDabs(game, universe) {
  const { X, Y, Z, KIND, SHOWN, FAINT, SCALE, TRAVELS, BACK, SEEN, WAS, TURN, RUNS } = game.particles, CAP = game.CAP, kinds = game.kinds, K = kinds.length;
  const hex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const css = c => 'rgb(' + c.map(Math.round).join(',') + ')';
  const shown = kinds.map(k => hex(k.color)), colour = shown.map(css);
  // (Going from one colour to another is done in OKLab, as in draw.js.)
  const lin = v => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const unlin = v => Math.round(255 * Math.max(0, Math.min(1, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)));
  const toLab = c => { const r = lin(c[0]), g = lin(c[1]), b = lin(c[2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]; };
  const labShown = shown.map(toLab);
  const PAGE = [11, 12, 15], PAGELAB = toLab(PAGE);
  // The same steps as draw.js: of faintness; of faintness and of the turn, for one turning colour; of depth; of a stroke's past.
  const LEVELS = 24, STEPS = 8, SLICES = 40, ZFAR = 3, ZNEAR = -2, CAMERA = 4.2;
  const SX = new Float32Array(CAP), SY = new Float32Array(CAP), SIZE = new Float32Array(CAP), ALPHA = new Float32Array(CAP);
  const view = { yaw: 0, pitch: 0, spin: false, perspective: true, depth: false, size: 0.65, at: [0, 0, 0], zoom: 1, width: 0, height: 0, dpr: 1, glow: 0, trail: 0, dab: 0.7, dabMost: 6, solid: true, deep: 0, dark: 0, darkFrom: -0.7, darkOver: 2.2 };
  // WHAT IS PAINTED OVER WHAT. As in draw.js: from the back of the scene to the front, in slices of depth; in a slice,
  // first those turning colour (the faintest first), then the rest, the faintest first, colour by colour; and of one
  // colour, the three sizes in turn. Every particle is given its place in that order as one number, and they are put
  // in order by counting: no comparing.
  const PER = STEPS * 3 + LEVELS * K * 3, COUNT = new Uint32Array((SLICES + 1) * PER + 1), PLACE = new Uint32Array(CAP), LIVE = new Uint32Array(CAP), ORDER = new Uint32Array(CAP);
  // The colour a particle is drawn in, as one number (red, green, blue). Worked out when first wanted, and kept.
  let SOLID = new Int32Array(K * LEVELS).fill(-1), TURNED = new Map();
  const solidOf = (c, level) => { let v = SOLID[c * LEVELS + level]; if (v < 0) { const seenAs = (level + 0.5) / LEVELS, r = shown[c].map((v, i) => Math.round(PAGE[i] + (v - PAGE[i]) * seenAs)); v = SOLID[c * LEVELS + level] = r[0] | r[1] << 8 | r[2] << 16; } return v; };
  const turnedOf = (kind, was, step, seen) => { const key = ((kind * K + was) * STEPS + step) * STEPS + seen; let v = TURNED.get(key);
    if (v === undefined) { const a = labShown[kind], b = labShown[was], t = (step + 0.5) / STEPS, u = t * t * (3 - 2 * t), as = (seen + 0.5) / STEPS, lab = n => { const v = a[n] + (b[n] - a[n]) * u; return PAGELAB[n] + (v - PAGELAB[n]) * as; };
      const L = lab(0), A = lab(1), B = lab(2), l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3, m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3, s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
      v = unlin(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s) | unlin(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s) << 8 | unlin(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s) << 16; TURNED.set(key, v); }
    return v; };

  const EACH = 32, bytes = new ArrayBuffer(CAP * EACH), F = new Float32Array(bytes), U = new Uint32Array(bytes);      // a dab: seven numbers and its colour

  // THE DABS OF ONE PICTURE, for a canvas so many pixels wide and high. It gives how many there are; they are in "F"
  // and "U" (the same bytes), eight numbers each, in the order they are to be painted, the first under the last.
  function prepare(wide, high) {
    const cy = Math.cos(view.yaw), sy = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch);
    const scale = Math.min(view.width, view.height * 1.1) * 0.36 * view.dpr * view.zoom, ax = view.at[0], ay = view.at[1], az = view.at[2], mx = wide / 2, my = high * 0.47;
    // 1. EVERY PARTICLE: where it is on the screen, how large, how much of it is seen, and its place in the order. (As draw.js.)
    COUNT.fill(0); let live = 0;
    for (let p = 0; p < CAP; p++) {
      if (SHOWN[p] <= 0) continue;
      const px = X[p] - ax, py = Y[p] - ay, pz = Z[p] - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp;
      const f = view.perspective ? CAMERA / (CAMERA + z) : 1; SX[p] = mx + x * f * scale; SY[p] = my + y * f * scale;
      // HOW LARGE, BY HOW FAR OFF (view.deep, 0 to 1). At 1, as the stage has it, a dab is as much smaller or larger as
      // the view makes everything at its depth. At 0, hardly at all: a fifth smaller for the farthest things, and no
      // larger for near ones. (Craig, 21 November: "what about z index strokes? Do they change size with camera
      // depth?"; and having tried both on the playground: "Depth is better".)
      const settledSize = Math.max(0.8, Math.min(1, 1.3 * CAMERA / (CAMERA + Math.max(0, z))));
      SIZE[p] = 2.4 * 1.1 * (view.deep > 0 ? settledSize + (f - settledSize) * view.deep : settledSize) * view.dpr * view.size * SCALE[p];      // (and by what share of its own size its entity is shown at: game.js, part 9)
      const sunk = view.dark > 0 ? 1 - view.dark * Math.max(0, Math.min(1, (z - view.darkFrom) / view.darkOver)) : 1;
      const alpha = SHOWN[p] * FAINT[p] * SEEN[p] * 0.95 * sunk; if (alpha < 0.03) continue;
      // (THE ORDER IT IS PAINTED IN goes by how deep it is and how much farther back it is painted, "BACK", together:
      //  game.js. Where it is, how big and how dark go by how deep it is alone.)
      const slice = 1 + Math.max(0, Math.min(SLICES - 1, Math.floor((ZFAR - z - BACK[p]) / (ZFAR - ZNEAR) * SLICES))), size = ((p * 2654435761) >>> 0) % 3, fresh = TURN[p] >= 0.97;
      // (One that has not yet begun to turn is drawn exactly as before, in its old colour, among the rest: see draw.js.
      //  Those turning are painted in fewer, thicker slices of depth.)
      const place = TURN[p] > 0 && !fresh ? (1 + 2 * Math.floor((slice - 1) / 2)) * PER + Math.min(STEPS - 1, Math.floor(alpha * STEPS)) * 3 + size
        : slice * PER + STEPS * 3 + (Math.min(LEVELS - 1, Math.floor(alpha * LEVELS)) * K + (fresh ? WAS[p] : KIND[p])) * 3 + size;
      ALPHA[p] = alpha; PLACE[p] = place; COUNT[place + 1]++; LIVE[live++] = p;
    }
    for (let n = 1; n < COUNT.length; n++) COUNT[n] += COUNT[n - 1];
    for (let n = 0; n < live; n++) { const p = LIVE[n]; ORDER[COUNT[PLACE[p]]++] = p; }
    // 2. EVERY DAB, in that order. A STROKE IS THE PATH ITS PARTICLE HAS JUST TRAVELLED: the very places it was at (see
    // draw.js, where this was settled). One not on a path is a dot, a little longer one way than the other.
    const string = 1 / (scale || 1), T = game.strokeAt, wider = 1 + 0.9 * view.dab;
    const onScreen = (wx, wy, wz, into) => { const px = wx - ax, py = wy - ay, pz = wz - az, x = px * cy + pz * sy, back = -px * sy + pz * cy, y = py * cp - back * sp, z = py * sp + back * cp, f = view.perspective ? CAMERA / (CAMERA + z) : 1; into[0] = mx + x * f * scale; into[1] = my + y * f * scale; };
    const M1 = [0, 0], M2 = [0, 0];
    for (let n = 0; n < live; n++) {
      const p = ORDER[n], q = p * 3, x = X[p], y = Y[p], z = Z[p], own = (p * 2654435761) >>> 0, o = n * 8, sx = SX[p], sy2 = SY[p];
      const turn = ((own >>> 16) % 256) / 255 * Math.PI, bit = SIZE[p] * (0.08 + 0.32 * ((own >>> 24) % 256) / 255) * view.dab, bx = Math.cos(turn) * bit, by = Math.sin(turn) * bit;
      let long = 0;      // how long it is drawn, if it is drawn out into a stroke
      if (!RUNS[p]) { F[o] = sx - bx; F[o + 1] = sy2 - by; F[o + 2] = sx; F[o + 3] = sy2; F[o + 4] = sx + bx; F[o + 5] = sy2 + by; }
      else {
        const most = view.dabMost * SIZE[p] * string * (0.55 + 0.9 * ((own >>> 8) % 256) / 255);      // how long its dab may be
        // Where it has been, for as long as its tail and no longer than its dab may be: the dots say (game.js, "stroke").
        // The dab is the curve through where it is, the place half way back, and the place at the end.
        game.stroke(p, most); const hx = T[0], hy = T[1], hz = T[2], ex = T[3], ey = T[4], ez = T[5];
        onScreen(2 * hx - (x + ex) / 2, 2 * hy - (y + ey) / 2, 2 * hz - (z + ez) / 2, M1); onScreen(ex, ey, ez, M2);
        // (Until it has moved a pixel or two it is the resting dot EXACTLY; then the one becomes the other over the next few pixels.)
        const far = Math.sqrt((sx - M2[0]) * (sx - M2[0]) + (sy2 - M2[1]) * (sy2 - M2[1])), lack = Math.max(0, Math.min(1, 1 - (far - 1.5 * view.dpr) / (3 * view.dpr))), grown = 1 - lack, ox = bx * lack, oy = by * lack;
        F[o] = sx + (M2[0] - sx) * grown - ox; F[o + 1] = sy2 + (M2[1] - sy2) * grown - oy; F[o + 2] = sx + (M1[0] - sx) * grown; F[o + 3] = sy2 + (M1[1] - sy2) * grown; F[o + 4] = sx + ox; F[o + 5] = sy2 + oy;
        long = Math.hypot(F[o + 2] - F[o], F[o + 3] - F[o + 1]) + Math.hypot(F[o + 4] - F[o + 2], F[o + 5] - F[o + 3]);
      }
      // PAINT THAT IS TRAVELLING GIVES NO MORE LIGHT THAN IT DID AS A DOT. A dab on its way from one scene to the next is
      // drawn out into a stroke, which covers more of the picture; so it is as much FAINTER as it covers more. (What it
      // covers: its length by its width, and its two round ends.)
      //   (A stroke was as strong as the dot. At a change of scene, when thousands of dabs set out at once, the whole
      //    picture was a quarter brighter for a second. Craig, 22 November: "There is a SLIGHT flash when animating
      //    between scenes ... Colors get brighter??" Thinner was tried beside fainter; Craig: "Fainter is better.")
      // PAINT THAT RUNS ALONG ITS OWN LINE IS AS STRONG AS EVER: a wave, a river. Its stroke is how it is painted, and
      // its strength was settled by eye as a stroke.
      //   (For an hour every stroke was made fainter, a running line's too. A sea is half strokes: it was little more
      //    than half as bright. Craig: "the waves scene is super faded." Claude had measured the valley, 2%, and not the sea.)
      const half = SIZE[p] * wider * (own % 3 === 0 ? 0.72 : own % 3 === 1 ? 1 : 1.38) / 2; let a = ALPHA[p];
      // (How much it is paint in transit is the dots' to say: game.particles.TRAVELS, which comes and goes over a moment.)
      if (TRAVELS[p] > 0 && long > 2 * bit) a *= 1 - TRAVELS[p] * (1 - (4 * half * bit + Math.PI * half * half) / (2 * half * long + Math.PI * half * half));
      F[o + 6] = half;
      const fresh = TURN[p] >= 0.97;
      U[o + 7] = TURN[p] > 0 && !fresh ? turnedOf(KIND[p], WAS[p], Math.min(STEPS - 1, Math.floor(TURN[p] * STEPS)), Math.min(STEPS - 1, Math.floor(a * STEPS))) : solidOf(fresh ? WAS[p] : KIND[p], Math.min(LEVELS - 1, Math.floor(a * LEVELS)));
    }
    return live;
  }

  // The colours may be changed as a whole after the view is made (as in draw.js).
  function recolour(change) { SOLID.fill(-1); TURNED = new Map(); kinds.forEach((k, i) => { const c = change(hex(k.color)); shown[i] = c; colour[i] = css(c); labShown[i] = toLab(c); }); }

  return { prepare, view, colour, recolour, F, U, bytes, PAGE, EACH };
}

// THE BROWSER PAINTS THEM: for where the graphics card cannot. Each dab is a curve stroked at its width, with round ends,
// in its colour; in the order given. (The card softens a dab's edge by its own sum and the browser by its own: the
// pictures are the same dabs, and not the same to the last pixel.)
function createDabView(canvas, game, universe) {
  const ctx = canvas.getContext('2d', { alpha: false }), dabs = createDabs(game, universe), view = dabs.view, F = dabs.F, U = dabs.U, PAGE = dabs.PAGE;
  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }
  function draw() {
    const live = dabs.prepare(canvas.width, canvas.height);
    ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalAlpha = 1; ctx.fillStyle = 'rgb(' + PAGE.join(',') + ')'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    // (Dabs that follow one another in the same colour and width are one path: the browser strokes it in one go.)
    let colour = -1, wide = -1, open = false;
    for (let n = 0; n < live; n++) { const o = n * 8, c = U[o + 7] & 0xffffff, w = Math.max(1, Math.round(F[o + 6] * 4) / 2);
      if (c !== colour || w !== wide) { if (open) ctx.stroke(); colour = c; wide = w; ctx.strokeStyle = 'rgb(' + (c & 255) + ',' + (c >> 8 & 255) + ',' + (c >> 16 & 255) + ')'; ctx.lineWidth = w; ctx.beginPath(); open = true; }
      ctx.moveTo(F[o], F[o + 1]); ctx.quadraticCurveTo(F[o + 2], F[o + 3], F[o + 4], F[o + 5]); }
    if (open) ctx.stroke();
  }
  return { draw, resize, view, colour: dabs.colour, recolour: dabs.recolour };
}


return { createDabs, createDabView };
})();

// ---------------------------------------------------------------- draw-card.js
const { createCardView } = (() => {
/* ============================================================
   THE GRAPHICS CARD PAINTS THE DABS.

   Craig, 21 November, of what to do next for speed: "WebGL drawing".

   What is to be painted is said by dabs.js, once, for whoever paints. This hands the graphics card every dab at once,
   and the card colours the pixels each one covers. It decides nothing about how a particle looks.

     (It decided all of it, as draw.js did, each for itself. See dabs.js.)

   A dab's edge is softened by the card's own sum. The curve of a dab is worked out for each pixel near it.
   ============================================================ */
function createCardView(canvas, game, universe) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, depth: false, stencil: false, powerPreference: 'high-performance' });
  if (!gl) return null;
  // WHAT IS TO BE PAINTED is said by the dabs (dabs.js): this only paints it.
  const dabsOf = createDabs(game, universe), view = dabsOf.view, F = dabsOf.F, PAGE = dabsOf.PAGE, EACH = dabsOf.EACH, CAP = game.CAP;

  // THE CARD'S PART. Each dab is given to it as three places on the screen (a curve: its start, what it bends toward,
  // its end), half its width, and its colour. The card covers the dab with a small rectangle, and for each pixel in it
  // works out how far that pixel is from the curve: within half the width, it is paint.
  // (All of it is made in "setUp", so that it can be made again: see LOST below.)
  let program, vao, dabs, canvasIs;
  function setUp() {
  program = (() => {
    const make = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const p = gl.createProgram();
    gl.attachShader(p, make(gl.VERTEX_SHADER, `#version 300 es
      layout(location = 0) in vec2 corner; layout(location = 1) in vec2 p0; layout(location = 2) in vec2 p1; layout(location = 3) in vec2 p2; layout(location = 4) in float halfWide; layout(location = 5) in vec4 paint;
      uniform vec2 canvas; out vec2 at; flat out vec2 a; flat out vec2 b; flat out vec2 c; flat out float h; flat out vec3 col;
      void main() { vec2 lo = min(p0, min(p1, p2)) - halfWide - 1.5, hi = max(p0, max(p1, p2)) + halfWide + 1.5; at = mix(lo, hi, corner);
        a = p0; b = p1; c = p2; h = halfWide; col = paint.rgb; gl_Position = vec4(at.x / canvas.x * 2.0 - 1.0, 1.0 - at.y / canvas.y * 2.0, 0.0, 1.0); }`));
    gl.attachShader(p, make(gl.FRAGMENT_SHADER, `#version 300 es
      precision highp float; in vec2 at; flat in vec2 a; flat in vec2 b; flat in vec2 c; flat in float h; flat in vec3 col; out vec4 o;
      float toLine(vec2 p, vec2 from, vec2 to) { vec2 along = to - from, off = p - from; return length(off - along * clamp(dot(off, along) / max(dot(along, along), 1e-8), 0.0, 1.0)); }
      void main() { float d = 1e9; vec2 was = a;
        for (int i = 1; i <= 6; i++) { float t = float(i) / 6.0; vec2 now = mix(mix(a, b, t), mix(b, c, t), t); d = min(d, toLine(at, was, now)); was = now; }
        float cover = clamp(h - d + 0.5, 0.0, 1.0); if (cover <= 0.0) discard; o = vec4(col * cover, cover); }`));
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p)); return p; })();
  vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  const corners = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, corners); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  dabs = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, dabs); gl.bufferData(gl.ARRAY_BUFFER, dabsOf.bytes.byteLength, gl.DYNAMIC_DRAW);
  [[1, 2, 0], [2, 2, 8], [3, 2, 16], [4, 1, 24]].forEach(([at, many, from]) => { gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, many, gl.FLOAT, false, EACH, from); gl.vertexAttribDivisor(at, 1); });
  gl.enableVertexAttribArray(5); gl.vertexAttribPointer(5, 4, gl.UNSIGNED_BYTE, true, EACH, 28); gl.vertexAttribDivisor(5, 1);
  canvasIs = gl.getUniformLocation(program, 'canvas');
  }
  setUp();
  // LOST. A phone may take the graphics card away from a page (when it is put in the background, or the phone is short
  // of memory) and give it back later. Craig, 21 November: "people will use this on their mobile phones". While it is
  // gone nothing is drawn; when it is given back, the card's part is made again and the drawing goes on.
  canvas.addEventListener('webglcontextlost', event => event.preventDefault());
  canvas.addEventListener('webglcontextrestored', setUp);

  function resize() {
    view.dpr = Math.min(2, window.devicePixelRatio || 1); view.width = canvas.clientWidth; view.height = canvas.clientHeight;
    canvas.width = Math.round(view.width * view.dpr); canvas.height = Math.round(view.height * view.dpr);
  }

  function draw() {
    if (gl.isContextLost()) return;
    const live = dabsOf.prepare(canvas.width, canvas.height);
    // 3. THE CARD paints them, the first under the last.
    gl.viewport(0, 0, canvas.width, canvas.height); gl.clearColor(PAGE[0] / 255, PAGE[1] / 255, PAGE[2] / 255, 1); gl.clear(gl.COLOR_BUFFER_BIT);
    if (!live) return;
    gl.useProgram(program); gl.uniform2f(canvasIs, canvas.width, canvas.height); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, dabs); gl.bufferSubData(gl.ARRAY_BUFFER, 0, F, 0, live * 8);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, live);
  }

  return { draw, resize, view, colour: dabsOf.colour, recolour: dabsOf.recolour };
}


return { createCardView };
})();

// ---------------------------------------------------------------- the stage
// THE STAGE: the one way in. A canvas with a picture playing on it.
//
// Everything a page used to set for itself is settled here, once (SETTLED). A page says what is shown and by which wind:
//
//     const stage = createStage(canvas, [every scene that will be shown]);
//     stage.show(scene, 'swirl');
//     stage.run();
//
// (This file is joined on to the four sources by build.mjs; createGame, createView, layersFile, WINDS and windsFile are theirs.)

// WHAT IS SETTLED. Each was settled by Craig's eye on the winds playground (demos/winds), 21 November.
//   EVERY ONE OF THEM MAY BE GIVEN TO createStage, to have it otherwise on one stage. All but seven may also be turned
//   while it plays (stage.set). Those seven decide what the stage is made of, and are marked "(made)": how many
//   particles there are, the palette and its colours, how far apart the layers were made to stand.
const SETTLED = {
  // the engine
  budget: 48000,        // (made) the most particles a scene may have
  nearby: 0.08,         // how close to its place the ether puts a new particle
  sight: 0,             // a travelling particle is seen all the way (a journey has its own fade)
  amount: 2.5,          // how many particles for the paint there is
  closeness: 0.2,       // how far from their places particles settle
  wandering: 0.3,       // how much a settled particle roams
  flow: 1,              // how fast paint runs along its lines (a river, a sky): 1 as each line says, 0.5 half as fast, 0 still
  sway: 1,              // how fast things swing: wings, a boat's rocking, strokes that slide, a line that goes to and fro. The same way
  apart: 1.6,           // (made) how far apart in depth a scene's layers stand
  colours: 64,          // (made) one palette for every scene of a book, so a change of scene is an ordinary one
  // a change of scene
  journey: 6,           // seconds a journey takes, and so how quick a change of scene is: a wind's waits are shares of it. (6 at first. Then 2: Craig, 22 November: "the transitions should be pretty quick ... Since it's all faded out, we can be a little bit more quick about this." Then 6 again: Craig, 24 November, of the storybook: "I would love the transitions to feel more like wind; right now they're too fast. And I can't really see what's going on.")
  fade: 0.6,            // how much of a particle is lost to sight on its way: six tenths. It dims as it leaves, is seen that dimly all the way, and comes up in full only where its place is. (0.85 at first; then 1, all of it, so that nothing of the wind was seen. Craig, 24 November: "I can't really see what's going on.")
  leaves: 1,            // seconds paint takes to dim when it leaves the place it was, whether it is to be used again or not. (It was a share of the way, three tenths: half of a boat's dots went more than her own width in plain sight. Craig, 23 November: "they should just fade out ... Or split apart even further." Then 0.3 seconds; and 1 with the slower journey, 24 November.)
  comes: 0.33,          // seconds paint takes to come up, once it is in its place: after a journey, or new
  wind: 'ribbons',      // the wind a change comes by, if it names none
  away: 'fade',         // how paint goes that nobody has a place for, if the wind does not say (it goes out where it is; 'dust' at first, each pushed its own way and four seconds in going): 'dust', 'fade', 'rise', 'fall', 'scatter' (winds.js, AWAYS)
  // the drawing
  dab: 0.7,             // a particle is a dab of paint
  size: 0.6,            // how large (0.88 at first; Craig, 21 November: "making the dots more thin. Just so that they feel a little bit more subtle")
  fewer: 1,             // (made) how much the number of particles follows the size of the picture (0: not at all; 1: a picture half as wide has half as many)
  fewest: 0.3,          // (made) but never less than this share of them
  sizeAt: 495,          // the size of picture that "size" was settled at (pixels to one unit of the scene; the playground on Craig's screen). On a smaller picture a dab is smaller by the same share, so a phone's picture is the same picture, smaller. (0: a dab is the same size on any picture, as it was.) Craig, 21 November, on his phone: "Yes, right size"
  deep: 1,              // how much a dab's size follows how far off it is (1: as the view makes everything at that depth; 0: hardly). Craig, 21 November, having tried both: "Depth is better"
  turned: 0,            // how far round the view is turned, in turns of a circle (0: straight on, as a book is read). For looking: the scene is a place with depth, seen from the front.
  tilted: 0,            // ... and how far it is tipped up or down, the same way (0: level)
  longest: 6,           // the longest a moving dab is drawn, in its own widths (four at 0.88: the same length of stroke, thinner)
  bright: 2,            // (made) every colour that much brighter ...
  strong: 1.65,         // (made) ... and that much stronger
  dark: 1,              // darker further back (not for a scene that shows depth by haze)
  fill: 0.96,           // how much of its canvas a scene fills
  drawing: 'card',      // who draws it: 'card' (the graphics card, every dab at once) or 'canvas' (the browser, a line stroked for each). Either paints the very same dabs (dabs.js). Where the card cannot draw, the browser does. (Craig, 21 November, of the two side by side: "Yes, the same"; "Yes, settle it")
  pickAtOnce: 5000,     // how many particles pick their new place in one step of a change (all at once froze the picture for a fifth of a second)
};

// THE CLOCK. Two rules.
//   1. The picture keeps time with the world: as many seconds go by in it as have gone by. A picture that took long
//      to make is followed by more than one step of the rules, none longer than a thirtieth of a second (a longer step
//      is not safe for them), up to three. So down to ten pictures a second it keeps time; slower than that it plays
//      slower, and says so by its numbers ("took").
//        (It used to count no more than a thirtieth of a second for any picture, whatever had gone by: at twenty
//         pictures a second, as on a slow phone, everything played at two thirds of its speed. Astra, 21 November.)
//   2. Work that is not a picture takes no time in the picture. Showing a scene, or making one, is tens of thousandths
//      of a second in which no picture is drawn. What it took is told to the clock ("out"), or the clock times it
//      ("apart"), and that much of the time gone by is not counted, in whichever picture it turns up. So the picture
//      pauses for the work and does not then leap to catch up.
//        (It was counted. A tap held the picture still for 80 to 140 thousandths of a second and the next picture then
//         took three steps at once. Craig, 22 November, again and again: "janky", "still flashing". It only happens
//         live: every film of it, taken step by step, was smooth. Claude first set the clock back a sixtieth of a
//         second at the next picture. Astra, reviewing: the moment a picture is stamped with may be old already, so
//         the leap came one picture later; a sixtieth is not what every screen keeps; and a scene the engine shows by
//         itself did not pass that way at all. Held now by test/clock.test.mjs, with a clock that is told the time.)
// "tick": a picture is to be made at this moment (thousandths of a second). It says how many seconds go by in it and in
// how many steps. "timeNow": what tells the time, for "apart".
// WHAT A PAGE'S ADDRESS MAY SAY: any settled number or name, by its name ("...?flow=0.3&journey=3&away=rise"). For trying things by eye,
// on any page, the same way. Give what this returns to createStage.
//   (Each page had its own list of the names it would take, and no two lists were alike.)
function settledFrom(search) { return Object.fromEntries([...new URLSearchParams(search)].filter(([k, v]) => v !== '' && (typeof SETTLED[k] === 'string' || (typeof SETTLED[k] === 'number' && isFinite(Number(v))))).map(([k, v]) => [k, typeof SETTLED[k] === 'string' ? v : Number(v)])); }

function createClock(timeNow = () => performance.now()) {
  let last = null, owed = 0;
  const out = took => { owed += Math.max(0, took); };
  const apart = work => { const from = timeNow(); try { return work(); } finally { out(timeNow() - from); } };
  // (Work done before the first picture is owed by no picture: there was no picture for it to hold up.)
  const tick = now => { if (last === null) owed = 0; const gone = last === null ? 0 : Math.max(0, now - last), less = Math.min(owed, gone); last = now; owed -= less;
    const dt = Math.min(0.1, (gone - less) / 1000); return { dt, steps: Math.ceil(dt / 0.034) }; };
  return { tick, out, apart };
}

function createStage(canvas, scenes, wants = {}) {
  const S = { ...SETTLED, ...wants };
  const palette = layersFile.share(scenes, S.colours);
  // A SMALL PICTURE HAS FEWER PARTICLES. Craig, 22 November, with a story on a phone: "performance is really bad", and:
  // "we don't need to increase brightness, just reduce particle count." A phone's picture is well under half as wide
  // as the one all this was settled on, and its dabs are sized to it already (see "fit"); so it is made of as many
  // fewer particles as it is narrower. Everything has its share fewer, a character with the rest. It is settled once,
  // when the stage is made: a picture that changes size afterwards keeps the count it began with.
  const unitOf = (w, h) => S.fill * Math.min(w / 2.4, h / (2.4 * 0.75)), smallOf = unit => S.sizeAt > 0 && unit > 0 ? Math.min(1, unit / S.sizeAt) : 1;
  S.share = Math.max(S.fewest, Math.min(1, smallOf(unitOf(canvas.clientWidth, canvas.clientHeight)) ** S.fewer));
  // ("engine": another engine may be given to play the same stage, for trying one beside the other: it is made, and
  //  asked, exactly as the settled one is.)
  const game = (wants.engine || createGame)(palette.universe, { budget: Math.round(S.budget * S.share), nearby: S.nearby, sight: S.sight, path: S.journey, pathFade: S.fade, pathLeaves: S.leaves, comes: S.comes, pickAtOnce: S.pickAtOnce });
  game.amount = S.amount * S.share; game.closeness = S.closeness; game.wandering = S.wandering; game.pace = S.flow; game.swinging = S.sway;
  // THE DRAWING. There may be two, of the same picture: the browser's (draw.js) and the graphics card's (draw-card.js).
  // Each is made when first asked for, and dressed alike with what is settled. A canvas can be drawn on in one way
  // only, so the second is given a canvas of its own, a twin of the first in the same place; the one not in use is hidden.
  const sights = {}, name = canvas.id; let sight, view;
  const dress = s => { const v = s.view; v.spin = false; v.yaw = S.turned * 2 * Math.PI; v.pitch = S.tilted * 2 * Math.PI; v.depth = false; v.deep = S.deep;
    v.dab = S.dab; v.size = S.size; v.dabMost = S.longest; v.darkFrom = -0.7 * S.apart; v.darkOver = 2.2 * S.apart;
    s.recolour(([r, g, b]) => { const lit = [r, g, b].map(v => Math.min(255, v * S.bright)), grey = 0.2126 * lit[0] + 0.7152 * lit[1] + 0.0722 * lit[2];
      return lit.map(v => Math.max(0, Math.min(255, grey + (v - grey) * S.strong))); }); };
  const make = (how, on) => how === 'card' ? createCardView(on, game, palette.universe) : createDabView(on, game, palette.universe);      // (either paints the same dabs: dabs.js)
  const drawWith = how => {
    if (!sights[how]) { let on = canvas, s = null;
      // (what a page listens for on its canvas is not on a twin: the settled drawing has the page's own canvas)
      if (sight) { on = canvas.cloneNode(false); on.removeAttribute('id'); canvas.after(on); }
      try { s = make(how, on); } catch (error) { console.warn('particle-game: ' + error.message); }
      if (!s) { if (on !== canvas) on.remove();
        // THE CARD CANNOT DRAW HERE (an old phone or browser). If nothing is drawing yet, the browser draws, as it always could.
        if (how !== 'card' || sight) throw new Error('This browser cannot draw with the graphics card');
        how = 'canvas'; s = make(how, canvas); }
      s.canvas = on; dress(s); sights[how] = s; }
    S.drawing = how;
    const dark = view ? view.dark : S.dark; sight = sights[how]; view = sight.view; view.dark = dark;
    // (The one in use has the canvas's name, so that what a page's styles say of it holds for either.)
    for (const k in sights) { const c = sights[k].canvas; c.style.display = 'none'; c.removeAttribute('id'); }
    if (name) sight.canvas.id = name; sight.canvas.style.display = '';
    if (going) fit(); };
  const everyView = turn => { for (const k in sights) turn(sights[k].view); };

  let going = false;
  drawWith(S.drawing);

  // A scene as the game wants it, as it stands on this stage: its entities (every layer is one) and their shapes.
  // (Kept: a scene is made so once.) "some": only these of its layers, the rest still there for one to stand on.
  // (And whether it shows depth by haze is remembered with what was made of it: see "showScene".)
  const made = new WeakMap(), told = (of, one) => { if (of.haze) one.hazy = true; return one; };      // (said on what was made, so that a copy of it says so too)
  const scene = (of, some) => { if (some) return told(of, layersFile.scene({ ...of, apart: S.apart, layers: some, among: of.layers }, palette.names));
    if (!made.has(of)) made.set(of, told(of, layersFile.scene({ ...of, apart: S.apart }, palette.names))); return made.get(of); };
  // The same scene's shapes on the page, with no frames said: for a page that only wants to look at them.
  const shapes = of => layersFile.shapes({ ...of, apart: S.apart }, palette.names);
  const windOf = by => windsFile.settings((typeof by === 'string' ? WINDS[by] : by) || WINDS[S.wind], { away: S.away });
  // SHOW a scene, by a wind ("by": a wind's id, or a wind; left out, the settled one). What is in the next scene too
  // (the same id) is taken from where it is to where the next scene has it, by the game, with its paint.
  // (Either is work that is not a picture: see THE CLOCK.)
  const clock = createClock();
  let darkTo = S.dark, shown = false, hazy = false;
  const put = (made, by) => { hazy = !!made.hazy; darkTo = hazy ? 0 : S.dark; if (!shown) view.dark = darkTo; shown = true; game.show(made, windOf(by)); };
  const showScene = (made, by) => clock.apart(() => put(made, by));
  const showShapes = (list, by) => clock.apart(() => game.show({ shapes: list }, windOf(by)));
  // (How much darker things are further back differs from scene to scene. It goes over to the new scene's by degrees,
  //  through the change: set at once, everything in place grew lighter or darker at the click.)
  //  ONE WAY, whichever way a scene comes to be shown: "show" is "showScene" of what "scene" makes.
  //  ("show" set it and "showScene" did not: a page that made a scene itself and showed it had the last scene's dark. Astra, 22 November.)
  const show = (of, by) => clock.apart(() => put(scene(of), by));
  // EVERY SCENE IS MADE BEFORE THE FIRST IS SHOWN, and the game is told them all ("fits"): so how much paint each thing
  // has is settled once for the whole story, and a beat shown for the first time has only to be shown, not made as well.
  //   (They were made as each was first shown: a tap held the picture 80 to 140 thousandths of a second. Then ahead, on
  //    a timer, while the first beat played: that moved the work into the picture's first seconds, by a number that was
  //    a guess. Astra, 22 November: gaps of 22 to 28 thousandths between pictures. Now it is before there is a picture.)
  game.fits(scenes.map(of => scene(of)));

  // The canvas may change size: the scene is fitted to it again.
  // A DAB IS SIZED TO THE PICTURE. Craig, 21 November, seeing the book on a phone: "the strokes can be much, much smaller
  // on device". A dab was so many pixels wide whatever the picture's size: on a phone the picture is a third as wide
  // and its dabs were not, so each was three times too large for it.
  let small = 1; const sized = () => everyView(w => { w.size = S.size * small; });
  const fit = () => { sight.resize(); const unit = unitOf(view.width, view.height); view.zoom = unit / (Math.min(view.width, view.height * 1.1) * 0.36);
    small = smallOf(unit); sized(); };
  // RUN: keep it playing. "each" is called once before every picture, with the seconds that go by in it (which the rules
  // may take in up to three steps), for a page that moves things itself.
  const took = { rules: 0, drawing: 0 };      // how long a step of the rules and a picture have been taking, in thousandths of a second (evened out)
  function run(each) { if (going) return; going = true; fit(); window.addEventListener('resize', fit);
    // (A scene the engine shows by itself, in a step, is the same work that is not a picture: the engine shows it
    //  through the clock, which times it.)
    game.showing = clock.apart;
    const frame = now => { const { dt, steps } = clock.tick(now); if (each) each(dt); view.dark += (darkTo - view.dark) * Math.min(1, dt * 0.7);
      const t0 = performance.now(); for (let n = 0; n < steps; n++) game.step(dt / steps); const t1 = performance.now(); sight.draw(); const t2 = performance.now();
      if (steps) took.rules += ((t1 - t0) / steps - took.rules) * 0.1; took.drawing += (t2 - t1 - took.drawing) * 0.1; requestAnimationFrame(frame); };
    requestAnimationFrame(frame); }

  // For trying things (a playground's knobs): the settled values may be turned on one stage, by the same names.
  const TURN = { flow: v => { game.pace = v; }, sway: v => { game.swinging = v; }, journey: v => { game.tune({ path: v }); }, fade: v => { game.tune({ pathFade: v }); }, leaves: v => { game.tune({ pathLeaves: v }); }, comes: v => { game.tune({ comes: v }); }, nearby: v => { game.tune({ nearby: v }); }, sight: v => { game.tune({ sight: v }); }, pickAtOnce: v => { game.tune({ pickAtOnce: v }); },
    wind: () => {}, away: v => { if (!windsFile.aways[v]) throw new Error('There is no way of going called ' + v); }, dark: v => { if (!hazy) darkTo = v; }, fill: v => { S.fill = v; if (going) fit(); },      // (wind: the next change that names none comes by it)
    longest: v => everyView(w => { w.dabMost = v; }),
    dab: v => everyView(w => { w.dab = v; }), size: v => { S.size = v; sized(); }, sizeAt: v => { S.sizeAt = v; if (going) fit(); }, drawing: v => drawWith(v), deep: v => everyView(w => { w.deep = v; }), turned: v => everyView(w => { w.yaw = v * 2 * Math.PI; }), tilted: v => everyView(w => { w.pitch = v * 2 * Math.PI; }), amount: v => { game.amount = v * S.share; },      // (as when the stage was made: a small picture has its share of it)
    closeness: v => { game.closeness = v; }, wandering: v => { game.wandering = v; } };
  const set = (name, value) => { if (!(name in SETTLED)) throw new Error('The stage has nothing called ' + name + ' to turn');
    if (!TURN[name]) throw new Error(name + ' is settled when the stage is made: give it to createStage'); TURN[name](value); if (name !== 'drawing') S[name] = value; };

  return { show, scene, showScene, shapes, showShapes, run, fit, set, settled: S, game, palette, took, get view() { return view; }, get sight() { return sight; } };
}

const VERSION = "0.1.0", BUILT_FROM = {"game.js":"c78e505bd1f3","layers.js":"ba2ce80cb7ba","winds.js":"a4b1d743c6dd","draw.js":"8ee444a3f85b","dabs.js":"27db23eb59bb","draw-card.js":"6513a3f6081a","stage.js":"aa1c8ab0932e"};
return { createStage, settledFrom, SETTLED, WINDS, WINDS_LIST, windsFile, layersFile, createGame, createView, createDabs, createDabView, createCardView, journey, VERSION, BUILT_FROM };
})();
