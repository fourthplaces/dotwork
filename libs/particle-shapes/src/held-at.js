/* ============================================================
   WHAT IS HELD, AT A MOMENT

   What a top layer holds is settled once, when it is made (held.js): each holding of an entity, with how many
   places it has, where each is on its shape, its colours, and where its entity stands. What that comes to is A
   RECORD for each holding: what it is made of (made.js lists its names). This file works out the points held at a
   moment FROM THOSE RECORDS, and from nothing else. So does the graphics card (card-scene.js): one description,
   two workers-out.

   WHAT IT KEEPS AS IT GOES is only so as not to work the same out twice: where a place that does not move is, and
   the round a place was last in. (How long each line of a holding is, is in its record: measured once, when the
   holding is taken. held.js, "arcsOf".) Asked about any moment, in any order, it says the same. A test holds it.
   ============================================================ */
import { chanceOf, roundSource } from './chance.js';
import { shapeAt, colourOf, sizeOf, alphaOf, profileAt, againBy, TAU } from './shape-at.js';
import { standsAt, swayed, setDown } from './standing.js';
import { THREAD_SAMPLES, solveThreadCurve, sampleThreadAt } from './thread-curve.js';

// Into how many pieces a line is measured along its way (held.js, "arcsOf").
const ARC = 128;
// HOW FAR ALONG A LINE A SHARE OF ITS WAY IS, and what share of its way so far along is: read from
// how much of the line there is at each of its pieces ("arc").
const lengthAt = (arc, u) => {
  const f = Math.max(0, Math.min(1, u)) * ARC,
    k = Math.min(ARC - 1, Math.floor(f));
  return arc[k] + (arc[k + 1] - arc[k]) * (f - k);
};
const shareAt = (arc, l) => {
  let lo = 0,
    hi = ARC;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (arc[mid] <= l) lo = mid;
    else hi = mid;
  }
  const span = arc[lo + 1] - arc[lo];
  return (lo + (span > 0 ? (l - arc[lo]) / span : 0)) / ARC;
};

// HOW LONG IT HAS BEEN, AND HOW LONG IT HAS LEFT. A point on a line begins and, later, is over:
// at the end of its run or of its line. Both are known from the moment alone. So it says how
// long ago it began and how long it is from its end, in the same count of time it is asked in. A
// point that does not run in rounds has always been and will always be. These are facts about
// holding: what is made of them is the layers' underneath.
const ALWAYS = Infinity;

// WHERE A PLACE ON A LINE STANDS IN ITS RUNNING, at a moment: which round it is in, how far into
// that round its paint has gone (in the line's own length), and how long a round is. "holding":
// what it is made of (one whose paint runs along a line). It gives stands(i, moment, into), which
// writes those three, and says FALSE if the place has no line to run.
//
// THIS IS THE ONE SUM FOR IT. What is held at a moment goes by it (below). And so does the
// graphics card, which counts only to seven digits: it is told where each place stands at a
// moment not long before, by this, and carries on from there (card-scene.js, "runningFrom").
function standsOf(holding) {
  const { arrow, spots, seed, arcs } = holding,
    rounds = arrow.run > 0 && arrow.again;
  return function stands(i, moment, into) {
    // (in the line's own length: how far its paint has gone)
    const went = arrow.speed * moment,
      whole = arcs.get(spots[i][1])[ARC];
    if (rounds) {
      const run = arrow.run * whole;
      if (!(run > 0)) return false;
      const r = went / run + chanceOf(seed, i),
        k = Math.floor(r);
      into[0] = k;
      into[1] = (r - k) * run;
      into[2] = run;
      return true;
    }
    if (!(whole > 0)) return false;
    const l = lengthAt(arcs.get(spots[i][1]), spots[i][0]) + went,
      k = Math.floor(l / whole);
    into[0] = k;
    into[1] = l - k * whole;
    into[2] = whole;
    return true;
  };
}

