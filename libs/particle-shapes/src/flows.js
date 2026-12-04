/* ============================================================
   FLOWS: EACH DOT'S OWN MOTION IN SPACE

   THE FORK'S SECOND ADDITION, AND IT GOES PAST THE ENGINE IT WAS FORKED FROM. Craig, 28 November: "we can also add
   different styles / capabilities to the engine - no need to stick with the rules per se ... I hope you are going
   beyond the bounds of our current engine. The current engine is just a starting point."

   The engine moved a thing two ways: WHOLE (a spin, a swing, an effect: its frame's, standing.js) and ON ITS CANVAS
   (a stroke, a run, an arrow: across and down, shape-at.js). Neither lets the middle of a galaxy go round faster
   than its rim, dots run along a knot that crosses itself in depth, or a flock fold. A FLOW IS THE THIRD WAY: once
   a dot has its place inside its thing, in space, a flow moves THAT place, by a formula of the place, the moment,
   and the dot's own chance. Nothing is remembered: any moment may be asked, in any order, as everywhere else.

   A form says its flows as a list (said.js: "flows"); each is said whole, and they are done in the order said, each
   on what the one before it left. LENGTHS ARE SHARES OF THE THING'S OWN WIDTH, from its middle, as everywhere.

     orbit    each dot goes round a line through the middle, and how fast depends on where it is:
                duration   the seconds a round takes at the rim (half a width out)
                inner      how many times faster at the very middle (1: all alike, as a spin is). A galaxy.
                foot       how many times faster at the low end of the line than at the high. A whirlwind.
                axis       the line (its own upright, if not said); reverse: true, the other way
     torus    each dot goes round a ring, and round the ring's own cord, both at once:
                duration   the seconds one whole pass takes
                ring       how far out the ring is; winds, loops: how many times round each in one pass (1, 1).
                           Said as a torus knot is said, its dots run along the knot. Loops alone: a smoke ring.
                axis       the line the ring lies about (the way into its painting, "depth", if not said)
     wander   each dot drifts about its place, and dots near one another drift together, so the thing folds:
                far        how far; duration: the seconds of one drift; grain: how many folds across the thing (1)
                loose      from 0 to 1: how much of each dot's drift is its own, and not its neighbours' (0)
     wave     a wave runs through it: far; duration; waves: how many across the thing (1);
                moves      the way a dot is moved by it ("upright" if not said); along: the way the wave runs
                           ("across", "upright" or "depth"; "across" if not said)
     twist    it is wrung about a line, to and fro: angle (the most); duration; waves: how many along it (1); axis
     pulse    it swells and sinks, from the middle out: far (a share of where each dot is); duration; waves (1)
     swell    IT IS WATER WITH WAVES ON IT. Craig, 29 November: "I just want something to feel more natural ...
              all motions actually." Water under a wave does not go along with the wave: each drop goes ROUND, in a
              ring, forward on the crest and back in the trough, and is where it was when the wave has passed. (It
              is the answer of the sum for deep water, written out: Gerstner's.) Three trains at once (page.js,
              SEA), and THE SLOWER A TRAIN COMES THE LONGER ITS WAVES, by the square: as on deep water. So the
              trains run through one another, and the water is never twice the same.
                far        how high the water rises at the most, above where it was painted
                duration   the seconds the chief train takes to pass; waves: how many of it across the thing (1;
                           less than 0, and they run the other way)
              What rides it (a swing that "rides": standing.js) is lifted and rocked by these same trains.

   ONE RULE, SAID TWICE, SIDE BY SIDE. The processor's sum ("flown") and the graphics card's ("FLOWN", the same sum
   in the card's own words) are both in this file, one under the other, so that whoever changes one sees the other.
   shape-at.js does the first for a shape that stays; card-scene.js the second.

   It takes from: page.js.
   ============================================================ */
import { TAU, SEA, SEA_HIGHEST } from './page.js';

