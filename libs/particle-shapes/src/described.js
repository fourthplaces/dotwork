/* ============================================================
   A PAINTING SAID IN WORDS

   THIS FILE IS WHAT THE FORK ADDS (libs/particle-shapes, a fork of packages/particle-engine). Craig, 28 November:
   "I would love to be able to just describe these sorts of shapes and for the rendering engine to work." "Galaxy,
   whirlwind, murmuration ... torus knot ... double helix ... atom." "With the style that we have come up with."

   THE RULE IS ONE LINE: A DESCRIBED SHAPE IS A PAINTING, MADE BY FORMULA. A painting is its dots (said.js: x, y, c;
   and "z", how deep each is; "a", the way the brush went; "parts" and "p", which part each dot is of). A painting
   that came from a brush and one that came from a formula are the same rows of numbers, so NOTHING ELSE IN THE
   ENGINE CHANGES: a described shape is placed, turned, spun, swung, stroked, carried across a change on its river
   and blown in on the wind exactly as a painted one is, on the processor and on the graphics card alike.

   A form says it where it would name a painting:

       "forms": { "knot": { "painting": { "shape": "torus knot", "winds": 2, "loops": 3 }, "stroke": 1 } }

   WHAT ANY DESCRIPTION MAY SAY
     shape      which, by its name (SHAPES, below)
     dots       how many dots the painting has (6000 if not said). How many are SHOWN is the book's, as for any
                painting: by density, or the entity's own "dots".
     colours    its paint, as a list of colours ("#1c5d87"): the shape lays them along itself in its own order.
                Not said, the shape's own, taken from the book's Starry Night.
     cover      how much of its canvas counts as paint, from 0 to 1 (said.js, "painted"): more, and it is given
                more dots at the same density
     seed       any word or number: another seed, another scatter of the same shape
   and what its shape says (each lists its own words, with what they are if not said).

   HOW IT LIES IN SPACE. A painting's canvas is across and down; "z" is deep. A shape that goes round (a ring, a
   galaxy, a whirlwind, an atom's ring) is made LYING FLAT ABOUT ITS OWN UPRIGHT, because that is the line a "spin"
   goes round if it says no other: so a galaxy spins as a galaxy does with one word, and a scene leans it toward us
   with a "turn". A shape with PARTS (a galaxy's bands, a whirlwind's heights, an atom's rings) can be held part by
   part ("only"), each with a spin of its own: that is how the middle of a galaxy goes round faster than its rim.

   A SHAPE NOBODY HAS DESCRIBED can still be said, by its sums (formula.js): a "curve" is three sums of "t", a
   "surface" three sums of "u" and "v", each from 0 to 1. So the list below is where to begin, and not a limit.

   A motion of each dot's own in space (a flock that folds, dots running along a knot) is a form's "flows": flows.js.

   It takes from: chance.js, formula.js, land.js.
   ============================================================ */
import { seedOf, sourceOf } from './chance.js';
import { summed } from './formula.js';
import { landAt } from './land.js';

// The canvas a described painting is on: so many units wide and tall, its middle the shape's.
const CANVAS = 2000,
  TAU = Math.PI * 2;
// THE BOOK'S NIGHT, for a shape that says no colours: from deep blue through to the yellow of its
// stars.
const NIGHT = [
    '#13366d',
    '#1c5d87',
    '#2f7fb0',
    '#73b4c9',
    '#c8dfe6',
    '#e5b210',
    '#f4d35e',
    '#ffffff'
  ];

const said = (words, name, otherwise) => (words[name] === undefined ? otherwise : words[name]);
// A place on a ball, evenly, from two chances.
const onBall = (a, b) => {
  const down = 1 - 2 * a,
    level = Math.sqrt(Math.max(0, 1 - down * down));
  return [level * Math.cos(TAU * b), down, level * Math.sin(TAU * b)];
};
// A colour's place along its paint, kept from 0 up to (not at) 1; a sum that comes to nothing is 0.
const within = v => (v >= 0 ? Math.min(0.9999, v) : 0);
// A chance about the middle, gathered toward it.
const about = random => (random() + random() + random()) / 1.5 - 1;

