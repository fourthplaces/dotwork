/* ============================================================
   A SHAPE, AT A MOMENT

   What an entity paints is settled once, when its scene is made (painted.js): which of its dots stay, which run along
   which line, how far each was painted along it and across. What that comes to is A RECORD: what the shape is made
   of (made.js lists its names). This file works out where a spot of the shape is at a moment FROM THAT RECORD, and
   from nothing else. So does the graphics card (card-scene.js): one description, two workers-out.

   THE THREE SUMS, by the name a record says ("sum"):
     stays        what no arrow reaches: still, or each dot on a short run of its own; and its stroke, and what
                  of it swings
     runs         paint that runs along a drawn line, each dot keeping its place across the stream
     to and fro   the same, all together to and fro along the line

   Each is made ready once from its record ("shapeAt"), and then asked: at(spot, moment, into).
   A RECORD IS NUMBERS AND NAMES, and nothing to be run: what a dot comes to is a formula here
   over the painting's own rows.
   ============================================================ */
import { ownOf } from './chance.js';
import { TAU } from './page.js';
import { whereOn } from './drawn-line.js';

// Into how many stretches a stream's width is read from its painting.
const STRETCHES = 24;
// HOW A STILL DOT SLIDES ALONG THE BRUSH: how many times to and fro in a second; how much later,
// for each unit across and down, so that dots near one another slide together; and how much of a
// turn a dot's own share is, so that they do not all slide together.
const BRUSH = { turns: 0.09, across: 0.55, down: 0.4, own: 0.25 };
// How much a dot is nudged in depth, of its entity's own size: so that paint is not all one sheet.
const NUDGE = 0.03;
// HOW A DOT DRIFTS TO ONE SIDE AS IT RUNS, with "vary": how far at the most, as a share of the
// stream's width; and over how long a stretch of its line it goes over and back, at the least,
// and how much more by the dot's own measure.
const DRIFT = { far: 0.12, least: 0.3, more: 0.5 };

const within = v => Math.max(0, Math.min(1, v));
// Back and forth between 0 and 1.
const fold = u => {
  u = ((u % 2) + 2) % 2;
  return u > 1 ? 2 - u : u;
};

// HOW WIDE A STREAM IS, so far along its line: between the widths read from its painting, one for
// each stretch (painted.js, "widthAlong"); and never thinner than THINNEST, which the graphics card
// is told too (card-scene.js, "wideAt").
const THINNEST = 1e-6;
const widthAt = (widths, u) => {
  const f = Math.max(0, Math.min(STRETCHES - 1, u * STRETCHES - 0.5)),
    n = Math.floor(f),
    m = Math.min(STRETCHES - 1, n + 1);
  return Math.max(THINNEST, widths[n] + (widths[m] - widths[n]) * (f - n));
};

// WHAT EACH DOT OF A PAINTING COMES TO, from what a shape is made of. A shape's record holds its
// painting's own rows of numbers ("painted": where each dot is on the painting, which way the
// brush went under it, which colour it is) and a few numbers; these say what a dot is from
// those. "i": which dot of the painting.
//   where it was painted, on its entity's plane, from the middle, in the scene's measure
const acrossOf = (made, i) => (made.painted.x[i] / made.painted.width - 0.5) * made.placing.wide,
  downOf = (made, i) => (made.painted.y[i] / made.painted.height - 0.5) * made.placing.tall,
  // which way the brush went under it, as an angle; not a number, where the paint is flat
  lieOf = (made, i) => {
    const a = made.painted.a;
    return a && a[i] !== 255 ? (a[i] * Math.PI) / 180 : NaN;
  },
  // its own share of a turn along the brush
  ownTurnOf = i => ownOf(i) * BRUSH.own,
  // its nudge in depth; and its own share of a disc's thickness, to one side or the other
  nudgeOf = i => (((i * 7919) % 1000) / 1000 - 0.5) * NUDGE,
  thickOf = i => ((i * 104729) % 1000) / 1000 - 0.5;
// THE COLOUR OF A DOT OF A PAINTING, by its name in the book's.
const colourOfDot = (made, i) => made.colours[made.painted.c[i]];

// HOW DEEP A DOT IS OF ITSELF, from its entity's own plane, in the scene's measure: its small
// nudge; and, if its painting says how deep each of its dots is ("z": in the painting's own
// measure, as across is), that. A PAINTING MAY BE DOTS IN SPACE: a cloud, a ball by formula, the
// points of a mesh. Craig: "dots can float around in XYZ coordinates."
const deepOf = (made, i) =>
  nudgeOf(i) +
  (made.painted.z ? (made.painted.z[i] / made.painted.width) * made.placing.wide : 0);