// How many flows one form may have: the card is given room for so many.
const FLOWS = 3;
// The kinds, each by the number the card knows it by (0: none).
const KIND_NUMBER = {
  orbit: 1,
  torus: 2,
  wander: 3,
  wave: 4,
  twist: 5,
  pulse: 6,
  swell: 7,
  curl: 8
};
// WHAT EACH KIND SAYS, with what a word is if it is not said (null: it must be said). In the order
// its four numbers are kept ("by"); a kind's rate is kept as rounds a second, from the "duration"
// it says.
const KINDS = {
  orbit: { duration: null, inner: 1, foot: 1 },
  torus: { duration: null, ring: null, winds: 1, loops: 1 },
  wander: { far: null, duration: null, grain: 1, loose: 0 },
  wave: { far: null, duration: null, waves: 1 },
  twist: { angle: null, duration: null, waves: 1 },
  pulse: { far: null, duration: null, waves: 1 },
  swell: { far: null, duration: null, waves: 1 },
  curl: { far: null, duration: null, grain: 1, gust: 0 }
};
// The line a kind turns about, or moves along, if it says none.
const OWN_WAY = {
    orbit: [0, 1, 0],
    torus: [0, 0, 1],
    wander: [0, 1, 0],
    wave: [0, 1, 0],
    twist: [0, 1, 0],
    pulse: [0, 1, 0],
    swell: [0, 1, 0],
    curl: [1, 0, 0]
  },
  ALONG = { across: 0, upright: 1, depth: 2 };

// A FLOW AS IT IS KEPT, from a flow as it is said (looked over): { kind (its number), axis, by
// (four numbers) }. "wayOf": a line, from its name or three numbers (standing.js; handed in, so
// that this file takes nothing of how a thing stands). "whose": what to call it where it is
// refused.
function flowKept(said, wayOf, whose) {
  const { kind, axis, reverse, moves, along, ...numbers } = said,
    words = KINDS[kind];
  if (!words)
    throw new Error(
      'A flow of ' + whose + ' must say its kind: one of ' + Object.keys(KINDS).join(', ')
    );
  const of = 'The ' + kind + ' of ' + whose;
  for (const word in numbers) if (!(word in words)) throw new Error(of + ' says no ' + word);
  const told = Object.fromEntries(
    Object.entries(words).map(([word, otherwise]) => {
      const number = numbers[word] ?? otherwise;
      if (!Number.isFinite(number)) throw new Error(of + ' must say its ' + word + ': a number');
      return [word, number];
    })
  );
  if (!(told.duration > 0))
    throw new Error(of + ' must say its duration in seconds, more than none');
  if ((moves !== undefined || along !== undefined) && kind !== 'wave')
    throw new Error(of + ' says no moves and no along: a wave does');
  if (along !== undefined && !(along in ALONG))
    throw new Error(of + ' runs along one of: ' + Object.keys(ALONG).join(', '));
  if (reverse !== undefined && kind !== 'orbit' && kind !== 'torus')
    throw new Error(of + ' says no reverse');
  const rate = (reverse ? -1 : 1) / told.duration,
    line = kind === 'wave' ? moves : axis;
  if (kind === 'wave' && axis !== undefined)
    throw new Error(of + ' says the way it moves a dot as "moves"');
  return {
    kind: KIND_NUMBER[kind],
    axis: line === undefined ? OWN_WAY[kind] : wayOf(line, of),
    by: {
      orbit: () => [rate, told.inner, told.foot, 0],
      torus: () => [rate, told.ring, told.winds, told.loops],
      wander: () => [told.far, rate, told.grain, told.loose],
      wave: () => [told.far, rate, told.waves, ALONG[along ?? 'across']],
      twist: () => [told.angle, rate, told.waves, 0],
      pulse: () => [told.far, rate, told.waves, 0],
      swell: () => [told.far, rate, told.waves, 0],
      curl: () => [told.far, rate, told.grain, told.gust]
    }[kind]()
  };
}

// (a place turned so far about a line through the middle, written over itself)
function turnAbout(p, a, angle) {
  const c = Math.cos(angle),
    s = Math.sin(angle),
    along = (a[0] * p[0] + a[1] * p[1] + a[2] * p[2]) * (1 - c),
    x = p[0] * c + (a[1] * p[2] - a[2] * p[1]) * s + a[0] * along,
    y = p[1] * c + (a[2] * p[0] - a[0] * p[2]) * s + a[1] * along,
    z = p[2] * c + (a[0] * p[1] - a[1] * p[0]) * s + a[2] * along;
  p[0] = x;
  p[1] = y;
  p[2] = z;
}
const within = v => Math.max(0, Math.min(1, v));