// THE SHAPES, BY NAME. Each is given its words, a chance, and a way to set down a dot:
//     dot(across, down, deep, colour, part, lie)
// across, down and deep from the middle, 1 at the canvas's edge; "colour" from 0 to 1 along its
// paint; "part", the
// name of the part it is of (if the shape has parts); "lie", the way a brush would have gone there,
// as an angle on
// the canvas (not said: flat paint). Each says its own parts, and its own paint.
const SHAPES = {
  // A BALL: dots on its skin, its paint in bands from top to bottom. { size: 0.8, bands: 6 }
  ball: {
    paint: NIGHT,
    make(words, random, dot) {
      const size = said(words, 'size', 0.8),
        bands = said(words, 'bands', 6);
      return () => {
        const [x, y, z] = onBall(random(), random());
        dot(
          x * size,
          y * size,
          z * size,
          (((y + 1) / 2) * bands + random() * 0.35) % 1,
          undefined,
          Math.atan2(0, 1)
        );
      };
    }
  },
  // A RING, lying flat. { size: 0.85, thick: 0.03 }
  ring: {
    paint: NIGHT,
    make(words, random, dot) {
      const size = said(words, 'size', 0.85),
        thick = said(words, 'thick', 0.03);
      return () => {
        const round = random() * TAU,
          [a, b, c] = onBall(random(), random()),
          far = thick * Math.cbrt(random());
        dot(
          Math.cos(round) * size + a * far,
          b * far,
          Math.sin(round) * size + c * far,
          round / TAU,
          undefined,
          round + TAU / 4
        );
      };
    }
  },
  // A TORUS, lying flat: a ring with a body. { size: 0.62, thick: 0.26 }
  torus: {
    paint: NIGHT,
    make(words, random, dot) {
      const size = said(words, 'size', 0.62),
        thick = said(words, 'thick', 0.26);
      return () => {
        const round = random() * TAU,
          tube = random() * TAU,
          out = size + thick * Math.cos(tube);
        dot(
          Math.cos(round) * out,
          thick * Math.sin(tube),
          Math.sin(round) * out,
          (tube / TAU + (round / TAU) * 2) % 1,
          undefined,
          round + TAU / 4
        );
      };
    }
  },
  // A TORUS KNOT, facing us: one cord that winds round a ring "winds" times while it loops through
  // it "loops"
  // times, and meets itself. { winds: 2, loops: 3, size: 0.6, thick: 0.27, cord: 0.035 }
  'torus knot': {
    paint: NIGHT,
    make(words, random, dot) {
      const winds = said(words, 'winds', 2),
        loops = said(words, 'loops', 3),
        size = said(words, 'size', 0.6),
        thick = said(words, 'thick', 0.27),
        cord = said(words, 'cord', 0.035),
        at = along => {
          const out = size + thick * Math.cos(loops * along);
          return [
            out * Math.cos(winds * along),
            out * Math.sin(winds * along),
            thick * Math.sin(loops * along)
          ];
        };
      return () => {
        const along = random() * TAU,
          [x, y, z] = at(along),
          [nx, ny] = at(along + 0.001),
          [a, b, c] = onBall(random(), random()),
          far = cord * Math.cbrt(random());
        dot(
          x + a * far,
          y + b * far,
          z + c * far,
          ((along / TAU) * 3) % 1,
          undefined,
          Math.atan2(ny - y, nx - x)
        );
      };
    }
  },
  // A DOUBLE HELIX, standing: two strands, and the rungs between them. Its parts: strand_a,
  // strand_b, rungs.
  // { turns: 3, size: 0.3, tall: 0.9, rungs: 10 (to a turn), cord: 0.022 }
  'double helix': {
    paint: ['#1c5d87', '#73b4c9', '#e5b210', '#f4d35e', '#bb2211', '#c8dfe6'],
    parts: ['strand_a', 'strand_b', 'rungs'],
    make(words, random, dot) {
      const turns = said(words, 'turns', 3),
        size = said(words, 'size', 0.3),
        tall = said(words, 'tall', 0.9),
        rungs = said(words, 'rungs', 10),
        cord = said(words, 'cord', 0.022),
        slope = Math.atan2((2 * tall) / (turns * TAU), size);
      return () => {
        const which = random(),
          [a, b, c] = onBall(random(), random()),
          far = cord * Math.cbrt(random());
        if (which < 0.66) {
          const up = random(),
            other = which < 0.33,
            round = up * turns * TAU + (other ? Math.PI : 0);
          dot(
            Math.cos(round) * size + a * far,
            (up * 2 - 1) * tall + b * far,
            Math.sin(round) * size + c * far,
            other ? 0.3 * random() : 0.34 + 0.3 * random(),
            other ? 'strand_b' : 'strand_a',
            -Math.sin(round) > 0 ? slope : -slope
          );
        } else {
          const rung = Math.floor(random() * turns * rungs),
            up = (rung + 0.5) / (turns * rungs),
            round = up * turns * TAU,
            across = (random() * 2 - 1) * 0.92;
          dot(
            Math.cos(round) * size * across + a * far * 0.7,
            (up * 2 - 1) * tall + b * far * 0.7,
            Math.sin(round) * size * across + c * far * 0.7,
            across < 0 ? 0.7 : 0.9,
            'rungs',
            0
          );
        }
      };
    }
  },
  // A GALAXY, lying flat, AS ONE IS SEEN: a bulge of old gold light with a short bar through it;
  // arms of young blue stars that open out by one rule at every size, each with knots of pink
  // where stars are being made; an older, dimmer haze between the arms; and a thin halo of
  // lone stars about it all. Its parts: core, disc, halo (a scene may turn each at its own pace:
  // the heart is round, and may go round fast; the arms keep their shape only if they go round
  // as one). { arms: 2, wound: 1.6 (turns an arm goes round), size: 0.95 }
  galaxy: {
    paint: [
      ...['#101c46', '#1e3c8c', '#3a6fd2', '#7fb2ff', '#cfe3ff', '#ffffff'],
      ...['#ffe9b0', '#ffc76a', '#ff9d4a', '#ff7fb0']
    ],
    parts: ['core', 'disc', 'halo'],
    cover: 0.3,
    make(words, random, dot) {
      const arms = said(words, 'arms', 2),
        wound = said(words, 'wound', 1.05),
        size = said(words, 'size', 0.95),
        at = n => (n + 0.5) / 10,
        // (knots of new stars: so many on each arm, each at its own place along it)
        knots = Array.from({ length: arms * 7 }, (_, n) => [n % arms, 0.2 + 0.75 * random()]),
        // an arm: how far round it is, so far out (the same rule at every size)
        roundAt = (arm, far) => (arm / arms) * TAU + Math.log(far / 0.08) * (wound * TAU) / 2.5;
      return () => {
        const which = random();
        if (which < 0.2) {
          // its heart: a ball of old light, drawn out a little into a bar
          const [x, y, z] = onBall(random(), random()),
            far = 0.17 * random() ** 1.9;
          return dot(
            x * far * size * 1.5,
            y * far * size * 0.55,
            z * far * size,
            far < 0.02 ? at(5) : far < 0.07 ? at(6) : at(7 + (random() < 0.3 ? 1 : 0)),
            'core'
          );
        }
        if (which < 0.26) {
          // the halo: lone stars, far out and above and below
          const [x, y, z] = onBall(random(), random()),
            far = (0.35 + 0.65 * random() ** 0.7) * size;
          return dot(x * far, y * far * 0.5, z * far, at(random() < 0.5 ? 1 : 6), 'halo');
        }
        if (which < 0.44) {
          // the haze between the arms: old stars, thinner as it goes out
          const far = 0.1 + 0.85 * random() ** 1.25,
            round = random() * TAU;
          return dot(
            Math.cos(round) * far * size,
            about(random) * 0.02,
            Math.sin(round) * far * size,
            at(far < 0.35 ? 7 : random() < 0.5 ? 1 : 2),
            'disc',
            round + TAU / 4
          );
        }
        if (which < 0.52) {
          // a knot of new stars, on its arm
          const [arm, along] = knots[Math.floor(random() * knots.length)],
            [x, y, z] = onBall(random(), random()),
            far = 0.03 * random() ** 0.7,
            round = roundAt(arm, along);
          return dot(
            (Math.cos(round) * along + x * far) * size,
            y * far * 0.4,
            (Math.sin(round) * along + z * far) * size,
            at(random() < 0.6 ? 9 : 5),
            'disc'
          );
        }
        // an arm: narrow where it leaves the heart, wider and looser as it goes out; brightest
        // along its leading edge
        const far = 0.1 + 0.88 * random() ** 0.85,
          // (one in four is of a fainter arm, halfway between two)
          lesser = random() < 0.25,
          arm = Math.floor(random() * arms) + (lesser ? 0.5 : 0),
          off = about(random) * (random() < 0.5 ? 1 : 2.2),
          round = roundAt(arm, far) + off * (0.16 + 0.2 * far) + (random() < 0.12 ? about(random) : 0);
        dot(
          Math.cos(round) * far * size,
          about(random) * 0.014 * (1 - far * 0.5),
          Math.sin(round) * far * size,
          at(lesser ? 2 : Math.abs(off) < 0.22 ? (random() < 0.3 ? 5 : 4) : Math.abs(off) > 1 || far > 0.8 ? 2 : 3),
          'disc',
          round + TAU / 4 + 0.35
        );
      };
    }
  },
  // THE EARTH: a ball, with its land where the land is (land.js). Sea in three blues, lightest by
  // the shore; land by where it is (ice at the ends, forest, grass, the deserts where the deserts
  // are); cloud in bands and curls a little above it; and a thin shell of air, seen at its rim.
  // North is up, and Greenwich faces us. Its parts: surface, clouds, air. { size: 0.8 }
  // (A form of it should say "solid": or its far side shows through the near.)
  earth: {
    paint: [
      ...['#0a2a66', '#12489a', '#1d6fc0', '#1f6b3a', '#3d8f47', '#86a94e'],
      ...['#c8a55c', '#8d7b5e', '#e9f0f4', '#ffffff', '#8fd0ff']
    ],
    parts: ['surface', 'clouds', 'air'],
    cover: 0.5,
    make(words, random, dot) {
      const size = said(words, 'size', 0.8),
        at = n => (n + 0.5) / 11,
        DEG = 360 / TAU,
        // (where the deserts are: each a span east, and a span north)
        deserts = [
          ...[[-17, 58, 15, 33], [-118, -102, 22, 36], [58, 78, 24, 44], [78, 108, 36, 46]],
          ...[[114, 142, -31, -19], [13, 26, -29, -17], [-73, -67, -30, -15]]
        ],
        dry = (east, north) =>
          deserts.some(([w, e, s, n]) => east > w && east < e && north > s && north < n),
        landColour = (east, north) => {
          const frozen = Math.abs(north) > 70 || north < -62,
            greenland = north > 60 && east > -58 && east < -18;
          if (frozen || greenland) return 8;
          if (dry(east, north)) return random() < 0.75 ? 6 : 7;
          if (Math.abs(north) < 13) return random() < 0.7 ? 3 : 4;
          if (north > 50) return random() < 0.55 ? 3 : random() < 0.5 ? 7 : 4;
          return random() < 0.5 ? 4 : random() < 0.6 ? 5 : 3;
        },
        cloudy = (round, up) =>
          Math.sin(2 * round + 3 * Math.sin(3 * up)) +
            0.7 * Math.sin(5 * round - 2 * up + 1.3) +
            0.5 * Math.sin(9 * up + 2 * Math.cos(4 * round)) +
            0.5 * Math.cos(6 * up) +
            0.6 * Math.sin(17 * round + 11 * up + 5 * Math.sin(7 * up - 3 * round)) >
          1.45,
        // a place on the ball, as (east, north) in turns of the hand, set down so far out
        set = (round, up, out, colour, part) =>
          dot(
            Math.cos(up) * Math.sin(round) * out,
            -Math.sin(up) * out,
            -Math.cos(up) * Math.cos(round) * out,
            at(colour),
            part,
            0
          );
      return () => {
        const which = random();
        if (which > 0.94) {
          const [x, y, z] = onBall(random(), random()),
            out = size * (1.05 + 0.06 * random() ** 2);
          return dot(x * out, y * out, z * out, at(10), 'air', 0);
        }
        for (let tries = 0; tries < 60; tries++) {
          const [x, y, z] = onBall(random(), random()),
            up = Math.asin(-y),
            round = Math.atan2(x, -z),
            east = round * DEG,
            north = up * DEG;
          if (which > 0.78) {
            if (cloudy(round, up)) return set(round, up, size * 1.035, 9, 'clouds');
            continue;
          }
          const land = landAt(east, north);
          if (which < 0.56 !== land) continue;
          if (land) return set(round, up, size, landColour(east, north), 'surface');
          const shore = [[3, 0], [-3, 0], [0, 3], [0, -3]].some(([e, n]) => landAt(east + e, north + n));
          return set(round, up, size, shore ? 2 : random() < 0.5 ? 0 : 1, 'surface');
        }
        set(0, 0, size, 4, 'surface');
      };
    }
  },
  // A MAPLE, DESIGNED: a Japanese maple in its autumn, broader than it is tall, as one is drawn.
  // A short trunk that leans, and divides low into five limbs that go out low and then turn up;
  // from them, lesser limbs to every pad of leaves. THE LEAVES ARE HELD IN FLAT PADS, TIER OVER
  // TIER, under one dome: dark between the tiers, where the limbs are seen. EVERY LEAF IS A LEAF:
  // five points from one middle, each lying its own way. Lit from the upper left, in front: gold
  // and amber where the light falls, crimson and maroon under each pad and on the far side; and
  // each pad a little its own colour, as no two boughs turn at once. The leaves it has let go lie
  // in a pool about its foot, drawn out downwind, and a few are in the air on their way there.
  // Its parts: wood, leaves, fallen, falling. { size: 1 }
  maple: {
    paint: [
      ...['#2c1c15', '#5a3c2c', '#946a4c'],
      ...['#4a0d14', '#7a1420', '#b01e23', '#d93a1f', '#ee6a1e', '#f79a2a', '#fcc94a', '#ffe9a0']
    ],
    parts: ['wood', 'leaves', 'fallen', 'falling'],
    cover: 0.4,
    make(words, random, dot) {
      const size = said(words, 'size', 1),
        at = n => (n + 0.5) / 11,
        unit = v => {
          const long = Math.hypot(v[0], v[1], v[2]) || 1;
          return [v[0] / long, v[1] / long, v[2] / long];
        },
        mixed = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t],
        // (a line that bends: from a, toward b, to c)
        bent = (a, b, c, t) => mixed(mixed(a, b, t), mixed(b, c, t), t),
        // (in here, up is up: a dot is set down with "down" as less of it)
        FOOT = -0.74,
        // THE DOME ITS LEAVES ARE UNDER: from so high above its foot, to its top; and how far
        // out it reaches, at each share of that height. It leans downwind as it rises.
        CROWN = { from: FOOT + 0.43, to: FOOT + 1.34 },
        reachAt = h => 0.1 + 0.8 * Math.sqrt(Math.max(0, 1 - h ** 2.3)),
        leanAt = h => 0.04 + 0.09 * h,
        LIGHT = unit([-0.5, 0.72, -0.48]),
        wood = [],
        pads = [];
      // A LENGTH OF WOOD, kept as places along it, each with how thick it is there.
      const length = (a, b, c, thick, thin, order) => {
        const steps = Math.ceil((Math.hypot(c[0] - a[0], c[1] - a[1], c[2] - a[2]) + 0.05) / 0.012);
        for (let n = 0; n <= steps; n++)
          wood.push({ p: bent(a, b, c, n / steps), thick: thick + (thin - thick) * (n / steps), order });
      };
      // THE TRUNK: it leans one way and comes back, and is wide at its foot.
      const fork = [0.05, FOOT + 0.33, 0.01],
        trunkAt = t => bent([-0.03, FOOT, 0], [0.1, FOOT + 0.14, 0.02], fork, t);
      length([-0.03, FOOT, 0], [0.1, FOOT + 0.14, 0.02], fork, 0.062, 0.04, 0);
      for (let n = 0; n < 40; n++) {
        const round = random() * TAU,
          out = 0.05 + 0.07 * random() ** 2;
        wood.push({
          p: [-0.03 + Math.cos(round) * out, FOOT + 0.035 * (1 - out / 0.12), Math.sin(round) * out],
          thick: 0.02,
          order: 0
        });
      }
      // THE PADS, TIER OVER TIER: each tier so high in the dome, with so many pads, set round it
      // from so far out to so far out (in shares of the dome's reach there).
      const TIERS = [
        ...[[0.04, 6, 0.5, 0.84], [0.3, 9, 0.38, 1], [0.56, 7, 0.2, 0.96]],
        ...[[0.8, 4, 0.1, 0.8], [1, 1, 0, 0]]
      ];
      TIERS.forEach(([h, count, inner, outer], tier) => {
        const turned = random() * TAU;
        for (let n = 0; n < count; n++) {
          const round = turned + (n / count) * TAU + about(random) * 0.25,
            out = reachAt(h) * (inner + (outer - inner) * (n % 2 ? random() : 0.75 + 0.25 * random())),
            high = CROWN.from + (CROWN.to - CROWN.from - 0.1) * h + about(random) * 0.085;
          pads.push({
            c: [leanAt(h) + Math.cos(round) * out, high, Math.sin(round) * out * 0.92],
            r: (tier < 2 ? 0.2 : 0.17) + 0.07 * random(),
            round,
            tier,
            // (its own colour: a little toward red, or toward gold)
            turnedBy: about(random) * 0.16
          });
        }
      });
      // THE LIMBS. Five great ones, each out low and then up, to a pad of the second tier that
      // lies its way; and from along each, a lesser limb to every other pad that lies its way.
      const between = (a, b) => Math.abs(((a - b + TAU * 1.5) % TAU) - Math.PI),
        great = Array.from({ length: 5 }, (_, k) => {
          const round = (k / 5) * TAU + 0.4 + about(random) * 0.2,
            to = pads
              .filter(pad => pad.tier === 1)
              .reduce((best, pad) => (between(pad.round, round) < between(best.round, round) ? pad : best)),
            from = trunkAt(0.8 + 0.2 * random()),
            end = [to.c[0], to.c[1] - to.r * 0.2, to.c[2]],
            low = [from[0] + (end[0] - from[0]) * 0.55, from[1] + 0.03, from[2] + (end[2] - from[2]) * 0.55];
          to.held = true;
          length(from, low, end, 0.034, 0.012, 1);
          return { round: to.round, from, low, end };
        });
      for (const pad of pads) {
        if (pad.held) continue;
        const limb = great.reduce((best, one) =>
            between(one.round, pad.round) < between(best.round, pad.round) ? one : best
          ),
          // (a pad low in the dome leaves its limb early; a high one, late)
          left = Math.min(0.92, 0.2 + 0.22 * pad.tier + 0.2 * random()),
          from = bent(limb.from, limb.low, limb.end, left),
          end = [pad.c[0], pad.c[1] - pad.r * 0.2, pad.c[2]],
          mid = mixed(from, end, 0.5),
          rise = pad.tier > 1 ? -0.05 : 0.06;
        length(from, [mid[0], mid[1] - rise, mid[2]], end, 0.016, 0.006, 2);
      }
      const padsBy = pads.reduce((sum, pad) => sum + pad.r * pad.r, 0),
        woodBy = wood.reduce((sum, one) => sum + one.thick, 0),
        chosen = (list, all, weigh) => {
          let left = random() * all;
          for (const one of list) if ((left -= weigh(one)) <= 0) return one;
          return list[list.length - 1];
        },
        waiting = [];
      // A LEAF: five points from one middle, in a plane of its own. "c": its middle; "lit": how
      // much light is on it, from 0 to 1; "flat": it lies on the ground.
      const leaf = (c, lit, part, flat) => {
        const turn = random() * TAU,
          tip = flat ? 0.06 : 0.55 * random(),
          tipTo = random() * TAU,
          // (the plane it lies in: two lines across it, leaned a little off the level)
          a = unit([Math.cos(turn), Math.sin(tipTo) * tip, Math.sin(turn)]),
          b = unit([-Math.sin(turn), Math.cos(tipTo) * tip - (flat ? 0 : 0.3), Math.cos(turn)]),
          long = 0.042 + 0.02 * random(),
          shade = Math.max(0, Math.min(6.99, lit * 7 + about(random) * 0.8)),
          set = (u, v, lighter, lie) =>
            waiting.push([
              Math.max(-1, Math.min(1, (c[0] + a[0] * u + b[0] * v) * size)),
              Math.max(-1, Math.min(1, -(c[1] + a[1] * u + b[1] * v) * size)),
              (c[2] + a[2] * u + b[2] * v) * size,
              at(3 + Math.max(0, Math.min(7, Math.floor(shade) + lighter))),
              part,
              lie
            ]);
        [-1.35, -0.68, 0, 0.68, 1.35].forEach((off, n) => {
          const reach = long * [0.52, 0.86, 1, 0.86, 0.52][n],
            u = Math.sin(off),
            v = Math.cos(off),
            lie = Math.atan2(-(a[1] * u + b[1] * v), a[0] * u + b[0] * v);
          set(u * reach * 0.38, v * reach * 0.38, 0, lie);
          set(u * reach * 0.7, v * reach * 0.7, 0, lie);
          set(u * reach, v * reach, 1, lie);
        });
        set(0, 0, 0, undefined);
        set(0, -long * 0.5, -1, Math.atan2(b[1], -b[0]));
      };
      const grown = () => {
        const which = random();
        if (which < 0.2) {
          // wood: about its limb, lighter on the side the light is (as many dots at a time as a
          // leaf has)
          for (let n = 0; n < 17; n++) {
            const { p, thick, order } = chosen(wood, woodBy, one => one.thick),
              [x, y, z] = onBall(random(), random()),
              lit = x * LIGHT[0] + y * LIGHT[1] + z * LIGHT[2];
            waiting.push([
              (p[0] + x * thick) * size,
              -(p[1] + y * thick * 0.5) * size,
              (p[2] + z * thick) * size,
              at(lit > 0.4 ? 2 : lit > -0.25 || order > 1 ? 1 : 0),
              'wood',
              TAU / 4 + about(random) * 0.3
            ]);
          }
          return;
        }
        if (which < 0.88) {
          // a leaf in a pad: most on its top, and at its rim; few beneath
          const pad = chosen(pads, padsBy, one => one.r * one.r),
            round = random() * TAU,
            far = pad.r * random() ** 0.45,
            share = far / pad.r,
            top = random() < 0.8,
            high = (top ? 1 : -0.55) * 0.36 * pad.r * Math.sqrt(1 - share * share) * random() ** 0.3,
            c = [pad.c[0] + Math.cos(round) * far, pad.c[1] + high - 0.04 * share * share, pad.c[2] + Math.sin(round) * far],
            // (the light on it: where it is on the whole tree, where on its own pad, and whether
            // it is on top of it)
            whole = unit([c[0] - 0.08, c[1] - (CROWN.from + 0.25), c[2]]),
            lit =
              0.36 +
              0.3 * (whole[0] * LIGHT[0] + whole[1] * LIGHT[1] + whole[2] * LIGHT[2]) +
              0.16 * (Math.cos(round) * LIGHT[0] + Math.sin(round) * LIGHT[2]) * share +
              (top ? 0.2 : -0.22) +
              pad.turnedBy;
          return leaf(c, Math.max(0, Math.min(1, lit)), 'leaves', false);
        }
        if (which < 0.982) {
          // a fallen leaf: in a pool about its foot, thickest near it, drawn out downwind
          const round = random() * TAU,
            far = 0.06 + 0.8 * random() ** 1.5,
            blown = random() < 0.3 ? 0.5 * random() : 0;
          return leaf(
            [Math.cos(round) * far + blown + 0.05, FOOT + 0.004 + 0.01 * random(), Math.sin(round) * far * 0.85],
            0.2 + 0.5 * random(),
            'fallen',
            true
          );
        }
        // a leaf in the air: let go from the lee of the dome, on one of three long falls downwind
        const fall = Math.floor(random() * 3),
          along = random(),
          from = [0.35 + 0.2 * fall, CROWN.from + 0.25 - 0.08 * fall, -0.25 + 0.25 * fall],
          to = [0.6 + 0.16 * fall, FOOT + 0.03, -0.1 + 0.2 * fall],
          over = [to[0] + 0.12, from[1] - 0.1, to[2]],
          p = bent(from, over, to, along);
        leaf(
          [p[0] + about(random) * 0.13, p[1] + about(random) * 0.08, p[2] + about(random) * 0.13],
          0.45 + 0.5 * random(),
          'falling',
          false
        );
      };
      return () => {
        while (!waiting.length) grown();
        dot(...waiting.pop());
      };
    }
  },
  // A WHIRLWIND, standing: a funnel, narrow at the ground and wide above, in streaks that climb
  // round it; and
  // the dust it lifts. Its parts, from the ground up: dust, low, mid, high. { twist: 1.6 (turns
  // from foot to
  // top), streaks: 9, size: 0.8, tall: 0.9 }
  whirlwind: {
    paint: ['#13366d', '#1c5d87', '#73b4c9', '#c8dfe6', '#ffffff', '#f4d35e'],
    parts: ['dust', 'low', 'mid', 'high'],
    make(words, random, dot) {
      const twist = said(words, 'twist', 1.6),
        streaks = said(words, 'streaks', 9),
        size = said(words, 'size', 0.8),
        tall = said(words, 'tall', 0.9);
      return () => {
        if (random() < 0.14) {
          const round = random() * TAU,
            far = (0.15 + 0.5 * random() ** 0.7) * size;
          return dot(
            Math.cos(round) * far,
            tall - 0.12 * random() ** 2,
            Math.sin(round) * far,
            0.75 + 0.25 * random(),
            'dust',
            round + TAU / 4
          );
        }
        const up = random(),
          wide = (0.07 + 0.93 * up ** 1.7) * size,
          streak = Math.floor(random() * streaks),
          round = (streak / streaks) * TAU + up * twist * TAU + about(random) * 0.16,
          out = wide * (1 + about(random) * 0.07);
        dot(
          Math.cos(round) * out,
          tall - up * 2 * tall,
          Math.sin(round) * out,
          (0.1 + 0.6 * up + 0.2 * (streak % 2)) % 1,
          up < 0.33 ? 'low' : up < 0.66 ? 'mid' : 'high',
          -Math.sin(round) > 0 ? -0.5 : 0.5
        );
      };
    }
  },
  // AN ATOM: a heart of two kinds of ball, and rings lying flat, each with the things that go round
  // on it. Its
  // parts: nucleus, ring_1, ring_2, ring_3 (a scene leans each ring its own way, and spins it).
  // { size: 0.85, heart: 0.15, electrons: 1 (on each ring) }
  // THE RINGS ARE ALL ONE SIZE: an atom is known by three rings alike that cross, each leaned its
  // own way about one heart (rings of three sizes, lying nearly flat, are a target and not an atom).
  atom: {
    paint: ['#bb2211', '#dc4c08', '#2f7fb0', '#73b4c9', '#1c5d87', '#f4d35e', '#ffffff'],
    parts: ['nucleus', 'ring_1', 'ring_2', 'ring_3'],
    make(words, random, dot) {
      const size = said(words, 'size', 0.85),
        heart = said(words, 'heart', 0.15),
        electrons = said(words, 'electrons', 1),
        balls = Array.from({ length: 14 }, () =>
          onBall(random(), random()).map(v => v * heart * 0.62 * Math.cbrt(random()))
        );
      return () => {
        const which = random();
        if (which < 0.28) {
          const n = Math.floor(random() * balls.length),
            [x, y, z] = onBall(random(), random()),
            far = heart * 0.42;
          return dot(
            balls[n][0] + x * far,
            balls[n][1] + y * far,
            balls[n][2] + z * far,
            n % 2 ? 0.05 + 0.2 * random() : 0.32 + 0.2 * random(),
            'nucleus'
          );
        }
        const ring = Math.floor(((which - 0.28) / 0.72) * 3),
          out = size;
        if (random() < 0.3) {
          // what goes round on it: a small bright ball, and a tail behind it
          const n = Math.floor(random() * electrons),
            behind = random() ** 2.2 * 0.7,
            round = (n / electrons) * TAU + ring * 1.3 - behind,
            [x, y, z] = onBall(random(), random()),
            far = 0.055 * (1 - behind) ** 2 * Math.cbrt(random());
          return dot(
            Math.cos(round) * out + x * far,
            y * far,
            Math.sin(round) * out + z * far,
            behind < 0.1 ? 0.99 : 0.75 + 0.1 * random(),
            'ring_' + (ring + 1),
            round + TAU / 4
          );
        }
        const round = random() * TAU;
        dot(
          Math.cos(round) * out,
          about(random) * 0.006,
          Math.sin(round) * out,
          0.45 + 0.1 * random(),
          'ring_' + (ring + 1),
          round + TAU / 4
        );
      };
    }
  },
  // A FLOCK, as a murmuration is at one moment: thousands of small birds in one long folding
  // ribbon, thick
  // where it turns. { size: 0.9, folds: 2.4 }
  flock: {
    paint: ['#c8dfe6', '#73b4c9', '#ffffff', '#2f7fb0', '#f4d35e'],
    cover: 0.2,
    make(words, random, dot) {
      const size = said(words, 'size', 0.9),
        folds = said(words, 'folds', 2.4);
      return () => {
        const along = random() * 2 - 1,
          bend = Math.sin(along * folds * Math.PI),
          thick = 0.07 + 0.2 * Math.cos(along * folds * Math.PI) ** 2 * (1 - along * along * 0.6),
          [a, b, c] = onBall(random(), random()),
          far = thick * random() ** 0.5,
          wing = (random() - 0.5) * 0.02;
        dot(
          (along * 0.95 + a * far * 0.6 + wing) * size,
          (bend * 0.34 - along * 0.18 + b * far + Math.abs(wing) * 0.6) * size,
          (Math.cos(along * folds * 2.1) * 0.4 + c * far) * size,
          random(),
          undefined,
          Math.atan2(Math.cos(along * folds * Math.PI) * folds * 1.07 - 0.18, 0.95)
        );
      };
    }
  },
  // A SHELL, AS A NAUTILUS CUT THROUGH, facing us: one wall that winds out, three times as far
  // from its middle at each turn; and its chambers, each closed by a thin wall that goes from the
  // outer wall IN TO THE TURN BEFORE (and not to the middle: walls to the middle make a wheel),
  // bowed back toward the middle of the shell. The last third of a turn has no walls: it is where
  // the animal lived. Mother-of-pearl inside, and stripes of rust on the outside of the last turn.
  // { turns: 2.8, size: 0.88, chambers: 13 (to a turn) }
  shell: {
    paint: ['#5a2a14', '#a4582a', '#e39a4a', '#f6dfb4', '#ffffff', '#b9d6e6', '#e8bccb'],
    cover: 0.3,
    make(words, random, dot) {
      const turns = said(words, 'turns', 2.8),
        size = said(words, 'size', 0.88),
        chambers = said(words, 'chambers', 13),
        at = n => (n + 0.5) / 7,
        all = turns * TAU,
        grows = Math.log(3) / TAU,
        // how far out the wall is, so far round (it ends at the shell's size); and, a turn
        // before, the wall inside it (none, in the first turn)
        outAt = round => size * Math.exp(grows * (round - all)),
        inAt = round => (round > TAU ? outAt(round - TAU) : 0),
        // (where the whole of it lies about the middle it winds from: so that the shell, and not
        // that middle, is set in the middle of the canvas, and fills it to its size)
        box = Array.from({ length: 90 }, (_, n) => all - (TAU * n) / 90).reduce(
          (b, round) => {
            const x = Math.cos(round) * outAt(round),
              y = -Math.sin(round) * outAt(round);
            return [Math.min(b[0], x), Math.max(b[1], x), Math.min(b[2], y), Math.max(b[3], y)];
          },
          [0, 0, 0, 0]
        ),
        fits = (2 * size) / Math.max(box[1] - box[0], box[3] - box[2]),
        set = (round, out, deep, colour, lie) =>
          dot(
            (Math.cos(round) * out - (box[0] + box[1]) / 2) * fits,
            (-Math.sin(round) * out - (box[2] + box[3]) / 2) * fits,
            deep * fits,
            at(colour),
            undefined,
            lie
          ),
        lived = all - 0.36 * TAU,
        walls = Math.floor((lived / TAU) * chambers);
      return () => {
        const which = random();
        if (which < 0.46) {
          // the wall: thicker as it goes out; striped with rust on the last turn, pale within
          const round = all * random() ** 0.55,
            out = outAt(round) * (1 + 0.035 * about(random)),
            last = round > all - TAU,
            stripe = Math.sin(round * 15 + 3 * Math.sin(round * 2.3)) > 0.25;
          return set(
            round,
            out,
            about(random) * 0.05 * out,
            last ? (stripe ? (random() < 0.5 ? 1 : 2) : 3) : random() < 0.6 ? 3 : 4,
            -round - TAU / 4
          );
        }
        if (which < 0.78) {
          // a chamber's wall: from the outer wall in to the turn before, bowed back
          const k = 1 + Math.floor(random() * walls),
            round = (k / chambers) * TAU + 0.3 * TAU,
            share = random(),
            bowed = round - 0.3 * Math.sin(Math.PI * share) - 0.12 * (1 - share),
            from = inAt(round),
            out = from + (outAt(round) - from) * share;
          return set(bowed, out, about(random) * 0.04 * out, random() < 0.7 ? 4 : 3, -bowed);
        }
        // mother-of-pearl, within the chambers: most of it by the outer wall
        const round = 0.3 * TAU + (all - 0.3 * TAU) * random() ** 0.6,
          from = inAt(round),
          out = from + (outAt(round) - from) * random() ** 0.5;
        set(round, out, about(random) * 0.03 * out, random() < 0.5 ? 5 : 6, -round - TAU / 4);
      };
    }
  },
  // A CURVE, BY ITS SUMS: where it is across, down and deep, each a sum of "t", which goes from 0 to
  // 1 along it. { across, down, deep: 0, thick: 0.02, size: 1, colour: "t" }
  curve: {
    paint: NIGHT,
    cover: 0.08,
    make(words, random, dot) {
      const sum = name => summed(said(words, name, 0), ['t'], 'The ' + name + ' of a curve'),
        [across, down, deep] = ['across', 'down', 'deep'].map(sum),
        colour = summed(said(words, 'colour', 't'), ['t'], 'The colour of a curve'),
        thick = said(words, 'thick', 0.02),
        size = said(words, 'size', 1);
      return () => {
        const t = random(),
          [a, b, c] = onBall(random(), random()),
          far = thick * Math.cbrt(random()),
          on = 1e-4;
        dot(
          across(t) * size + a * far,
          down(t) * size + b * far,
          deep(t) * size + c * far,
          within(colour(t)),
          undefined,
          Math.atan2(down(t + on) - down(t - on), across(t + on) - across(t - on))
        );
      };
    }
  },
  // A SURFACE, BY ITS SUMS: each a sum of "u" and "v", which go from 0 to 1 over it. Its brush goes
  // the way "u" does. { across, down, deep: 0, size: 1, colour: "u" }
  surface: {
    paint: NIGHT,
    cover: 0.2,
    make(words, random, dot) {
      const letters = ['u', 'v'],
        sum = name => summed(said(words, name, 0), letters, 'The ' + name + ' of a surface'),
        [across, down, deep] = ['across', 'down', 'deep'].map(sum),
        colour = summed(said(words, 'colour', 'u'), letters, 'The colour of a surface'),
        size = said(words, 'size', 1);
      return () => {
        const u = random(),
          v = random(),
          on = 1e-4;
        dot(
          across(u, v) * size,
          down(u, v) * size,
          deep(u, v) * size,
          within(colour(u, v)),
          undefined,
          Math.atan2(down(u + on, v) - down(u - on, v), across(u + on, v) - across(u - on, v))
        );
      };
    }
  }
};

