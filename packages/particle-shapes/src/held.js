/* ============================================================
   THE TOP LAYER: WHAT IS HELD

   Craig: "that top layer only cares about the lines, the moving lines, the flows of these lines. Sprites, entities,
   shapes, what's held. And then underneath that, it can be anything we want." "This way they're not bleeding into
   each other." (The design is docs/particle-top-layer.md; the numbers in brackets are its sections.)

   ONE QUESTION (1). Given a scene and a moment: what points are held, and where is each one?
   It is worked out from the scene and the moment, and from nothing else. It draws nothing.

   ONE ANSWER (2). A list of points. For each: its name, where it is, its colour, its look, and how long it has been and
   how long it has left.

   ONE PROMISE (2). A name lasts exactly as long as it is the same point. While a name is in the answer its point moves
   without a break. A point never leaps: what would be a leap is one name ending and another beginning.

   WHAT IT DOES NOT KNOW (4) is everything about how a point is shown, or what a change looks like. That is the layers
   underneath. It takes nothing from them: a test holds which files this one takes from (test/wiring.test.mjs).

   ONE SCENE (5). It is made of one scene and holds it for all of its time. Getting from one scene to another is not
   here: each scene has a top layer of its own.

   WHAT IT IS GIVEN is what a scene holds (scene.js, where a shape is written down): entities with frames, and shapes
   that say where a point is inside its entity.
   ============================================================ */
import { seedOf, sourceOf } from './chance.js';
import { ARC, heldAt, laid } from './held-at.js';
import { frameOf as standingOf, turnOfFrame } from './standing.js';
import { shapeAt, colourOf, pathsOf, sampleCurve } from './shape-at.js';
import { NOT_SAID, toldOver } from './told.js';
import { STREAK } from './clock.js';

// WHAT THE TOP LAYER IS TOLD, and what each is when it is not said. A name that is not here is
// refused.
const HELD_NUMBERS = {
  budget: 0, // the most points a scene may hold (it must be told)
  amount: 1, // how thickly everything is painted: so many times what each thing says
  // what share of the paint that may be thinned is held (see "shareOf"). Nothing: as much as lets
  // its own scene fit
  share: NOT_SAID,
  // what share of a full page this one is: a shape that says its own count has this share of it
  full: 1,
  perSpace: 16800, // points to one unit of space, at full density
  // how far back a dot's stroke reaches, in seconds, when nobody says
  brush: STREAK,
  strong: density => Math.min(1, 0.45 + 0.55 * density) // how strong an entity's paint is
};
// A SHAPE'S BRUSH IN ITS SCENE, in seconds: how far back in time the stroke of each of its dots
// reaches (docs/particle-blocks-api.md, 16.3). THE NEAREST SAID: the brush its own arrow says
// ("brush" of the shape: scene.js); then what is said for its entity in this scene ("said":
// "brushSaid" of its frame), by its form and above that; and if nobody says, "unsaid".
// (None is said: a brush of 0 is not the same as no brush said.)
// NOTHING HERE ASKS WHO WAS TOLD TO MOVE. A stroke is the way a dot came OF ITSELF (the formula,
// line 3; held-at.js, "ago"): a dot that is only carried came no way of its own, so its stroke
// is no length whatever its brush, and it is drawn as a dot.
function brushOf(shape, said, unsaid) {
  return shape.brush ?? (said ? (said.form ?? said.above) : null) ?? unsaid;
}

// HOW MANY POINTS A SHAPE WANTS: its density and its own space, as thickly as is told; and so
// many times that, for the room its entity's paint takes at the size it is shown at ("room": its
// frame says it, scene.js).
const wantedBy = (shape, how, room) =>
  how.perSpace * how.amount * shape.density * shape.space * room;
const roomOf = (scene, shape) => ((scene.entities || {})[shape.entity] || {}).room ?? 1;
// HOW MANY POINTS A SHAPE THAT MAY NOT BE THINNED HAS: its own count, if it says one ("count": at
// a full page); or all that it wants.
const wholeOf = (shape, how, room) =>
  Math.round(shape.count !== undefined ? shape.count * how.full : wantedBy(shape, how, room));
// WHAT SHARE OF THE PAINT THAT MAY BE THINNED CAN BE HELD, so that every one of some scenes fits:
// one share for a whole book, so that a thing has as many points on one page as on the next.
// ("whole": a shape that may not be thinned. If those alone ask for more than there is room for,
// it is refused.)
function shareOf(scenes, told = {}) {
  const how = toldOver(HELD_NUMBERS, told, 'The top layer');
  let share = 1;
  for (const scene of scenes) {
    let whole = 0,
      rest = 0;
    for (const shape of scene.shapes || []) {
      const room = roomOf(scene, shape);
      if (shape.whole) whole += wholeOf(shape, how, room);
      else rest += wantedBy(shape, how, room);
    }
    if (whole > how.budget)
      throw new Error(
        'What may not be thinned asks for ' + whole + ' points, and there is room for ' + how.budget
      );
    if (rest > 0) share = Math.min(share, (how.budget - whole) / rest);
  }
  return share;
}

