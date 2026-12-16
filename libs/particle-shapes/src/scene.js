/* ============================================================
   WHAT A SCENE HOLDS: the seam under the top layer

   A scene of the book is SAID as the entities it holds, each as it stands there (said.js, where every word is
   written). The top layer (held.js) is GIVEN what that scene holds: entities with frames, and shapes. This file
   makes the one into the other, and it is the one place where what a shape is, is written down.

   It is worked out from the scene as read and the book's colours; and it changes nothing of what it is given.

   A FORM AND A FRAME. What an entity is inside, in one form of itself, is made ONCE for a book ("formsOf":
   painted.js makes it, knowing nothing of any scene). A scene gives it a FRAME: where, how big, how deep, which
   way. So an entity on six pages is one form and six frames; and that it is the same thing on each is not a
   matter of comparing: it is the one record.

   ------------------------------------------------------------
   WHAT A SCENE HOLDS

     entities    for each entity by its name, ITS FRAME: where it stands in the scene ("at": across, down,
                 deep), how big it is ("size"), at what share of its own size its paint is shown ("scale"),
                 whether it is set down as its own mirror ("mirrored"), which way it is turned
                 ("tilted"), whether it lies back ("lies"), how many times the room its form says its paint
                 takes here ("room"), and what brush is said for it here ("brushSaid")
     shapes      what is painted, each a SHAPE, in the order they are painted: the farthest first, but as
                 "on" and "under" say (see "inPaintingOrder")

   A SHAPE: one way one part of an entity is painted, as places that can each be asked where they are. IT IS ITS
   FORM'S: the very same shape in every scene the form is shown in.

     id          which shape it is; and "entity", whose
     form        which form of its entity it is part of, by its name. (A dot is its entity, that form, and
                 its place in it: said.js.)
     density, space     how thickly it is painted, and how much room it takes at the size its entity is itself
                        at: with its frame's "room", how many points it wants
     whole       it may not be thinned
     count       how many points it has on a full page, if its entity says its own count (it is then whole)
     made        WHAT IT IS MADE OF: numbers and names, and nothing to be run. It says which sum it is worked
                 out by ("sum": shape-at.js has them, by name). Where a spot of it is at a moment, the colour
                 of a spot, and how a place of it begins again, are all worked out from this
     spot(random, nth)   one of its places, as a SPOT, taken when its scene is made: a short list of numbers
                         that is the sum's own business, but for these two things the top layer relies on:
                           spot[0]   how far along its line the place is, from 0 to 1, if it runs along a line
                           spot[1]   which path of the shape the place runs: places with the same one run alike
     arrow       if its paint runs along a line: "speed"; and, if a place holds one point after another, how long
                 each runs ("run", as a share of its line), and that it begins again ("again")
     brush       the brush its own arrow says, in seconds, if it says one
     moves       it moves of itself, so it must be asked at every moment (left out, and with no arrow: it is still,
                 and is asked once)
   ============================================================ */
import { paintedBy, ownSize, turnsWhole } from './painted.js';
import { WAYS, setOf, setsNothing, frameOf as standingOf, standsAt } from './standing.js';
import { planThreadLoops } from './thread-curve.js';

// An entity that stands on another is this much nearer than the other is under its foot; and its
// foot is this far down its own painting.
const NEARER = 0.2,
  FOOT = 0.8;

// ---------------------------------------------------------------
// AN ENTITY AS IT STANDS IN ITS SCENE: what the book says of it (said.js), with what takes its
// scene to settle, settled.

// HOW AN ENTITY IS SET, as one table (standing.js, "setOf"): its stretch, its turns, and whether
// it is its own mirror ("faces": 'left'. Its painting is taken to face right).
const setBy = entity =>
  setOf({ turns: entity.turn || [], stretch: entity.stretch, mirrored: entity.faces === 'left' });