// THE PAINTINGS ALREADY MADE, by what was said of each: said the same way twice, a shape is the one
// painting (so
// that two forms that each hold a part of it hold parts of the same dots).
const made = new Map();

// Single-source alias table matching Rust `dotwork-brushwork::fields::canonical_procedural_shape` 1:1.
const SHAPE_ALIASES = {
  sphere: 'ball',
  orb: 'ball',
  disc: 'ball',
  circle: 'ball',
  halo: 'ring',
  torus_knot: 'torus knot',
  double_helix: 'double helix',
  helix: 'double helix',
  star: 'atom',
  spark: 'atom',
  wave: 'flock',
  ribbon: 'flock',
  leaf: 'flock',
  cloud: 'flock'
};

// A PAINTING, FROM WHAT IS SAID OF IT. "words": { shape, and the rest }. "whose": what to call it
// if it is refused.
function described(words, whose = 'A described painting') {
  if (!words || typeof words !== 'object' || typeof words.shape !== 'string')
    throw new Error(whose + ' must say its shape: one of ' + Object.keys(SHAPES).join(', '));
  const rawShape = words.shape.trim().toLowerCase();
  const shape = SHAPES[SHAPE_ALIASES[rawShape] ?? rawShape] ?? SHAPES[words.shape];
  if (!shape)
    throw new Error(
      whose +
        ' says a shape nobody has described: ' +
        words.shape +
        ' (there are: ' +
        Object.keys(SHAPES).join(', ') +
        ')'
    );
  const key = JSON.stringify(words);
  if (made.has(key)) return made.get(key);
  const count = said(words, 'dots', 6000),
    palette = said(words, 'colours', shape.paint),
    cover = said(words, 'cover', shape.cover ?? 0.15);
  if (!(Number.isInteger(count) && count > 0))
    throw new Error(whose + ' must say its dots as a whole number, more than none');
  if (
    !(
      Array.isArray(palette) &&
      palette.length &&
      palette.every(colour => /^#[0-9a-f]{6}$/i.test(colour))
    )
  )
    throw new Error(whose + ' must say its colours as a list, each like #1c5d87');
  if (!(cover > 0 && cover <= 1))
    throw new Error(whose + ' must say its cover from 0 to 1, more than none');
  const parts = shape.parts || null,
    painting = {
      ...{
        picture: 'described: ' + words.shape,
        width: CANVAS,
        height: CANVAS,
        painted: cover,
        palette
      },
      ...{ x: [], y: [], z: [], c: [], a: [] },
      ...(parts ? { parts, p: [] } : {})
    },
    half = CANVAS / 2,
    dot = (across, down, deep, colour, part, lie) => {
      painting.x.push(Math.round(half + across * half));
      painting.y.push(Math.round(half + down * half));
      painting.z.push(Math.round(deep * half));
      painting.c.push(
        Math.max(0, Math.min(palette.length - 1, Math.floor(colour * palette.length)))
      );
      // (the way the brush went: from 0 to 179 degrees, a line and not an arrow; 255, flat paint)
      painting.a.push(
        lie === undefined ? 255 : Math.round(((((lie * 180) / Math.PI) % 180) + 180) % 180) % 180
      );
      if (parts) {
        const which = parts.indexOf(part);
        if (which < 0)
          throw new Error(
            'The shape ' + words.shape + ' set down a dot of a part it does not have: ' + part
          );
        painting.p.push(which);
      }
    },
    one = shape.make(words, sourceOf(seedOf(String(said(words, 'seed', words.shape)))), dot);
  for (let n = 0; n < count; n++) one();
  made.set(key, painting);
  return painting;
}

export { SHAPES, CANVAS, described };