// A HOLDING'S LIFE: what of its frame decides WHEN its dots come and go. Two holdings of one shape
// have the same dots only if their dots live the same lives: if not, a place in the one and the
// same place in the other hold different dots at the same moment, and the two are not to be
// taken for one (change.js pairs "the same dot" by a holding's name, and this is part of it).
//   paint on a line   how its frame lays it: a line is as long as it is there, and so takes
//                     as long to run. A thing that leans back, like ground, or is stretched,
//                     has longer lines. (Where the entity stands, how big, and which way it
//                     faces do not change how long that is.) Said as how long a step across
//                     its painting is there, a step down it, and how the two lean together.
// Nothing, for a holding whose dots do not come and go by its frame; and for a frame that lays
// its painting flat, as it was painted.
const lifeOf = (shape, frame) => {
  if (!shape.arrow) return 0;
  const m = frame.lay,
    fine = v => Math.round(v * 1e6) / 1e6,
    across = fine(m[0] * m[0] + m[3] * m[3] + m[6] * m[6]),
    down = fine(m[1] * m[1] + m[4] * m[4] + m[7] * m[7]),
    both = fine(m[0] * m[1] + m[3] * m[4] + m[6] * m[7]);
  return across === 1 && down === 1 && both === 0 ? 0 : [across, down, both].join(' ');
};