// WHERE A PLACE OF ONE HOLDING IS INSIDE ITS ENTITY, at a moment. "holding": what it is made
// of. It gives inside(i, moment, out), which writes into "out": across, down, deep, its colour,
// which round it is in, how long it has been and how long it has left. It says FALSE if the place
// holds nothing at that moment (its round is over, and the next has not begun).
function insideOf(holding) {
  const { made, arrow, moves, spots, colour, colourNumbers, seed, arcs } = holding,
    // (where a spot of its shape is at a moment, from what the shape is made of)
    at = shapeAt(made),
    arcOf = spot => arcs.get(spot[1]),
    stands = arrow ? standsOf(holding) : null,
    STOOD = [0, 0, 0],
    n = spots.length,
    // (kept as it goes, each worked out once: where a place that does not move is; which round
    // each place was last in, and that round's spot)
    still = moves ? null : new Float32Array(n * 3).fill(NaN),
    round = arrow ? new Int32Array(n) : null,
    roundSpot = arrow ? new Array(n) : null,
    // (a spot to ask the shape with, and a place for it to answer into, written over for each
    // point: so that none is made each time)
    SPOT = [],
    HERE = [0, 0, 0];
  // ROUNDS (3). A place on a line holds one point after another. Where a round begins is said by
  // the line: at its tail, or at a painted place taken by chance. Which place a round has depends
  // only on which place and which round it is.
  function spotOfRound(i, k) {
    // (kept from the last asking, if that was this round. Whether anything is kept is asked of
    // what is kept, and not of a round's number: a round may have any number, before the first
    // moment a number less than none)
    const kept = roundSpot[i];
    if (kept && round[i] === k) return kept;
    const spot = spots[i].slice();
    if (k !== 0)
      againBy(made, arrow.run, spot, roundSource(seed, i, k));
    round[i] = k;
    roundSpot[i] = {
      spot,
      colour: k !== 0 ? colourNumbers[colourOf(made, spot)] : colour[i],
      size: sizeOf(made, spot),
      alpha: alphaOf(made, spot)
    };
    return roundSpot[i];
  }
  // ("held": now. THE DOT IS THE ONE ITS PLACE HOLDS NOW; asked about an earlier moment, it is that
  // same dot, so much less far into its round and never before its beginning.)
  return function inside(i, moment, out, held = moment) {
    let spot = spots[i];
    out[3] = colour[i];
    out[4] = 0;
    out[5] = ALWAYS;
    out[6] = ALWAYS;
    out[7] = sizeOf(made, spot);
    out[8] = alphaOf(made, spot);
    if (!moves) {
      // (a holding that does not move is asked where each of its places is once)
      const o = i * 3;
      if (still[o] !== still[o]) still.set(at(spot, 0, HERE), o);
      out[0] = still[o];
      out[1] = still[o + 1];
      out[2] = still[o + 2];
      return true;
    }
    if (arrow) {
      // (which round it is in, how far into it, and how long a round is: "standsOf", above)
      if (!stands(i, held, STOOD)) return false;
      const k = STOOD[0],
        looped = !!arrow.loop,
        long = STOOD[2],
        delta = held > moment ? Math.abs(arrow.speed) * (held - moment) : 0,
        // (asked where it was: wraps cleanly on a closed loop; otherwise never before round start)
        within = looped
          ? (((STOOD[1] - delta) % long) + long) % long
          : Math.max(0, STOOD[1] - delta),
        runs = !looped && arrow.run > 0 && arrow.again;
      let u, more;
      if (runs) {
        const run = STOOD[2],
          now = spotOfRound(i, k);
        spot = now.spot;
        out[3] = now.colour;
        out[7] = now.size;
        out[8] = now.alpha;
        const arc = arcOf(spot),
          l = lengthAt(arc, spot[0]) + within;
        // (it has come to the end of its line before the end of its run: its round is over)
        if (l >= arc[ARC]) return false;
        u = shareAt(arc, l);
        more = Math.min(run - within, arc[ARC] - l);
      } else {
        const arc = arcOf(spot);
        u = shareAt(arc, within);
        more = long - within;
      }
      out[4] = looped ? 0 : k;
      // (how far it has come and how far it has to go, in its line's own length; and so in time,
      // at the pace it has; a closed loop never fades at its seam)
      const each = Math.abs(arrow.speed);
      out[5] = looped || !(each > 0) ? ALWAYS : within / each;
      out[6] = looped || !(each > 0) ? ALWAYS : more / each;
      if (made.stream) {
        out[7] *= profileAt(made.stream.sizes, u);
        out[8] *= profileAt(made.stream.opacities, u);
      }
      if (made.runs && made.runs.radial) {
        const fi = Math.max(0, Math.min(1, u / 0.16)),
          fo = Math.max(0, Math.min(1, (1 - u) / 0.72));
        out[8] *= fi * fi * (3 - 2 * fi) * fo * fo * (3 - 2 * fo);
      }
      SPOT.length = spot.length;
      for (let j = 1; j < spot.length; j++) SPOT[j] = spot[j];
      SPOT[0] = u;
      spot = SPOT;
    }
    at(spot, moment, out, held);
    return true;
  };
}