// WHERE A DOT IS, ONCE ITS FLOWS HAVE MOVED IT. "flows": as kept. "p": its place inside its thing
// (across, down, deep), written over. "unit": how wide the thing is in the measure "p" is in (its
// flows are worked out with its width as 1). "t": the moment, in seconds. "own": the dot's own
// chance, from 0 to 1. "held": now, where "t" is a moment before it (a dot asked where it was,
// for its stroke): WATER CARRIES WHAT IS ON IT, and is not the paint's own going. Craig, 29
// November, of the waves as they first swelled: "Lines are changing direction depending on the
// wave's motion ... they change from horizontal to vertical." A stroke was drawn from where its
// dot had been, and its dot had been going round: so every stroke lay along its ring. A swell is
// worked out at "held", as a swing is: the stroke is the paint's own run, lying along its wave,
// and the water lifts all of it.
function flown(flows, p, unit, t, own, held = t) {
  p[0] /= unit;
  p[1] /= unit;
  p[2] /= unit;
  for (const { kind, axis: a, by } of flows) {
    const h = a[0] * p[0] + a[1] * p[1] + a[2] * p[2];
    if (kind === 1) {
      const out = Math.min(1, Math.hypot(p[0] - h * a[0], p[1] - h * a[1], p[2] - h * a[2]) / 0.5),
        rate =
          by[0] * (1 + (by[1] - 1) * (1 - out) * (1 - out)) * (1 + (by[2] - 1) * within(h + 0.5));
      turnAbout(p, a, TAU * t * rate);
    } else if (kind === 2) {
      const e = [p[0] - h * a[0], p[1] - h * a[1], p[2] - h * a[2]],
        far = Math.hypot(e[0], e[1], e[2]);
      if (far > 1e-6) {
        const pass = TAU * t * by[0],
          c = Math.cos(by[3] * pass),
          s = Math.sin(by[3] * pass),
          u = far - by[1],
          out = by[1] + u * c - h * s,
          up = u * s + h * c;
        e[0] /= far;
        e[1] /= far;
        e[2] /= far;
        turnAbout(e, a, by[2] * pass);
        p[0] = e[0] * out + a[0] * up;
        p[1] = e[1] * out + a[1] * up;
        p[2] = e[2] * out + a[2] * up;
      }
    } else if (kind === 3) {
      const s = TAU * (t * by[1] + own * by[3]),
        g = by[2] * TAU,
        x = p[0] * g,
        y = p[1] * g,
        z = p[2] * g,
        far = by[0] * 0.5;
      p[0] += far * (Math.sin(y * 1.3 + s) + Math.sin(z * 2.1 - s * 0.7));
      p[1] += far * (Math.sin(z * 1.1 + s * 0.8) + Math.sin(x * 1.9 + s));
      p[2] += far * (Math.sin(x * 1.5 - s) + Math.sin(y * 2.7 + s * 0.6));
    } else if (kind === 4) {
      const far = by[0] * Math.sin(TAU * (t * by[1] - p[by[3]] * by[2]));
      p[0] += a[0] * far;
      p[1] += a[1] * far;
      p[2] += a[2] * far;
    } else if (kind === 5) turnAbout(p, a, by[0] * Math.sin(TAU * (t * by[1] - h * by[2])));
    else if (kind === 6) {
      const swell = 1 + by[0] * Math.sin(TAU * (t * by[1] - Math.hypot(p[0], p[1], p[2]) * by[2]));
      p[0] *= swell;
      p[1] *= swell;
      p[2] *= swell;
    } else if (kind === 7) {
      // (each train carries the drop round its own ring: forward on its crest. Up the page is
      // less.)
      const [across, way] = [p[0], by[2] < 0 ? -1 : 1];
      for (const wave of SEA) {
        const long = wave.quick * wave.quick * by[2],
          at = long * across - wave.quick * held * by[1] - wave.begins,
          round = TAU * (at - Math.floor(at)),
          ring = (by[0] * wave.high) / SEA_HIGHEST;
        p[0] -= way * ring * Math.sin(round);
        p[1] -= ring * Math.cos(round);
      }
    } else if (kind === 8) {
      // Divergence-free two-octave curl eddies + sweeping directional breeze gust.
      const ph = TAU * (t * by[1] + own * 0.12),
        g = by[2] * TAU,
        x = p[0] * g,
        y = p[1] * g,
        a1 = x + 0.7 * y - ph,
        a2 = 1.7 * x - 1.3 * y + ph * 0.7,
        cx = 0.7 * Math.cos(a1) + 0.715 * Math.sin(a2),
        cy = -Math.cos(a1) + 0.935 * Math.sin(a2),
        cz = 0.35 * Math.sin(x - y + ph * 0.8),
        gust = by[3] * (0.45 + 0.55 * Math.sin(x * 0.65 - ph * 0.85)),
        f = by[0] * 0.45;
      p[0] += f * cx + by[0] * gust * a[0];
      p[1] += f * cy + by[0] * gust * a[1];
      p[2] += f * cz + by[0] * gust * a[2];
    }
  }
  p[0] *= unit;
  p[1] *= unit;
  p[2] *= unit;
  return p;
}