// THE TOP LAYER OF ONE SCENE. "universe": the book's colours, by name. "scene": what the scene
// holds (scene.js). "told": any of HELD_NUMBERS. It is made whole: if the scene cannot be held, it
// is refused here, and there is no top layer.
//
// IT SETTLES, ONCE: who is held, how many places each has and where each is on its shape, and
// their colours. That is a record for each holding ("holdings"). The points held at a moment are
// worked out from those records, in a file of its own (held-at.js).
function createHeld(universe, scene, told = {}) {
  const N = toldOver(HELD_NUMBERS, told, 'The top layer');
  if (!(N.budget > 0)) throw new Error('The top layer must be told its budget: how many points');
  const names = Object.keys(universe),
    numberOf = new Map(names.map((n, k) => [n, k])),
    // (the book's colours, in the order of the number each point carries)
    colours = names.map(name => ({ name, rgb: universe[name].rgb }));
  // WHAT SHARE OF WHAT MAY BE THINNED IT HOLDS ("shareOf"): no more than lets its own scene fit.
  const share = Math.min(N.share ?? 1, shareOf([scene], N));

  // A HOLDING (3): one shape of an entity, held. Its places, their colours, and how they move: a
  // shape, with its count settled and its places taken.
  const countOf = shape => {
    const room = roomOf(scene, shape);
    return shape.whole
      ? wholeOf(shape, N, room)
      : Math.floor(wantedBy(shape, N, room) * share + 1e-9);
  };
  // The colour of a spot of a shape, as its number among the universe's.
  const colourAt = (shape, spot) => {
    const name = colourOf(shape.made, spot),
      colour = numberOf.get(name);
    if (colour === undefined)
      throw new Error('A shape asks for a colour the universe has not: ' + name);
    return colour;
  };
  // A LINE (3). How much of it there is at each place along it, for one painted spot: so that its
  // paint goes at an even speed however the line winds. (Each painted spot has its own way along
  // the line, a little to one side of the next one's; so each is measured by itself. Measured
  // along one spot for all, the others would leap wherever that one stands still.)
  // EVERY LINE A SHAPE'S PLACES MAY RUN IS MEASURED HERE, ONCE, WHEN THE SCENE IS MADE: one for
  // each of its places; and, for a shape whose places take another dot at each round, one for
  // each dot it may take. Each is measured AS ITS ENTITY IS LAID in this scene ("frame"). It gives
  // them by which path each is (a spot's second number): how long the line is up to each of its
  // pieces.
  function arcsOf(shape, spots, frame) {
    const arcs = new Map(),
      at = shapeAt(shape.made),
      // (two places to ask the shape into, in turn: so that each is measured from the one before)
      EVEN = [0, 0, 0],
      ODD = [0, 0, 0];
    const measured = spot => {
      if (arcs.has(spot[1])) return;
      const arc = new Float32Array(ARC + 1),
        probe = spot.slice();
      let long = 0;
      const pace = shape.arrow.pace;
      for (let k = 0; k <= ARC; k++) {
        probe[0] = Math.min(0.99999, k / ARC);
        // (as it is laid: a line on ground that leans back is as long as it is there)
        laid(frame, at(probe, 0, k % 2 ? ODD : EVEN));
        if (k) {
          const step = Math.hypot(ODD[0] - EVEN[0], ODD[1] - EVEN[1], ODD[2] - EVEN[2]);
          const rate = pace ? Math.max(0.05, sampleCurve(pace, (k - 0.5) / ARC)) : 1;
          long += step / rate;
        }
        arc[k] = long;
      }
      arcs.set(spot[1], arc);
    };
    spots.forEach(measured);
    if (shape.arrow.again)
      for (let path = 0, all = pathsOf(shape.made); path < all; path++) measured([0, path]);
    return arcs;
  }
  function taken(shape, frame) {
    const n = countOf(shape),
      seed = seedOf(String(shape.id)),
      random = sourceOf(seed),
      spots = Array.from({ length: n }, (_, q) => shape.spot(random, q, n));
    return {
      // (which form of its entity it is part of, as the shape says: a dot is its entity, that
      // form and its place)
      form: shape.form ?? '',
      // WHAT IT IS MADE OF, but for the number its points carry and where its entity stands,
      // which are given it below. NUMBERS AND NAMES, AND NOTHING TO BE RUN: which shape it is, and
      // what that shape is made of; how its paint runs along a line, if it does ("arrow": how
      // fast; and if a place holds one point after another, how long each runs, and that it
      // begins again); whether it moves of itself; its places as spots; each place's colour, and
      // the number each of the book's colours goes by; its own number; how strong its paint is;
      // and how much of each line there is along it.
      made: {
        shapeId: shape.id,
        made: shape.made,
        arrow: shape.arrow ? { ...shape.arrow } : null,
        moves: !!(shape.arrow || shape.moves),
        spots,
        colour: Uint16Array.from(spots, spot => colourAt(shape, spot)),
        colourNumbers: Object.fromEntries(numberOf),
        seed,
        strong: N.strong(shape.density),
        brush: brushOf(shape, frame.brushSaid, N.brush),
        arcs: shape.arrow ? arcsOf(shape, spots, frame) : null
      }
    };
  }

  // WHO IS HELD (5): each shape of each entity, where the scene has it. HOW MANY POINTS (3): an
  // entity's count is its density and its own size, and the share that is held of what may be
  // thinned.
  function heldOf() {
    const shapes = scene.shapes || [];
    const frames = new Map(),
      frameOf = entity => {
        if (!frames.has(entity)) {
          const said = (scene.entities || {})[entity] || { at: [0, 0, 0] };
          // ITS ONE STANDING (standing.js): where its middle is and how big it is, how it is set,
          // what goes on of itself, what carries it, and all that holds it, the outermost first.
          frames.set(entity, {
            ...standingOf(said),
            scale: said.scale ?? 1,
            held: said.heldBy ? [...said.heldBy].reverse().map(standingOf) : null,
            // (what brush is said for it here, by its form and above it)
            brushSaid: said.brushSaid || null
          });
        }
        return frames.get(entity);
      },
      holdings = shapes.map(shape => taken(shape, frameOf(shape.entity)));
    // A HOLDING'S NAME: whose it is, which shape, which form; and its LIFE. Written so that no
    // name can be taken for another, whatever letters the book's names are made of.
    // (A shape of an entity said twice in one scene is held once.)
    const wanted = new Map(
      shapes.map((shape, k) => [
        JSON.stringify([
          ...[shape.entity, shape.id, holdings[k].form],
          lifeOf(shape, frameOf(shape.entity))
        ]),
        k
      ])
    );
    // (each holding's own number: which it is, counted from 0)
    return [...wanted].map(([name, k], id) => ({
      id,
      name,
      entity: shapes[k].entity,
      form: holdings[k].form,
      made: { id, frame: frameOf(shapes[k].entity), ...holdings[k].made }
    }));
  }
  const held = heldOf(),
    // THE ANSWER AT A MOMENT (1), worked out from what each holding is made of.
    { at, points, keys, middles } = heldAt(held.map(one => one.made)),
    // HOW EACH HOLDING IS CARRIED, for whoever takes it from one standing to another (a change:
    // line.js): which way its entity is turned, whatever goes on of itself (four numbers, and
    // a fifth: how many times deeper its scene is), for each holding by its number; and where
    // its entity's middle is at the moment last asked about ("middles": held-at.js).
    turns = Float64Array.from(
      held.flatMap(one => [...turnOfFrame(one.made.frame), one.made.frame.deep])
    ),
    { WHO, PLACE, ROUND } = keys;

  // A POINT'S NAME (2): whose it is, and which point of theirs. The entity, the holding, the place,
  // and the round.
  // (who holds a point: the number its row carries says which)
  const holds = p => held[WHO[p]];
  const whose = p => ({
    entity: holds(p).entity,
    shape: holds(p).made.shapeId,
    form: holds(p).form,
    place: PLACE[p],
    round: ROUND[p]
  });
  const name = p => holds(p).name + '/' + PLACE[p] + '/' + ROUND[p];

  return {
    at,
    points,
    keys,
    carried: { turns, middles },
    name,
    whose,
    colours,
    // WHAT EACH HOLDING IS MADE OF, in the order of "who": what the points held at a moment are
    // worked out from, here (held-at.js) and on the graphics card (card-scene.js).
    holdings: () => held.map(one => one.made),
    // Who is held: each shape of each entity, the number its points carry ("WHO"), and how many points
    // it has.
    who() {
      return held.map(one => ({
        id: one.id,
        name: one.name,
        entity: one.entity,
        shape: one.made.shapeId,
        points: one.made.spots.length
      }));
    }
  };
}
export { createHeld, shareOf, brushOf, HELD_NUMBERS };