// HOW FAR BACK AN ENTITY'S OWN PLANE IS, AT A PLACE OF THE SCENE (across, down): the plane its
// painting is on, as it is set. For one that is not turned, that is how deep its middle is; for
// one that leans back, like ground, farther at its top and nearer at its bottom. No farther or
// nearer than the edges of its painting are. (Seen edge on, it is as deep as its middle.)
function backUnder(entity, wide, x, y) {
  const set = setBy(entity),
    size = entity.size,
    [a, b, c, d] = [set[0], set[1], set[3], set[4]],
    turned = a * d - b * c;
  if (Math.abs(turned) < 1e-9) return entity.depth;
  const halfWide = wide / 2,
    halfTall = (halfWide * entity.painting.height) / entity.painting.width,
    within = (v, most) => Math.max(-most, Math.min(most, v)),
    [dx, dy] = [(x - entity.at[0]) / size, (y - entity.at[1]) / size],
    across = within((dx * d - dy * b) / turned, halfWide),
    down = within((dy * a - dx * c) / turned, halfTall);
  return entity.depth + size * (set[6] * across + set[7] * down);
}
// AN ENTITY THAT STANDS ON ANOTHER ("on": the other's name). It is given the depth the other has where
// this one's foot is, and a little nearer: so it is in front of the other there, and behind what of
// the other is nearer us. A boat on a river that leans back. Craig: "I'm hardly able to actually see
// the boat going down the river. The river is hiding the boat completely."
// A CHILD IS IN ITS PARENT'S SPACE: it says how deep it is from its parent's middle, and its
// parent's standing sets it down (standing.js). So it is not asked where its parent's plane is:
// if its parent leans back, it is laid on that plane with it. AND IT IS A LITTLE NEARER US THAN
// IT IS SET DOWN ("nearer"): toward us, whichever way its parent is turned, and so is its child
// again.
function stoodOn(entity, all, wide, nearer) {
  const under = entity.on && all.find(other => other.name === entity.on);
  if (!under) return entity;
  if (entity.parent)
    return {
      ...entity,
      depth: under.depth + entity.depth,
      nearer: (under.nearer || 0) + nearer
    };
  const tall = (wide * entity.size * entity.painting.height) / entity.painting.width,
    foot = entity.at[1] + (FOOT - 0.5) * tall;
  return { ...entity, depth: backUnder(under, wide, entity.at[0], foot) - nearer };
}
// EVERY ENTITY OF A SCENE, AS IT STANDS: standing on what it stands on.
// WHAT IS SAID IN SHARES OF THE SCENE'S WIDTH IS TURNED INTO THE PAGE'S OWN MEASURE HERE, and
// nowhere else: where a thing's middle is, how deep it is, how far its motions carry it, and how
// fast it slides. (How large it is stays a share.)
// HOW FAR APART IN DEPTH THEY STAND ("apart") IS NOT HERE: every depth is as it is said, and the
// whole scene is so many times deeper at the last (standing.js, "deep"). So a thing that is
// turned in space is turned as it is said, however far apart the scene's things are set.
function asTheyStand(scene, apart) {
  const wide = scene.wide,
    settled = scene.holds.map(entity => ({
      ...entity,
      at: entity.at.map(far => far * wide),
      depth: entity.depth * wide,
      sways: (entity.sways || []).map(({ by, duration }) => ({
        by: by.map(far => far * wide),
        duration
      }))
    })),
    out = [];
  // (a thing after what it stands on: a child's parent is settled before it. The tree is laid
  // out so: said.js)
  for (const entity of settled) out.push(stoodOn(entity, [...out, ...settled], wide, NEARER / apart));
  return out;
}

// How far back an entity is: where its middle is.
const backOf = entity => entity.depth;

// THE ORDER THEY ARE PAINTED IN. What is painted later covers what was painted before. The
// farthest first, each by where its middle is; but TWO WORDS SAY WHICH IS OVER WHICH, whatever
// the depths are: an entity that makes way for another ("under") is painted before it, and one
// that stands on another ("on") after it. (Craig: "Hills part for river." "The river is hiding
// the boat completely.") Each in turn is the farthest of those that nothing still to come must
// be painted before.
function inPaintingOrder(all) {
  const left = [...all].sort((a, b) => backOf(b) - backOf(a)),
    // (whether "one" must be painted before "other")
    before = (one, other) => one.under === other.name || other.on === one.name,
    out = [];
  while (left.length) {
    const next = left.findIndex(one => !left.some(other => other !== one && before(other, one)));
    if (next < 0)
      throw new Error(
        'These cannot be painted in any order, by what each stands on and makes way for: ' +
          left.map(one => one.name).join(', ')
      );
    out.push(...left.splice(next, 1));
  }
  return out;
}