// AS ITS FRAME LAYS IT, BUT FOR WHERE AND HOW BIG: a place inside an entity ("into": across, down,
// deep, in shares of its size), stretched and turned as the entity is set, in a scene as deep as
// its scene is ("lay": standing.js, "frameOf"). Written over. A LINE IS MEASURED THROUGH THIS
// (held.js, "arcsOf"): a line on ground that leans back is as long as it is there.
function laid(frame, into) {
  return setDown(frame.lay, into[0], into[1], into[2], into);
}

// WHAT IS HELD AT A MOMENT. "holdings": what each holding is made of, in the order of the number
// its points carry. It has a row for each place of each holding, and no more. It gives:
//   at(moment)   every point that is held then, written into the rows: each where its entity's
//                frame has it (its one standing at the moment: standing.js). It says how many
//                there are
//   points       THE ANSWER: one row for each point that is held
//   keys         A NAME AS THREE NUMBERS, for whoever has many to compare: who holds it ("WHO":
//                the number of its holding), which place of theirs, and which round
//   middles      WHERE THE MIDDLE OF EACH HOLDING'S ENTITY IS at the moment last asked about:
//                across, down and deep, three numbers for each holding, by its number. (What a
//                change turns a thing about: line.js.)
function heldAt(holdings) {
  const room = holdings.reduce((all, holding) => all + holding.spots.length, 0),
    F32 = () => new Float32Array(room),
    points = {
      X: F32(),
      Y: F32(),
      Z: F32(),
      COLOUR: new Uint16Array(room),
      SIZE: F32(),
      STRONG: F32(),
      BEEN: F32(),
      LEFT: F32(),
      BRUSH: F32()
    },
    keys = { WHO: new Int32Array(room), PLACE: new Int32Array(room), ROUND: new Int32Array(room) },
    { X, Y, Z, COLOUR, SIZE, STRONG, BEEN, LEFT, BRUSH } = points,
    { WHO, PLACE, ROUND } = keys,
    each = holdings.map(holding => {
      const isThread = holding.made && holding.made.sum === 'thread';
      return {
        id: holding.id,
        n: holding.spots.length,
        frame: holding.frame,
        strong: holding.strong,
        brush: holding.brush || 0,
        isThread,
        holding: isThread ? holding : null,
        curveBuf: isThread ? new Float32Array(THREAD_SAMPLES * 4) : null,
        inside: isThread ? null : insideOf(holding)
      };
    }),
    // (what "inside" says of one point: nine numbers, written over for each)
    IN = [0, 0, 0, 0, 0, 0, 0, 1, 1],
    CURVE_PT = [0, 0, 0, 0],
    // (and where a whole holding stands at the moment: one table and one place, standing.js)
    STANDS = { by: new Float64Array(9), about: [0, 0, 0] },
    middles = new Float64Array(holdings.length * 3);
  // ("motion": how far every motion goes, as a share of what is said; 1 if not told)
  // ASKED WHERE ITS POINTS WERE ("ago": for a holding by its number and a place of it, how long
  // before the moment, in the same count of time): each point's own motion is as it was then,
  // and ALL THAT CARRIES IT IS HELD AS AT THE MOMENT. The formula, line 3: a streak is the dot's
  // own way. Its own: running along a line, to and fro on one, a short run, sliding along the
  // brush. What carries it: a swing, its frame's motions, where it stands.
  // The same points are held, in the same order, as at the moment itself.
  function at(moment, motion = 1, ago = null) {
    let n = 0;
    for (const item of each) {
      const { id, n: places, frame, strong, brush, inside, isThread, holding, curveBuf } = item;
      const from = n;
      if (isThread) {
        const { made, spots, colour } = holding;
        const anchors = made.targetFrames.map(tf => {
          const { about } = standsAt(tf, moment, motion, STANDS);
          return [about[0], about[1], about[2]];
        });
        solveThreadCurve(anchors, made.curve, curveBuf);
        let mx = 0, my = 0, mz = 0;
        for (const a of anchors) { mx += a[0]; my += a[1]; mz += a[2]; }
        const inv = anchors.length ? 1 / anchors.length : 0;
        middles[id * 3] = mx * inv;
        middles[id * 3 + 1] = my * inv;
        middles[id * 3 + 2] = mz * inv + made.depthOffset;

        const { width, speed, shimmer, loop, depthOffset } = made;
        for (let i = 0; i < places; i++) {
          const spot = spots[i];
          const t = ago ? moment - ago(id, i) : moment;
          const rawU = spot[0] + speed * t;
          const u = loop ? (((rawU % 1) + 1) % 1) : Math.max(0, Math.min(1, rawU));
          sampleThreadAt(curveBuf, u, loop, CURVE_PT);
          const nx = -Math.sin(CURVE_PT[3]);
          const ny = Math.cos(CURVE_PT[3]);
          const wave = 0.5 + 0.5 * Math.sin(u * TAU * 7.0 + spot[5] + t * 2.2);
          const ds = spot[3] * (1.0 + shimmer * (wave * 0.56 - 0.22));
          const da = Math.max(0.08, Math.min(1.0, spot[4] * (1.0 + shimmer * (wave * 0.48 - 0.34))));
          X[n] = CURVE_PT[0] + nx * (spot[1] * width);
          Y[n] = CURVE_PT[1] + ny * (spot[1] * width);
          Z[n] = CURVE_PT[2] + depthOffset;
          COLOUR[n] = colour[i];
          ROUND[n] = 0;
          BEEN[n] = ALWAYS;
          LEFT[n] = ALWAYS;
          SIZE[n] = frame.scale * ds;
          STRONG[n] = strong * da;
          PLACE[n] = i;
          n++;
        }
        BRUSH.fill(brush, from, n);
        WHO.fill(id, from, n);
        continue;
      }
      const { by, about } = standsAt(frame, moment, motion, STANDS);
      middles.set(about, id * 3);
      for (let i = 0; i < places; i++) {
        if (!inside(i, ago ? moment - ago(id, i) : moment, IN, moment)) continue;
        X[n] = about[0] + by[0] * IN[0] + by[1] * IN[1] + by[2] * IN[2];
        Y[n] = about[1] + by[3] * IN[0] + by[4] * IN[1] + by[5] * IN[2];
        Z[n] = about[2] + by[6] * IN[0] + by[7] * IN[1] + by[8] * IN[2];
        COLOUR[n] = IN[3];
        ROUND[n] = IN[4];
        BEEN[n] = IN[5];
        LEFT[n] = IN[6];
        SIZE[n] = frame.scale * IN[7];
        STRONG[n] = strong * IN[8];
        PLACE[n] = i;
        n++;
      }
      // (what is the same for every point of an entity is said once for them all)
      BRUSH.fill(brush, from, n);
      WHO.fill(id, from, n);
    }
    return n;
  }
  return { at, points, keys, middles };
}

export { ARC, heldAt, standsOf, laid, swayed };
