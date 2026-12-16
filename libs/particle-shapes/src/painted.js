/* ============================================================
   WHAT A FORM OF AN ENTITY PAINTS

   Craig: "There are canvases ... that we paint to. Then we send back on the z-axis. The whole panels can move from
   left to right." An entity in a scene is like a flat of a toy theatre: one painting, set at a distance, which may
   move as a whole, and whose paint may run along arrows drawn on it.

   This file makes of ONE ENTITY, IN ONE FORM OF ITSELF (said.js, where every word of it is written), what it
   paints: SHAPES, each a set of places that can be asked where they are inside the entity. What a shape is, is
   written in scene.js. It knows nothing of where the entity stands: a form is made once for a book, and each scene
   it is in gives it a frame (scene.js).

   It settles this once. Where a place of a shape is at a moment is worked out from what the shape is made of, in
   a file of its own (shape-at.js).
   ============================================================ */
import { drawnLine, spiral, sampleCurve, profileOf } from './drawn-line.js';
import { ownOf, inTurn } from './chance.js';
import { TAU } from './page.js';
import { STRETCHES, within, widthAt, acrossOf, downOf } from './shape-at.js';
import { NOT_SAID } from './told.js';

// A painting has no thickness; in counting how much space its paint takes it is taken to be this.
const THICK = 0.2;
// With "vary": into how many speeds a stream is given out, and the most one is faster or slower.
const SPEEDS = 5,
  FASTER = 0.25;
// HOW MANY TIMES ITS OWN SIZE AN ENTITY IS SHOWN AT: 1 for one that says no size of its own.
const ownSize = entity => entity.size / entity.itself;

// HOW WIDE A STREAM IS at each place along its line, read from the painting itself: a river
// painted narrow far off and wide near to keeps that as it runs. "along", "beside": for each of its
// dots, how far along the line it was painted, and how far to one side.
function widthAlong(along, beside) {
  const stretches = Array.from({ length: STRETCHES }, () => []);
  along.forEach((u, k) =>
    stretches[Math.min(STRETCHES - 1, Math.floor(u * STRETCHES))].push(Math.abs(beside[k]))
  );
  // (most of the paint of a stretch is within this of the line; a stretch with too few dots to
  // tell takes its neighbour's)
  const read = stretches.map(far =>
      far.length > 4 ? far.sort((a, b) => a - b)[Math.floor(far.length * 0.9)] : 0
    ),
    most = Math.max(...read, 1e-6),
    filled = read.map((width, n) => {
      if (width) return width;
      for (let k = 1; k < STRETCHES; k++) {
        const near = read[n - k] || read[n + k];
        if (near) return near;
      }
      return most;
    }),
    smooth = filled.map(
      (width, n) =>
        (filled[Math.max(0, n - 1)] + 2 * width + filled[Math.min(STRETCHES - 1, n + 1)]) / 4
    );
  return smooth;
}