// THE FORMS OF A BOOK, EACH MADE ONCE. "palette": the book's colours. It gives formOf(entity,
// wide): the shapes an entity paints in the form it is shown as, at the size it is itself at,
// for scenes so wide. Asked again for the same entity and form, it gives the same ones.
function formsOf(palette) {
  const made = new Map();
  return function formOf(entity, wide) {
    // (and by all it may say of its paint where it stands: that is part of what it is made of)
    const called = JSON.stringify([
      ...[entity.name, entity.form, wide, entity.swing, !!entity.still],
      ...[entity.stroke, entity.runs, entity.arrows, entity.body],
      ...[entity.density, entity.dots, entity.palette, entity.alpha ?? 1]
    ]);
    if (!made.has(called)) made.set(called, paintedBy(entity, { wide }, palette.names));
    return made.get(called);
  };
}

// WHAT ONE SCENE HOLDS. "scene": the scene, as the book was read (said.js): how "wide" it is, and
// what it "holds". "palette": the book's colours (palette.js). "apart": how far apart in depth its
// entities stand (1: as said).
// Build a first-class live Thread shape whose curve follows target actors' live 3D centres.
function threadShapeOf(entity, entities, palette, wide, apart) {
  const th = entity.thread,
    colours = (entity.palette || th.palette).map(hex => palette.names.get(hex)),
    targetFrames = entity.follows.map(entry => {
      if (Array.isArray(entry)) {
        return {
          ...standingOf({ at: [entry[0] * wide, entry[1] * wide, (entry[2] || 0) * wide], deep: apart }),
          scale: 1,
          held: null
        };
      }
      if (entry && typeof entry === 'object') {
        const target = entities[entry.of],
          [dx, dy, dz] = entry.offset;
        return {
          ...standingOf({
            ...target,
            at: [target.at[0] + dx * wide, target.at[1] + dy * wide, target.at[2] + dz * wide]
          }),
          entityName: entry.of,
          offset: [dx * wide, dy * wide, dz * wide],
          scale: target.scale ?? 1,
          held: target.heldBy ? [...target.heldBy].reverse().map(standingOf) : null
        };
      }
      const target = entities[entry];
      return {
        ...standingOf(target),
        entityName: entry,
        offset: [0, 0, 0],
        scale: target.scale ?? 1,
        held: target.heldBy ? [...target.heldBy].reverse().map(standingOf) : null
      };
    }),
    pLen = colours.length,
    TAU = Math.PI * 2,
    tmpStands = { by: new Float64Array(9), about: [0, 0, 0] },
    restAnchors = targetFrames.map(tf => {
      const { about } = standsAt(tf, 0, 0, tmpStands);
      return [about[0], about[1], about[2]];
    }),
    curveSpec = {
      ...entity.curve,
      loop: th.loop,
      loopSize: entity.curve.loopSize * wide,
      loopGap: entity.curve.loopGap * wide,
      minRadius: (entity.curve.minRadius || 0.048) * wide
    };
  curveSpec.plan = curveSpec.kind === 'cubic' ? planThreadLoops(restAnchors, curveSpec) : null;
  return {
    id: entity.name + ':thread',
    entity: entity.name,
    form: entity.form,
    density: entity.density,
    space: 1,
    whole: entity.dots !== undefined,
    count: entity.dots,
    moves: true,
    made: {
      sum: 'thread',
      colours,
      targetFrames,
      curve: curveSpec,
      width: th.width * wide,
      speed: th.speed,
      shimmer: th.shimmer,
      loop: th.loop,
      sparks: th.sparks,
      depthOffset: entity.depth * apart
    },
    spot(random, q, n = 1) {
      const holdAlpha = entity.alpha ?? 1;
      if (th.sparks) {
        const sc = th.sparkCount,
          sparkIdx = q % sc,
          u0 = (((sparkIdx + 0.5) / sc) + (random() - 0.5) * 0.0026 + 1) % 1,
          rf = Math.pow(random(), 0.72),
          lateral = (random() < 0.5 ? 1 : -1) * rf,
          ci = rf < 0.38 ? pLen - 1 : Math.max(0, pLen - 2 - (rf > 0.72 ? 1 : 0)),
          dotScale = th.dotMax - (th.dotMax - th.dotMin) * rf,
          dotAlpha = (rf < 0.5 ? th.alphaMax : th.alphaMax - (th.alphaMax - th.alphaMin) * ((rf - 0.5) / 0.5)) * holdAlpha;
        return [u0, lateral, ci, dotScale, dotAlpha, sparkIdx * 1.618034];
      }
      const u0 = (q + random()) / Math.max(1, n),
        lateral = random() + random() - 1,
        isGlint = random() < 0.16 * (0.5 + th.shimmer),
        ci = isGlint
          ? pLen - 1
          : Math.min(pLen - 1, Math.floor((0.20 + (1 - Math.abs(lateral)) * 0.48 + random() * 0.32) * pLen)),
        dotScale = th.dotMin + (th.dotMax - th.dotMin) * (isGlint ? 0.65 + 0.35 * random() : random()),
        dotAlpha = (isGlint
          ? Math.min(1, th.alphaMax * 1.05)
          : th.alphaMin + (th.alphaMax - th.alphaMin) * (1 - 0.35 * Math.abs(lateral)) * (0.72 + 0.28 * random())) * holdAlpha;
      return [u0, lateral, ci, dotScale, dotAlpha, random() * TAU];
    }
  };
}