// (a number, as the card reads one: never without its point)
const number = value => (Number.isInteger(value) ? value + '.0' : String(value));
// THE SAME SUM, IN THE CARD'S WORDS. flowKind, flowAxis, flowBy: each flow as kept (kind 0: none).
// flowUnit: how wide the thing is in the measure a place is in. (TAU is the card's own: sheets.js,
// HEAD.)
const FLOWN = `
  uniform int flowKind[${FLOWS}];
  uniform vec3 flowAxis[${FLOWS}];
  uniform vec4 flowBy[${FLOWS}];
  uniform float flowUnit;
  vec3 turnAbout(vec3 p, vec3 a, float angle) {
    float c = cos(angle), s = sin(angle);
    return p * c + cross(a, p) * s + a * dot(a, p) * (1.0 - c);
  }
  vec3 flown(vec3 place, float t, float own, float held) {
    vec3 p = place / flowUnit;
    for (int n = 0; n < ${FLOWS}; n++) {
      int kind = flowKind[n];
      if (kind == 0) continue;
      vec3 a = flowAxis[n];
      vec4 by = flowBy[n];
      float h = dot(a, p);
      if (kind == 1) {
        float out_ = min(1.0, length(p - h * a) / 0.5);
        float rate = by.x * (1.0 + (by.y - 1.0) * (1.0 - out_) * (1.0 - out_)) *
          (1.0 + (by.z - 1.0) * clamp(h + 0.5, 0.0, 1.0));
        p = turnAbout(p, a, TAU * t * rate);
      } else if (kind == 2) {
        vec3 e = p - h * a;
        float far = length(e);
        if (far > 1e-6) {
          float pass = TAU * t * by.x, c = cos(by.w * pass), s = sin(by.w * pass), u = far - by.y;
          p = turnAbout(e / far, a, by.z * pass) * (by.y + u * c - h * s) + a * (u * s + h * c);
        }
      } else if (kind == 3) {
        float s = TAU * (t * by.y + own * by.w);
        vec3 q = p * by.z * TAU;
        p += by.x * 0.5 * vec3(
          sin(q.y * 1.3 + s) + sin(q.z * 2.1 - s * 0.7),
          sin(q.z * 1.1 + s * 0.8) + sin(q.x * 1.9 + s),
          sin(q.x * 1.5 - s) + sin(q.y * 2.7 + s * 0.6));
      } else if (kind == 4) {
        float along = by.w < 0.5 ? p.x : by.w < 1.5 ? p.y : p.z;
        p += a * by.x * sin(TAU * (t * by.y - along * by.z));
      } else if (kind == 5) {
        p = turnAbout(p, a, by.x * sin(TAU * (t * by.y - h * by.z)));
      } else if (kind == 6) {
        p *= 1.0 + by.x * sin(TAU * (t * by.y - length(p) * by.z));
      } else if (kind == 7) {
        float across = p.x, way = by.z < 0.0 ? -1.0 : 1.0;${SEA.map(
          wave => `
        {
          float round_ = TAU * fract(${number(wave.quick * wave.quick)} * by.z * across -
            ${number(wave.quick)} * held * by.y - ${number(wave.begins)});
          float ring = by.x * ${number(wave.high / SEA_HIGHEST)};
          p.x -= way * ring * sin(round_);
          p.y -= ring * cos(round_);
        }`
        ).join('')}
      } else if (kind == 8) {
        float ph = TAU * (t * by.y + own * 0.12), g = by.z * TAU;
        float x = p.x * g, y = p.y * g;
        float a1 = x + 0.7 * y - ph, a2 = 1.7 * x - 1.3 * y + ph * 0.7;
        vec3 ed = vec3(
          0.7 * cos(a1) + 0.715 * sin(a2),
          -cos(a1) + 0.935 * sin(a2),
          0.35 * sin(x - y + ph * 0.8));
        float gust = by.w * (0.45 + 0.55 * sin(x * 0.65 - ph * 0.85));
        p += by.x * (0.45 * ed + gust * a);
      }
    }
    return p * flowUnit;
  }`;
// WHAT THE CARD IS TOLD OF A FORM'S FLOWS: its kinds, lines and numbers, each as one row of
// numbers.
function flowsTold(flows) {
  const kinds = new Int32Array(FLOWS),
    axes = new Float32Array(FLOWS * 3),
    bys = new Float32Array(FLOWS * 4);
  (flows || []).forEach(({ kind, axis, by }, n) => {
    kinds[n] = kind;
    axes.set(axis, n * 3);
    bys.set(by, n * 4);
  });
  return { kinds, axes, bys };
}

export { FLOWS, KINDS, flowKept, flown, FLOWN, flowsTold };