// WHICH LINE EACH DOT OF A PAINTING IS ON, AND WHERE ON IT. It is the painting's and its lines'
// alone: it does not depend on where an entity is put, nor how big. So it is worked out once for a
// painting and its lines, in the painting's own measure (as wide as one), and kept. It gives:
//   streams   for each arrow: its "line", measured; how wide the stream is along it ("widths"); and
//             its dots, each with how far "along" the line it was painted and its place "across"
//             the stream, as a share of the width there
//   rest      the dots no arrow reaches
// (Kept by the painting, and under the words of its lines: so lines that are changed are other
// lines, and nothing that was given is fixed or written on.)
const DRAWN = new WeakMap();
function drawnOn(painting, arrows, part) {
  let kept = DRAWN.get(painting);
  if (!kept) DRAWN.set(painting, (kept = new Map()));
  const called = JSON.stringify([
    part,
    arrows.map(arrow => [arrow.path, arrow.swirl, arrow.speed < 0, arrow.reach])
  ]);
  if (kept.has(called)) return kept.get(called);
  const p = painting,
    tall = p.height / p.width,
    streams = arrows.map(arrow => {
      // (a line is said from the painting's middle, in shares of its width: as it is measured)
      const drawn = arrow.swirl ? spiral(arrow.swirl) : arrow.path,
        way = arrow.speed < 0 ? [...drawn].reverse() : drawn;
      return {
        line: drawnLine(way),
        reach: arrow.reach,
        dots: [],
        along: [],
        beside: []
      };
    }),
    rest = [];
  for (let i = 0; i < p.x.length; i++) {
    if (part >= 0 && p.p[i] !== part) continue;
    const x = p.x[i] / p.width - 0.5,
      y = (p.y[i] / p.height - 0.5) * tall;
    // (paint past the end of a line is not on it, and stays where it was painted)
    let nearest = null,
      found = null;
    for (const stream of streams) {
      const near = stream.line.nearest(x, y);
      // (an arrow that says no reach reaches all of its painting)
      const past = stream.reach !== NOT_SAID && near.away > stream.reach;
      if (near.beyond || past || (found && near.away >= found.away)) continue;
      nearest = stream;
      found = near;
    }
    if (!nearest) rest.push(i);
    else {
      nearest.dots.push(i);
      nearest.along.push(found.u);
      nearest.beside.push(found.beside);
    }
  }
  // (a dot remembers its place ACROSS the stream as a share of the width there: so in the narrows
  // it is drawn in, and in the wide water it spreads out)
  const made = {
    rest,
    streams: streams.map(({ line, dots, along, beside }) => {
      const widths = widthAlong(along, beside);
      return {
        line,
        widths,
        dots,
        along,
        across: beside.map((by, k) =>
          Math.max(-1.25, Math.min(1.25, by / widthAt(widths, along[k])))
        )
      };
    })
  };
  kept.set(called, made);
  return made;
}

// PAINT ON A LINE MAY HAVE A BRUSH OF ITS OWN, in seconds: what its arrow says, if it says one.
const brushed = arrow => (arrow.brush === undefined ? {} : { brush: arrow.brush });

// A SHAPE SAYS WHAT IT IS MADE OF ("made": numbers and names, and nothing to be run). Where a spot
// of it is at a moment, and what colour a spot is, are worked out from that and from nothing else
// (shape-at.js).
const summed = made => ({ made });

// The part of a painting by its name: which number its dots carry. (None named: -1, all of it.)
const partOf = (entity, name) => {
  if (name === undefined) return -1;
  const part = (entity.painting.parts || []).indexOf(name);
  if (part < 0)
    throw new Error('The painting of the entity ' + entity.name + ' has no part ' + name);
  return part;
};