function sceneOf(scene, palette, apart = 1, forms = formsOf(palette)) {
  const all = asTheyStand(scene, apart),
    ordered = inPaintingOrder(all),
    entities = {};
  // 1. Settle every held entity's standing frame first, so relational entities (such as a live
  // Thread following floating orbs) can reference any target actor regardless of paint order.
  for (const entity of ordered) {
    const whole = entity.still ? [] : (entity.swing || []).filter(turnsWhole);
    entities[entity.name] = {
      at: [entity.at[0], entity.at[1], entity.depth],
      size: entity.size,
      // (THE FORK, "evenDots": its dots are no bigger for it. Craig, 29 November, of the gull
      // shown near: "can we keep the dot size the same? They get really big when zooming in")
      scale: entity.even ? 1 : ownSize(entity),
      set: setBy(entity),
      // HOW FAR APART IN DEPTH THE SCENE'S THINGS STAND: all of it so many times deeper.
      deep: apart,
      // (a child: how much nearer us it is than its parent's standing sets it down)
      nearer: entity.nearer || 0,
      // WHAT CARRIES IT TO AND FRO ("sways"): each motion that moves it, its own and those of
      // all that hold it (said.js lays the tree out): how far, and how long that takes.
      sways: entity.sways || [],
      // WHAT GOES ON OF ITSELF AND TURNS IT WHOLE ("motions": standing.js, "movedAt")
      motions: [
        ...whole.map(({ about, axis, angle, pace, phase, power, rides, heavy, sits }) => ({
          ...{ axis: axis || WAYS.depth, angle, pace, phase, power },
          // (it rides water: and is lifted so far, in shares of its size here)
          ...(rides !== undefined ? { rides: rides * scene.wide, heavy, sits } : {}),
          through: [about[0] * scene.wide, about[1] * scene.wide, (about[2] || 0) * scene.wide]
        })),
        // (and the whole of it answers a part of it that beats: carried up and down so far, in
        // step with that part)
        ...(entity.still ? [] : entity.swing || [])
          .filter(swing => swing.answers !== undefined)
          .map(({ pace, phase, power, answers }) => ({
            ...{ axis: WAYS.depth, angle: 0, pace, phase, power, through: [0, 0, 0] },
            lifts: answers * scene.wide
          })),
        ...(entity.spin
          ? [{ axis: WAYS.upright, through: [0, 0, 0], ...entity.spin, round: true }]
          : [])
      ],
      // (and where its dots are no bigger, there are more of them: whoever's paint it is)
      room: entity.paint && entity.paint.size && !entity.even ? 1 : ownSize(entity) ** 2,
      brushSaid: { form: entity.brush ?? null, above: entity.brushAbove ?? null }
    };
  }
  // WHAT HOLDS IT, AND HANDS IT ITS STANDING ("heldBy"): of all that hold a thing, the nearest
  // first, each that is set another way than it was painted, or goes on of itself.
  const named = Object.fromEntries(all.map(entity => [entity.name, entity]));
  for (const entity of all) {
    const turning = [];
    for (let up = named[entity.parent]; up; up = named[up.parent]) {
      const { at, size, sways, set, motions } = entities[up.name];
      if (!setsNothing(set) || motions.length)
        turning.push({ entityName: up.name, at, size, sways, set, motions });
    }
    entities[entity.name].heldBy = turning.length ? turning : null;
  }
  // 2. Build shapes in painting order (live Threads directly from targetFrames; painted forms via formsOf).
  const shapes = ordered.flatMap(entity =>
    entity.thread
      ? [threadShapeOf(entity, entities, palette, scene.wide, apart)]
      : forms(entity, scene.wide)
  );
  return { entities, shapes };
}

export { sceneOf, formsOf };