// WHAT A THING IS IN DEPTH: ITS BODY. Each shape says where a place of the painting is in space:
// it is given the placing ("size", "wide", "tall", and "body": the shape's own numbers, in the
// scene's measure) and gives placed(x, y, i, own, into): the place (x, y) of the dot i, itself
// "own" deep (deepOf), written into "into" as across, down and deep, from the entity's middle,
// in shares of its size. THESE FOUR ARE ALL A BOOK MAY SAY (said.js refuses any other), and the
// graphics card has each of them (card-scene.js).
const BODIES = {
  // FLAT, as it was painted: and each dot as deep as it is of itself.
  flat: ({ size }) =>
    function placed(x, y, i, own, into) {
      into[0] = x / size;
      into[1] = y / size;
      into[2] = own / size;
      return into;
    },
  // A HILL: its middle is nearer than its sides, by so much ("rise").
  hill: ({ size, wide, body }) =>
    function placed(x, y, i, own, into) {
      into[0] = x / size;
      into[1] = y / size;
      into[2] = (own - body.rise * Math.max(0, 1 - (x / (wide / 2)) ** 2)) / size;
      return into;
    },
  // A DISC, thick in its middle: each dot to one side of its plane or the other, by its own
  // share of how thick it is there ("thick": twice how thick; "across": how wide its heart is,
  // squared).
  disc: ({ size, body }) =>
    function placed(x, y, i, own, into) {
      into[0] = x / size;
      into[1] = y / size;
      into[2] = (own + thickOf(i) * body.thick * Math.exp(-(x * x + y * y) / body.across)) / size;
      return into;
    },
  // A BALL: the painting goes once round it, side to side, and from its top to its bottom. The
  // ball is as wide as the thing. The middle of the painting is the nearest of it, and its two
  // sides meet at the back. A place on the painting is then a place in space, and no longer on
  // a plane: all else that is done to it is done as before.
  ball: ({ size, wide, tall }) => {
    const out = wide / 2 / size;
    return function placed(x, y, i, own, into) {
      const round = (x / wide) * TAU,
        up = (y / tall) * (TAU / 2),
        level = out * Math.cos(up);
      into[0] = level * Math.sin(round);
      into[1] = out * Math.sin(up);
      into[2] = -level * Math.cos(round);
      return into;
    };
  }
};
// WHERE A PLACE OF A PAINTING IS INSIDE ITS ENTITY: across, down and deep, from the entity's
// middle, in shares of its size. HOW THE ENTITY STANDS IS NOT HERE: inside, it is as its body
// has it. Where it is, how big, and which way it is turned are its frame's (standing.js).
// "made": what the shape is made of. It gives placed(x, y, i, into): the place (x, y) of the
// dot i, written into "into".
function placedBy(made) {
  const { placing } = made,
    body = BODIES[placing.body.shape];
  if (!body) throw new Error('No body is of the shape ' + placing.body.shape);
  const placed = body(placing);
  return (x, y, i, into) => placed(x, y, i, deepOf(made, i), into);
}

// WHAT NO ARROW REACHES. A spot is [how far along its run, which dot, two small nudges, how far
// along its run it began].
// A DOT'S OWN RUN GOES THROUGH WHERE IT WAS PAINTED: it is there when it is as far along as it
// began, and so at the first moment. Where each begins is its shape's to say (painted.js): each
// by its own chance, or all by where they were painted, so that the thing goes round whole.
function stays(made) {
  const placed = placedBy(made),
    { dots, runs, slides, swings, carries } = made;
  // ("held": the moment all that carries the dot is held at: a swing carries it)
  return function at(spot, moment, into, held = moment) {
    const u = spot[0],
      i = dots[spot[1]];
    let x = acrossOf(made, i) + spot[2],
      y = downOf(made, i) + spot[3];
    if (runs) {
      x += runs.by[0] * (u - spot[4]);
      y += runs.by[1] * (u - spot[4]);
    }
    // STROKE: a still dot slides along the way the brush went there, to and fro.
    if (slides) {
      const lie = lieOf(made, i);
      if (lie === lie) {
        const by =
          slides *
          Math.sin(
            TAU *
              (BRUSH.turns * moment + x * BRUSH.across + y * BRUSH.down + ownTurnOf(i))
          );
        x += Math.cos(lie) * by;
        y += Math.sin(lie) * by;
      }
    }
    const swing = carries && swings[carries[spot[1]]];
    if (swing) {
      // it turns about its place, to and fro; the farther from that place, the later, if it
      // says "lag"
      const dx = x - swing.aboutX,
        dy = y - swing.aboutY,
        late = swing.lag ? swing.lag * Math.hypot(dx, dy) : 0,
        angle = swing.angle * Math.sin(TAU * (swing.pace * held + swing.phase - late)),
        c = Math.cos(angle),
        s = Math.sin(angle);
      x = swing.aboutX + dx * c - dy * s;
      y = swing.aboutY + dx * s + dy * c;
    }
    return placed(x, y, i, into);
  };
}