// THE SHAPES ONE FORM OF AN ENTITY PAINTS: THE FORM, MADE ONCE. "entity": as the book says it, in
// the form it is shown as (said.js). "scene": how "wide" the book's scenes are. "names": which
// colour each painted colour goes by (palette.js).
//
// NOTHING HERE KNOWS WHERE THE ENTITY STANDS, how big it is shown, how deep, or which way: those
// are its frame's (scene.js). WHAT THE BOOK SAYS OF ITS INSIDE IS IN SHARES OF ITS WIDTH (said.js,
// "one measure of place"): where a line runs, what a wing turns about, how far a dot's own run
// goes, how fast its water runs. Here that is worked out at THE SIZE THE ENTITY IS ITSELF AT
// ("itself"); shown at another size, its frame makes all of it bigger or smaller together. So it
// is the same thing inside wherever it is shown: it is the one thing.
function paintedBy(entity, scene, names) {
  const p = entity.painting,
    size = entity.itself,
    wide = scene.wide * size,
    tall = (wide * p.height) / p.width,
    // THE PAINTING'S OWN ROWS OF NUMBERS, as a shape's record holds them: where each dot is on
    // the painting, which way the brush went under it (if the painting says), and which of its
    // colours it is. And each of those colours, by the name it goes by in the book's.
    painted = {
      ...{ x: p.x, y: p.y, a: p.a || null, c: p.c, width: p.width, height: p.height },
      // (and how deep each dot is, if the painting says: dots in space)
      z: p.z || null,
      // (and each dot's own thickness scale and opacity, if the painting says)
      s: p.s || null,
      o: p.o || null
    },
    pal = entity.palette || p.palette,
    colours = p.palette.map((_, i) =>
      names.get(
        pal[
          pal.length >= p.palette.length
            ? i
            : Math.round((i * (pal.length - 1)) / Math.max(1, p.palette.length - 1))
        ]
      )
    );

  // WHAT IT IS IN DEPTH ("body": said.js), with its shape's numbers in the scene's measure, at
  // the size the entity is itself at: a hill's rise; how thick a disc is, twice, and how wide
  // its heart is, squared. Flat, if it says none.
  const said = entity.body || { shape: 'flat' },
    body = {
      shape: said.shape,
      ...(said.shape === 'hill' ? { rise: said.rise * wide } : {}),
      ...(said.shape === 'disc'
        ? { thick: 2 * said.thick * wide, across: (said.size * wide) ** 2 }
        : {})
    };
  // WHERE A PLACE OF THE PAINTING IS INSIDE THE ENTITY ("placing"): where it is at a moment is
  // worked out from this, here (shape-at.js, "placedBy") and on the graphics card
  // (card-scene.js). Numbers, all of it.
  const placing = { size, wide, tall, body };

  // WHAT EVERY SHAPE OF THE ENTITY SAYS. ("form": which form of its entity it is part of.
  // "space": the paint, not the canvas round it, and this shape's share of it, at the size the
  // entity is itself at. An entity whose paint is its own is counted as the form it says.)
  const itsOwn = entity.paint,
    counted = entity.counted,
    shapeOf = (tag, dots, more) => ({
      id: entity.name + tag,
      entity: entity.name,
      form: entity.form,
      density: entity.density,
      whole: !!itsOwn,
      space:
        ((counted.painted * wide * wide * counted.height) / counted.width) *
        THICK *
        (dots / p.x.length),
      ...more
    });

  const arrows = entity.arrows,
    { rest, streams } = drawnOn(p, arrows, partOf(entity, entity.only)),
    shapes = [];

  // ---------------------------------------------------------------
  // WHAT NO ARROW REACHES: the entity as a whole, still, or with each dot on a short run of its
  // own; and its stroke, and what of it swings.
  if (rest.length) {
    const runs = entity.runs,
      // STROKE: how far a still dot slides along the way the brush went there, and when.
      stroke = within(entity.stroke),
      slides = 0.022 * scene.wide * stroke,
      // WHAT SWINGS: each swing with the place it turns about; and for each dot, which swing (if
      // any) carries it, worked out once.
      // (but not a swing of the whole thing: that is a turn of the thing as it stands, and its
      // frame's, "turnsWhole" below)
      swings = entity.still
        ? []
        : entity.swing.filter(swing => !turnsWhole(swing)).map(swing => ({
            ...swing,
            aboutX: swing.about[0] * wide,
            aboutY: swing.about[1] * wide,
            part: partOf(entity, swing.part),
            // (THE FORK: its bones, if it has them, in the measure its dots are in)
            chain: chainOf(swing, wide)
          })),
      carries = swings.length
        ? Int8Array.from(rest, i =>
            swings.findIndex(swing => swing.part < 0 || (p.p && p.p[i] === swing.part))
          )
        : null,
      take = inTurn(rest.length, entity.name + '/rest'),
      // WHAT IT IS MADE OF: where a spot of it is at a moment is worked out from this.
      made = {
        ...{ sum: 'stays', placing, painted, colours, dots: rest, alpha: entity.alpha ?? 1 },
        ...{ runs: runs ? { ...runs, by: runs.by.map(far => far * wide) } : null },
        ...{ slides, swings, carries },
        // (THE FORK: its flows, as said.js kept them; none, if it says none)
        flows: entity.flows && entity.flows.length ? entity.flows : null,
        // (and whether the half of it turned away is not seen)
        solid: entity.solid === true
      };
    shapes.push(
      shapeOf('', rest.length, {
        // A spot is [how far along its run, which dot, two small nudges, how far along it began].
        // WHERE A DOT THAT RUNS BEGINS: anywhere along its run, by chance, each for itself. But
        // in a run that goes ROUND ("round"), by where it was painted: the run is a stretch
        // about the thing's middle, and a dot begins as far along it as it was painted. So all
        // of them go together, the thing keeps its shape, and what leaves one end of the stretch
        // comes in at the other.
        spot(random, nth = 0) {
          const n = take(nth),
            u = runs && !runs.round && !runs.radial ? random() : 0,
            dx = (random() - 0.5) * 0.01,
            dy = (random() - 0.5) * 0.01;
          if (!runs || (!runs.round && !runs.radial)) return [u, n, dx, dy, u];
          if (runs.radial) {
            const [travel, inner = 0] = made.runs.by,
              i = rest[n],
              r = Math.hypot(acrossOf(made, i), downOf(made, i)),
              began = Math.max(0, Math.min(1, (r - inner) / (travel || 1))),
              start = (((began + (runs.phase || 0)) % 1) + 1) % 1;
            return [start, n, dx * 0.35, dy * 0.35, began];
          }
          const [bx, by] = made.runs.by,
            i = rest[n],
            along =
              ((acrossOf(made, i) + dx) * bx + (downOf(made, i) + dy) * by) / (bx * bx + by * by),
            share = along + 0.5 - Math.floor(along + 0.5);
          return [share, n, dx, dy, share];
        },
        ...summed(made),
        ...(runs ? { arrow: { speed: runs.speed * scene.wide } } : {}),
        // (THE FORK: and what flows moves, though nothing else of it does)
        ...(swings.length || stroke || made.flows ? { moves: true } : {})
      })
    );
  }

  // ---------------------------------------------------------------
  // WHAT RUNS ALONG AN ARROW. Each dot keeps its place across the stream all the way.
  streams.forEach((stream, k) => {
    if (!stream.dots.length) return;
    const arrow = arrows[k],
      { line, dots, along, across } = stream,
      vary = within(arrow.vary),
      { yoyo, strung } = arrow,
      // (how long the line is, at the entity's own size)
      long = line.length * wide;
    // (what of the stream its sums are made of: the line as its numbers, and nothing to be run)
    const widths =
        arrow.spread !== NOT_SAID
          ? stream.widths.map((w, i) => w * sampleCurve(arrow.spread, (i + 0.5) / STRETCHES))
          : stream.widths,
      sizes = arrow.size !== NOT_SAID ? profileOf(arrow.size, STRETCHES) : null,
      opacities = arrow.opacity !== NOT_SAID ? profileOf(arrow.opacity, STRETCHES) : null,
      handed = { line: line.made, widths, sizes, opacities, dots, along, across },
      // (THE FORK: paint that runs along a line is moved by its thing's flows too: flows.js)
      flows = entity.flows && entity.flows.length ? entity.flows : null,
      streamed = { placing, painted, colours, stream: handed, vary, long, flows, alpha: entity.alpha ?? 1 };

    // YOYO: to and fro, all together, once in so many seconds, as fast at its fastest as the
    // arrow's speed. Nothing is let go and nothing starts again: it is one shape that moves of
    // itself, with no arrow. A dot that comes to an end of the line turns back there.
    if (yoyo) {
      const reach = (Math.abs(arrow.speed) * wide * yoyo) / (TAU * long),
        take = inTurn(dots.length, entity.name + '/arrow');
      shapes.push(
        shapeOf('~' + (k + 1), dots.length, {
          // A spot is [how far along the arrow it belongs, which dot].
          spot(random, nth = 0) {
            const m = take(nth);
            return [along[m], m];
          },
          ...brushed(arrow),
          ...summed({ sum: 'to and fro', ...streamed, yoyo, reach }),
          moves: true
        })
      );
      return;
    }
    // THE SPEEDS OF THE STREAM. With "vary", some dots run a little faster and some a little
    // slower: so many speeds, given out by each dot's own measure, each a shape. But a thing that
    // is strung out must hold together, and keeps one speed.
    const speeds =
      vary && !strung
        ? Array.from({ length: SPEEDS }, (_, g) => ({
            tag: '.' + (g + 1),
            faster: 1 + vary * FASTER * ((g / (SPEEDS - 1)) * 2 - 1),
            members: dots
              .map((_, m) => m)
              .filter(m => Math.floor(ownOf(dots[m] + 3) * SPEEDS) === g)
          }))
        : [{ tag: '', faster: 1, members: dots.map((_, m) => m) }];
    // STRUNG OUT: each dot sets out a little behind its place, by its own measure.
    const behind = m => (strung ? ownOf(dots[m] + 11) * strung : 0);
    for (const { tag, faster, members } of speeds) {
      if (!members.length) continue;
      const take = inTurn(members.length, entity.name + '/run' + tag);
      shapes.push(
        shapeOf('~' + (k + 1) + tag, members.length, {
          // A spot is [how far along the arrow, which of this shape's dots].
          spot(random, nth = 0) {
            const n = take(nth),
              m = members[n];
            return [(Math.min(0.99999, along[m]) - behind(m) + 1) % 1, n];
          },
          ...brushed(arrow),
          ...summed({ sum: 'runs', ...streamed, members }),
          arrow: {
            speed: Math.abs(arrow.speed) * faster * scene.wide,
            ...(arrow.loop ? { loop: true } : {}),
            ...(arrow.pace !== NOT_SAID ? { pace: arrow.pace } : {}),
            // RUN: a dot runs so far ("run", a share of the line) and starts again as another dot
            // of the painting, taken by chance (shape-at.js, "againBy").
            ...(!arrow.loop && arrow.run > 0 && !strung ? { run: arrow.run, again: true } : {})
          }
        })
      );
    }
  });
  return entity.dots === undefined ? shapes : countedOut(shapes, entity.dots);
}

