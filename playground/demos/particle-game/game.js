'use strict';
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
if (typeof module !== 'undefined') module.exports = { createGame, NUMBERS, journey };