// WHERE A DOT OF A STREAM IS, so far along its line ("u") and at its place across the stream: for
// the dot that is the stream's "m"th.
function alongBy(made) {
  const placed = placedBy(made),
    { wide } = made.placing,
    { line, widths, dots, across } = made.stream,
    { vary, long } = made,
    on = [0, 0, 0, 0],
    // VARY: to one side and back along the way, each by its own measure.
    drift = (u, i) =>
      vary
        ? vary *
          DRIFT.far *
          Math.sin(TAU * ((u * long) / (DRIFT.least + DRIFT.more * ownOf(i)) + ownOf(i + 7)))
        : 0;
  return function there(u, m, into) {
    whereOn(line, u, on);
    const beside = (across[m] + drift(u, dots[m])) * widthAt(widths, u);
    return placed((on[0] + on[2] * beside) * wide, (on[1] + on[3] * beside) * wide, dots[m], into);
  };
}

// THE SUMS, BY THE NAME A RECORD SAYS ("sum"). Each says three things of a shape made so:
//   at(made)                         where a spot is at a moment: it gives at(spot, moment, into)
//   colour(made, spot)               the colour of a spot, by its name in the book's
//   again(made, run, spot, random)   how a place that runs so far ("run", a share of its line)
//                                    begins again: it changes the spot it is given
//   paths(made)                      how many paths a place may be given so: a spot's second
//                                    number is one of them, from none up
// These three are the book's. Another may be added to the list under a name of its own: a
// record is then worked out by it. (The graphics card has a sum of its own for each of these
// three, and refuses any other: card-scene.js.)
const SUMS = {
  // A spot is [how far along its run, which dot, two small nudges, how far along it began].
  stays: {
    at: stays,
    colour: (made, spot) => colourOfDot(made, made.dots[spot[1]])
  },
  // A spot is [how far along the arrow, which of this shape's dots].
  runs: {
    at(made) {
      const there = alongBy(made),
        { members } = made;
      return (spot, moment, into) => there(spot[0], members[spot[1]], into);
    },
    colour: (made, spot) => colourOfDot(made, made.stream.dots[made.members[spot[1]]]),
    // It takes another dot of its shape, by chance, and its run is set about where that dot was
    // painted: it starts half a run before it. (Started AT its painted place, the paint as a
    // whole drifts toward the line's end.)
    again(made, run, spot, random) {
      const n = Math.floor(random() * made.members.length);
      spot[0] = Math.max(0, made.stream.along[made.members[n]] - run / 2);
      spot[1] = n;
    },
    paths: made => made.members.length
  },
  // A spot is [how far along the arrow it belongs, which dot]. All together, once in so many
  // seconds ("yoyo"), so far each way ("reach"); a dot that comes to an end of the line turns back.
  'to and fro': {
    at(made) {
      const there = alongBy(made),
        { yoyo, reach } = made;
      return (spot, moment, into) =>
        there(fold(spot[0] + reach * Math.sin((TAU * moment) / yoyo)), spot[1], into);
    },
    colour: (made, spot) => colourOfDot(made, made.stream.dots[spot[1]])
  }
};
const sumOf = made => {
  const sum = SUMS[made.sum];
  if (!sum) throw new Error('No sum is called ' + made.sum);
  return sum;
};
// WHAT A SHAPE IS, FROM WHAT IT IS MADE OF: where a spot of it is at a moment (it gives
// at(spot, moment, into)); the colour of a spot; and how a place of it begins again.
const shapeAt = made => sumOf(made).at(made),
  colourOf = (made, spot) => sumOf(made).colour(made, spot),
  againBy = (made, run, spot, random) => sumOf(made).again(made, run, spot, random),
  pathsOf = made => sumOf(made).paths(made);

export { STRETCHES, THINNEST, BRUSH, DRIFT, within, widthAt, shapeAt };
export { SUMS, BODIES, acrossOf, downOf, lieOf, ownTurnOf, deepOf, thickOf };
export { colourOf, againBy, pathsOf };
// (a whole turn, handed on to what works out where a frame has its dots: held-at.js)
export { TAU };