// AN ENTITY'S OWN DOT COUNT, SHARED AMONG ITS SHAPES: each by how much of the entity's paint it is,
// to the dot (what is left over after each has its whole share goes to those that were nearest
// to one more). Each then says how many it has ("count"), and may not be thinned.
function countedOut(shapes, dots) {
  const all = shapes.reduce((sum, shape) => sum + shape.space, 0),
    due = shapes.map(shape => (all > 0 ? (dots * shape.space) / all : dots / shapes.length)),
    count = due.map(Math.floor);
  let left = dots - count.reduce((sum, n) => sum + n, 0);
  for (const k of due.map((_, n) => n).sort((a, b) => due[b] - count[b] - (due[a] - count[a]))) {
    if (left-- <= 0) break;
    count[k]++;
  }
  return shapes.map((shape, k) => ({ ...shape, whole: true, count: count[k] }));
}

// THE BONES OF A PART THAT SWINGS (shape-at.js, "BONES"), from what its swing says: the line every
// joint of it turns about, and its joints from the first outward: the place it turns about itself,
// and then each it says. Each with the way the limb comes to it, and all its lengths in the
// measure the dots are in. None, if it says nothing of bones: then it is the stiff plate it was.
function chainOf(swing, wide) {
  const { hinge, joints, set } = swing;
  if (hinge === NOT_SAID && joints === NOT_SAID && !set) return null;
  const long = hinge === NOT_SAID ? 1 : Math.hypot(hinge[0], hinge[1]),
    places = [{ about: swing.about, angle: swing.angle, set, late: 0, soft: 1 }, ...(joints || [])];
  return {
    axis: hinge === NOT_SAID ? [0, 0, 1] : [hinge[0] / long, hinge[1] / long, 0],
    joints: places.map(({ about, angle, set: middle, late, soft }, k) => {
      const from = places[Math.max(0, k - 1)].about,
        far = Math.hypot(about[0] - from[0], about[1] - from[1]) || 1;
      return {
        ...{ x: about[0] * wide, y: about[1] * wide, angle, set: middle, late, soft: soft * wide },
        ...{ dx: (about[0] - from[0]) / far, dy: (about[1] - from[1]) / far }
      };
    })
  };
}

// A SWING OF THE WHOLE THING: one that names no part and says no bend ("lag"). It is A TURN OF
// THE THING AS IT STANDS, about a place: its frame's (scene.js, "turns"; held-at.js). So it turns
// all of the thing, whatever its paint does, and all the thing holds. A swing of a part, or one
// that bends, is worked out dot by dot, inside (above).
const turnsWhole = swing => swing.part === NOT_SAID && !swing.lag;

export { paintedBy, ownSize, turnsWhole };
