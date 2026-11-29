/* ============================================================
   A SCENE, WORKED OUT ON THE GRAPHICS CARD

   The pass for what is held: where each dot of a scene is at a tick. Every sum here is one of the engine's own,
   said again for the card: what an entity paints (painted.js, shape-at.js), a place's rounds on a line and how
   much of a line there is along its way (held-at.js), and how much of a dot is here (picture.js). The processor's
   is the one that is right, and a page holds this against it, dot for dot
   (checks/card-scene-test.html).

   What it works out from, a picture says itself ("made": dots.js).
   ============================================================ */
import { ACROSS, HEAD, REACH, fine } from './sheets.js';
import { MIXED, chanceOf, ownOf } from './chance.js';
import { listed } from './made.js';
import { ticksIn } from './clock.js';
import { ARC, standsOf } from './held-at.js';
import { standsAt } from './standing.js';
import { STEPS } from './drawn-line.js';
import { STRETCHES, THINNEST, BRUSH, DRIFT, acrossOf, downOf, lieOf, ownTurnOf } from './shape-at.js';
import { deepOf, thickOf, colourOf, JOINTS, bonesAt } from './shape-at.js';
import { FLOWN, flowsTold } from './flows.js';

// (how far a clock has run, with its whole turns taken off: the card counts to seven digits, and
// would lose the fine part of a long time. This is for what turns round and comes back: a slide
// along the brush, a swing, a to and fro. For paint that runs along a line, see "runningFrom".)
const turnOf = turns => ((turns % 1) + 1) % 1;
// How often, in seconds, the processor says where each running place stands ("runningFrom").
const STANDS_EVERY = 64;
// How many swings one shape may have.
const SWINGS = 4;
// A LINE'S LENGTH ALONG ITS WAY is kept at so many places (held.js, "arcsOf": ARC is held-at.js's): one
// row of them for each path, so many numbers across a grid.
const ARCS_ACROSS = (ARC + 1) * 31;
// (how many times a search by halving may halve, among so many)
const halvings = many => Math.ceil(Math.log2(many)) + 1;
// A place's round is given again by chance among the dots its shape may show. The card works
// that chance out in whole numbers of 32 places of two, and so for no more dots than this.
// WITHIN A HAIR OF A WRAP, THE CARD MAY NAME A DOT BY EITHER ROUND. A place on a line holds one
// dot after another, and which one is decided by how far its paint has run: the processor counts
// that to sixteen digits, and the card to seven. So at a moment within a few ten-millionths of
// the end of a round, the card may already hold the next dot where the processor still holds the
// last. A dot is not here as its round ends and as the next begins: so what the two differ on is
// never seen. (Measured, a day in: checks/card-scene-test.html says how many.)
const MEMBERS_MOST = 65535;
// The shapes a body may be, each by the number the card knows it by (shape-at.js, BODIES).
const BODY_NUMBER = { flat: 0, hill: 1, disc: 2, ball: 3 };
// What is kept of each dot a running shape may show: three cells, so many across a grid.
const MEMBERS_ACROSS = 3 * 85;

// WHERE A PLACE ON AN ENTITY'S PLANE IS INSIDE IT (shape-at.js, "placedBy"); and what a dot worked
// out is, written into its cell.
const PLACED = `
  /* standsBy, standsAbout: WHERE ITS ENTITY STANDS AT THIS MOMENT, as one table and one place
     (standing.js, "standsAt": the processor's own sum, and the card is told the answer). A place
     inside the entity is at standsAbout + standsBy x (the place).
     body: which shape it is in depth (0 flat, 1 a hill, 2 a disc, 3 a ball); bodyBy: that
     shape's numbers (shape-at.js, BODIES). comes: how long a dot takes to come and to go. */
  uniform int first;
  uniform ivec2 sheet;
  uniform mat3 standsBy;
  uniform vec3 standsAbout;
  /* brush: how far back its stroke reaches, in ticks (held.js, "brushOf") */
  uniform float scale, strong, comes, brush, rate;
  uniform float size, wide, tall;
  uniform int body;
  uniform vec2 bodyBy;
  flat out uvec4 place_, look_, sight_;
  /* HOW LONG BEFORE NOW THIS PLACE OF ITS WAY IS, in seconds: by the dot's reach (sheets.js,
     REACH), at the row it is written at. */
  ${REACH}
  float ago() { return ticksAgo(first + DOT) / rate; }

  /* THE CARD'S OWN SINES, for a part that swings (card-change.js says why, "sines": a card's own
     sine may be coarse, and a wing is long: so far out, a coarse turn is a place the eye could
     tell from the processor's). The cosine and the sine of an angle, by their series. */
  vec2 sines(float angle) {
    float quarter = floor(angle / (TAU / 4.0) + 0.5);
    float r = angle - quarter * (TAU / 4.0), r2 = r * r;
    float s = r * (1.0 + r2 * (-1.0 / 6.0 + r2 * (1.0 / 120.0
      + r2 * (-1.0 / 5040.0 + r2 / 362880.0))));
    float c = 1.0 + r2 * (-0.5 + r2 * (1.0 / 24.0 + r2 * (-1.0 / 720.0 + r2 / 40320.0)));
    int which = int(mod(quarter, 4.0));
    return which == 0 ? vec2(c, s) : which == 1 ? vec2(-s, c)
      : which == 2 ? vec2(-c, -s) : vec2(s, -c);
  }

  /* "own": how deep the dot is of itself (shape-at.js, "deepOf") */
  vec3 placed(float x, float y, float own, float thickShare) {
    /* a ball: its painting wrapped round it (shape-at.js, BODIES) */
    if (body == 3) {
      float round_ = x / wide * TAU, up = y / tall * (TAU / 2.0), out_ = wide / 2.0 / size;
      float level = out_ * cos(up);
      return vec3(level * sin(round_), out_ * sin(up), -level * cos(round_));
    }
    float side = x / (wide / 2.0);
    float round_ = body == 1 ? bodyBy.x * max(0.0, 1.0 - side * side) : 0.0;
    float thick = body == 2 ? bodyBy.x * thickShare * exp(-(x * x + y * y) / bodyBy.y) : 0.0;
    return vec3(x / size, y / size, (own + thick - round_) / size);
  }
  /* how much of a dot is here: none as it begins and as it ends, all of it once it is "comes"
     away from both (picture.js). Never less than none: the card counts to seven digits, and
     within a hair of a wrap may be a hair past it. */
  float hereBy(float been, float left) {
    return comes > 0.0 ? clamp(min(been, left) / comes, 0.0, 1.0) : 1.0;
  }
  /* how long a dot that does not come and go has been: always (held-at.js, ALWAYS) */
  const float ALWAYS = uintBitsToFloat(0x7F800000u);
  /* "been": how long the dot has been this dot, in seconds; it is handed on in ticks */
  void written(bool held, vec3 inside, float name, vec3 colour, float here, float been) {
    /* its frame sets it down: its one standing at this moment (standing.js) */
    vec4 placed = vec4(standsAbout + standsBy * inside, name);
    /* the number it carries, from its round: never less than 0, which is for a row with no dot
       (picture.js, "namedBy") */
    placed.w = placed.w < 0.0 ? -2.0 * placed.w - 1.0 : 2.0 * placed.w;
    place_ = floatBitsToUint(held ? placed : vec4(0, 0, 0, -1));
    look_ = floatBitsToUint(held ? vec4(colour, scale) : vec4(0));
    sight_ = floatBitsToUint(held ? vec4(strong, here, brush, been * rate) : vec4(0));
    /* (its cell: its row's, and of that the place of its way) */
    int at = (first + DOT) * ofWay + PLACE;
    vec2 cell = vec2(at % sheet.x, at / sheet.x) + 0.5;
    gl_Position = vec4(cell / vec2(sheet) * 2.0 - 1.0, 0.0, 1.0);
    gl_PointSize = 1.0;
  }`;

// HOW MUCH OF A LINE THERE IS AT EACH PLACE ALONG IT, for one path (held-at.js: "lengthAt",
// "shareAt"): so that paint goes at an even speed however its line winds.
const ALONG = `
  uniform sampler2D arcs;
  float arcAt(int path, int k) {
    int at = path * ${ARC + 1} + k;
    return texelFetch(arcs, ivec2(at % ${ARCS_ACROSS}, at / ${ARCS_ACROSS}), 0).r;
  }
  float lengthAt(int path, float u) {
    float f = clamp(u, 0.0, 1.0) * ${ARC}.0;
    int k = min(${ARC - 1}, int(floor(f)));
    float a = arcAt(path, k);
    return a + (arcAt(path, k + 1) - a) * (f - float(k));
  }
  float shareAt(int path, float l) {
    int lo = 0, hi = ${ARC};
    for (int pass = 0; pass < ${halvings(ARC)}; pass++) {
      if (hi - lo <= 1) break;
      int mid = (lo + hi) / 2;
      if (arcAt(path, mid) <= l) lo = mid; else hi = mid;
    }
    float a = arcAt(path, lo), span = arcAt(path, lo + 1) - a;
    return (float(lo) + (span > 0.0 ? (l - a) / span : 0.0)) / ${ARC}.0;
  }`;

// THE SUM FOR A SHAPE THAT STAYS: shape-at.js, "stays". It may slide along the brush
// and swing; and each dot may run a short arrow of its own.
const STAYS = `${HEAD}
  /* painted: where it was painted, on its entity's plane, with its own small nudge.
     lay: the way the brush lay (cosine, sine); whether it lay any way; its share of a turn.
     more: which swing carries it (-1: none); its nudge in depth; its share of a bulge.
     began: how far along its run it began.
     since: where it stood in its running a little while ago: which round, and how far into it. */
  in vec2 painted;
  in vec4 lay;
  in vec3 more;
  in vec3 colour;
  in float began;
  in vec2 since;
  /* runs: whether each dot runs a short arrow. went: how far its paint has run since then.
     each: how fast. by: which way its arrow goes, and how far.
     slides: how far a dot slides along the brush; slideTurn: how far that clock has run.
     swing: about where (across, down), how far, how far its clock has run. */
  uniform bool runs;
  uniform float went, each;
  uniform vec2 by;
  uniform float slides, slideTurn;
  uniform vec4 swing[${SWINGS}];
  /* THE FORK: A PART WITH BONES (shape-at.js, "BONES"; this is "bent", in the card's words). For
     each swing: the line its joints turn about, and how many joints (none: it is a stiff plate).
     For each joint: where it was painted and the way the limb comes to it; how long its bend is;
     and where it is now, and how far turned. */
  uniform vec4 boneAxis[${SWINGS}];
  uniform vec4 boneRest[${SWINGS * JOINTS}];
  uniform vec4 boneNow[${SWINGS * JOINTS}];
  uniform float boneSoft[${SWINGS * JOINTS}];
  /* lag: how much later, the farther out; and the power of its beat (standing.js, "beatAt") */
  uniform vec2 lag[${SWINGS}];
  /* (THE FORK) flowNow: the moment, in seconds: its flows are a sum of that (flows.js) */
  uniform float flowNow;
  /* (THE FORK) solid: more than a half, and the half of it that is turned away is not seen */
  uniform float solid;
  ${PLACED}
  ${ALONG}
  ${FLOWN}

  void main() {
    float u = began, name = 0.0, here = 1.0, been = ALWAYS;
    /* (THE DOT IS THE ONE ITS PLACE HOLDS NOW. Where it was "before" ago is its own motion so
       much earlier: less far into its round, and never before its beginning. All that carries
       it is as now.) */
    float before = ago();
    bool held = true;
    if (runs) {
      float all = arcAt(DOT, ${ARC});
      held = all > 0.0;
      /* (where it stood a little while ago, and how far its paint has run since) */
      float l = since.y + went, rounds = floor(l / all);
      name = since.x + rounds;
      float within = l - rounds * all;
      u = shareAt(DOT, max(0.0, within - each * before));
      if (each > 0.0) {
        here = hereBy(within / each, (all - within) / each);
        been = within / each;
      }
    }
    float x = painted.x, y = painted.y;
    if (runs) {
      /* (its run goes through where it was painted: shape-at.js, "stays") */
      x += by.x * (u - began);
      y += by.y * (u - began);
    }
    if (slides > 0.0 && lay.z > 0.5) {
      float turn = slides * sin(TAU * (slideTurn - ${fine(BRUSH.turns)} * before + x * ${fine(BRUSH.across)} +
        y * ${fine(BRUSH.down)} + lay.w));
      x += lay.x * turn;
      y += lay.y * turn;
    }
    int which = int(more.x);
    float deep = 0.0;
    if (which >= 0 && boneAxis[which].w > 0.5) {
      vec3 a = boneAxis[which].xyz, p = vec3(x, y, 0.0);
      int joints = int(boneAxis[which].w);
      for (int k = 0; k < ${JOINTS}; k++) {
        if (k >= joints) break;
        vec4 rest = boneRest[which * ${JOINTS} + k], now_ = boneNow[which * ${JOINTS} + k];
        float past = dot(vec2(x, y) - rest.xy, rest.zw) / boneSoft[which * ${JOINTS} + k];
        float t = k == 0 ? 1.0 : clamp(past + 0.5, 0.0, 1.0);
        vec2 turned = sines(t * t * (3.0 - 2.0 * t) * now_.w);
        vec3 e = p - now_.xyz;
        p = now_.xyz + e * turned.x + cross(a, e) * turned.y + a * dot(a, e) * (1.0 - turned.x);
      }
      x = p.x;
      y = p.y;
      deep = p.z;
    } else if (which >= 0) {
      vec4 s = swing[which];
      float dx = x - s.x, dy = y - s.y;
      float late = lag[which].x * length(vec2(dx, dy));
      float beat = TAU * (s.w - late);
      float angle = s.z * sines(beat + lag[which].y * sines(beat).y).y;
      float c = sines(angle).x, n = sines(angle).y;
      x = s.x + dx * c - dy * n;
      y = s.y + dx * n + dy * c;
    }
    /* (THE FORK: its flows move its place, in space; lay.w is its own share of a turn along the
       brush, and so its own chance) */
    vec3 inside = flown(placed(x, y, more.y, more.z) + vec3(0.0, 0.0, deep / size),
      flowNow - before, lay.w / ${fine(BRUSH.own)}, flowNow);
    /* (how far behind its own middle it is, as its frame sets it down: in shares of its width) */
    float behind = (standsBy * inside).z / (length(standsBy[0]) * flowUnit);
    if (solid > 0.5) here *= 1.0 - smoothstep(-0.03, 0.05, behind);
    written(held, inside, name, colour, here, been);
  }`;

// THE SUM FOR A SHAPE WHOSE PAINT RUNS ALONG A DRAWN LINE: shape-at.js, "alongBy";
// and its rounds, held-at.js: a place holds one dot after another, each beginning at a painted place
// taken by chance.
const RUNS = `${HEAD}
  /* began: how far along its line it began; which dot of the shape it was; its own chance; how
     long its run is. */
  in vec4 began;
  /* since: where it stood in its running a little while ago: which round, and how far into it */
  in vec2 since;
  in vec3 colour;
  /* how: 0, in rounds, each dot given again by chance; 1, round the line, and round again; 2, to
     and fro. went: how far its paint has run. each: how fast. seed: the shape's own number.
     run: how long a run is, as a share of its line. many: how many dots it may show.
     fro: how far to and fro it goes; froTurn: how far that clock has run; froPace: how fast
     it runs. vary: how much each dot drifts. long_: how long its line
     is, at its entity's own size. */
  uniform int how;
  uniform float went, each, run, fro, froTurn, froPace, vary, long_, lineLength;
  uniform uint seed;
  uniform int many;
  uniform sampler2D members, line, far, widths;
  /* (THE FORK) its flows, and the moment they are a sum of: as a shape that stays has them */
  uniform float flowNow;
  ${FLOWN}
  ${PLACED}
  ${ALONG}

  vec4 member(int n, int part) {
    int at = n * 3 + part;
    return texelFetch(members, ivec2(at % ${MEMBERS_ACROSS}, at / ${MEMBERS_ACROSS}), 0);
  }
  /* chance.js, "sourceOf": the first number of the run a number sets off; and of so many, which
     one that is (held-at.js and painted.js, "again"). In whole numbers, so that it is the very same. */
  int again(int place, int round_) {
    uint s = ((seed ^ uint(place + 1)) * ${MIXED.place}u) ^ (uint(round_) * ${MIXED.round}u);
    s += ${MIXED.step}u;
    uint t = (s ^ (s >> 15)) * (1u | s);
    t = (t + (t ^ (t >> 7)) * (61u | t)) ^ t;
    t ^= t >> 14;
    uint all = uint(many);
    return int(((t >> 16) * all + (((t & 0xffffu) * all) >> 16)) >> 16);
  }
  float fold(float u) {
    u = mod(u, 2.0);
    return u > 1.0 ? 2.0 - u : u;
  }
  /* drawn-line.js, "where": the place on the line so far along it, and which way is to one side */
  vec4 where(float u) {
    float want = clamp(u, 0.0, 1.0) * lineLength;
    int i = 1, top = ${STEPS};
    for (int pass = 0; pass < ${halvings(STEPS)}; pass++) {
      if (i >= top) break;
      int mid = (i + top) / 2;
      if (texelFetch(far, ivec2(mid, 0), 0).r < want) i = mid + 1; else top = mid;
    }
    float a = texelFetch(far, ivec2(i - 1, 0), 0).r, b = texelFetch(far, ivec2(i, 0), 0).r;
    float f = (want - a) / (b - a != 0.0 ? b - a : 1.0);
    vec4 from = texelFetch(line, ivec2(i - 1, 0), 0), to = texelFetch(line, ivec2(i, 0), 0);
    vec2 side = from.zw + (to.zw - from.zw) * f;
    float d = length(side);
    return vec4(from.xy + (to.xy - from.xy) * f, side / (d != 0.0 ? d : 1.0));
  }
  /* shape-at.js, "widthAt": how wide the stream is, so far along its line */
  float wideAt(float u) {
    float f = clamp(u * ${STRETCHES}.0 - 0.5, 0.0, ${STRETCHES - 1}.0);
    int n = int(floor(f)), m = min(${STRETCHES - 1}, n + 1);
    float a = texelFetch(widths, ivec2(n, 0), 0).r, b = texelFetch(widths, ivec2(m, 0), 0).r;
    return max(${fine(THINNEST)}, a + (b - a) * (f - float(n)));
  }

  void main() {
    int n = int(began.y);
    float u = began.x, name = 0.0, here = 1.0, been = ALWAYS;
    vec3 shown = colour;
    float before = ago();
    bool held = true;
    if (how == 2) u = fold(began.x + fro * sin(TAU * (froTurn - froPace * before)));
    else if (how == 1) {
      float all = arcAt(n, ${ARC});
      held = all > 0.0;
      float l = since.y + went, rounds = floor(l / all);
      name = since.x + rounds;
      float within = l - rounds * all;
      u = shareAt(n, max(0.0, within - each * before));
      if (each > 0.0) {
        here = hereBy(within / each, (all - within) / each);
        been = within / each;
      }
    } else {
      float whole = began.w;
      held = whole > 0.0;
      float r = (since.y + went) / whole, rounds = floor(r);
      name = since.x + rounds;
      float within = (r - rounds) * whole, from = began.x;
      if (name != 0.0) {
        n = again(DOT, int(name));
        from = max(0.0, member(n, 0).x - run / 2.0);
        shown = member(n, 1).rgb;
      }
      float all = arcAt(n, ${ARC}), start = lengthAt(n, from), l = start + within;
      /* (it has come to the end of its line before the end of its run: its round is over) */
      if (l >= all) held = false;
      u = shareAt(n, start + max(0.0, within - each * before));
      if (each > 0.0) {
        here = hereBy(within / each, min(whole - within, all - l) / each);
        been = within / each;
      }
    }
    vec4 its = member(n, 0), more = member(n, 1), most = member(n, 2);
    float drift = vary > 0.0
      ? vary * ${fine(DRIFT.far)} *
        sin(TAU * ((u * long_) / (${fine(DRIFT.least)} + ${fine(DRIFT.more)} * its.z) + its.w))
      : 0.0;
    vec4 on = where(u);
    float beside = (its.y + drift) * wideAt(u);
    vec2 at = (on.xy + on.zw * beside) * wide;
    vec3 inside = flown(placed(at.x, at.y, more.a, most.x), flowNow - before, its.z, flowNow);
    written(held, inside, name, shown, here, been);
  }`;
// A SCENE ON A CARD. "kit": what a pass is made with (sheets.js). It gives scene(picture): a
// scene on the card, from a picture of the engine (picture.js). That says which rows it works out
// ("rows": each a first row and how many), and fill(tick) gives its sheet at that tick.
function sceneOn(kit) {
  const { gl, sumOf, writing, gridOf, gridFor, rowsOf, reading, asked, letGo } = kit,
    stays = sumOf(STAYS),
    runs = sumOf(RUNS),
    // (for a shape whose paint does not run: its sum reads no lengths, and is given this)
    noArcs = gridOf([0], ARCS_ACROSS, 1),
    // (and for a sum asked only where its dots are now: it reads nobody's reach, and is given this)
    noReach = gridFor(1, 1).grid,
    // WHAT A SUM READS OF A WAY IT IS ASKED FOR ("way": at how many places, how long a stroke is,
    // and whose reach: card-strokes.js. None: only where its dots are now).
    wayRead = way => [
      ['reaches', way ? way.reaches : noReach],
      ['asks', way && way.asks ? way.asks : noArcs]
    ];

  // (a holding's shape, as the makers below read it: which it is, what it is made of, and how
  // its paint runs)
  const shapeOf = holding => ({ id: holding.shapeId, made: holding.made, arrow: holding.arrow });
  // What every sum is told of where an entity's plane is, and of its frame (the sums' "placed").
  const STANDS = { by: new Float64Array(9), about: [0, 0, 0] };
  function placing(sum, sheet, holding, first, comes, moment, rate, motion, way) {
    const { at } = sum,
      { frame, strong } = holding,
      P = listed('placing', holding.made.placing, 'Where ' + holding.shapeId + ' is placed');
    gl.uniform1i(at('first'), first);
    gl.uniform2i(at('sheet'), sheet.across, sheet.down);
    gl.uniform1i(at('ofWay'), way ? way.places : 1);
    gl.uniform1f(at('tail'), way ? way.tail : 0);
    gl.uniform1i(at('mapped'), way && way.asks ? 1 : 0);
    // (where its entity stands at this moment: its one standing, which the processor's own sum
    // says: standing.js, "standsAt". So the card is told one table and one place, and need not
    // know there are turns, motions, or things that hold things. A table is told a column at a
    // time.)
    const { by, about } = standsAt(frame, moment, motion, STANDS);
    gl.uniformMatrix3fv(at('standsBy'), false, [0, 1, 2].flatMap(c => [by[c], by[c + 3], by[c + 6]]));
    gl.uniform3f(at('standsAbout'), ...about);
    gl.uniform1f(at('scale'), frame.scale);
    gl.uniform1f(at('strong'), strong);
    // (its brush, in whole ticks: a holding says it in seconds)
    gl.uniform1f(at('brush'), ticksIn(holding.brush || 0, rate));
    gl.uniform1f(at('comes'), comes);
    gl.uniform1f(at('rate'), rate);
    gl.uniform1f(at('size'), P.size);
    gl.uniform1f(at('wide'), P.wide);
    gl.uniform1f(at('tall'), P.tall);
    // (which shape its body is: one of the four a book may say, said.js)
    const shape = BODY_NUMBER[P.body.shape];
    gl.uniform1i(at('body'), shape);
    gl.uniform2f(
      at('bodyBy'),
      ...(shape === 1 ? [P.body.rise, 0] : shape === 2 ? [P.body.thick, P.body.across] : [0, 0])
    );
  }
  // HOW FAR PAINT HAS RUN IS COUNTED FROM A MOMENT NOT LONG BEFORE. The card counts to seven
  // digits: told how far paint has run since the first moment, it loses the fine part as hours
  // go by (measured: a day in, the wrong dot in a row). So every so many seconds the PROCESSOR
  // says where each running place stands (which round, and how far into it), by its own sum for
  // that, to sixteen digits (held-at.js, "standsOf"); and the card carries on from there. It is
  // worked out from the moment and from nothing else: the same moment, the same answer, in
  // whatever order moments are asked. It gives how long it is since that moment, in seconds.
  const runningFrom = (holding, rows, n) => {
    const stands = standsOf(holding),
      since = new Float32Array(n * 2),
      STOOD = [0, 0, 0];
    let told = NaN;
    return moment => {
      const from = Math.floor(moment / STANDS_EVERY) * STANDS_EVERY;
      if (from !== told) {
        told = from;
        for (let i = 0; i < n; i++) {
          const there = stands(i, from, STOOD);
          since[i * 2] = there ? STOOD[0] : 0;
          since[i * 2 + 1] = there ? STOOD[1] : 0;
        }
        rows.told('since', since);
      }
      return moment - from;
    };
  };
  // How much of its line there is along each of some paths, as a grid (held.js, "arcsOf").
  const arcsOf = (holding, spots) => {
    const all = new Float32Array(spots.length * (ARC + 1));
    // (a path that no place runs, and that no round may take, was not measured: its row is
    // left as nothing, and is never read)
    spots.forEach((spot, k) => {
      const arc = holding.arcs.get(spot[1]);
      if (arc) all.set(arc, k * (ARC + 1));
    });
    return gridOf(all, ARCS_ACROSS, 1);
  };

  // ONE SHAPE THAT STAYS, as the card is given it: each place's own numbers, once.
  function staying(holding, first, bookColours) {
    const { spots, colour } = holding,
      shape = shapeOf(holding),
      made = listed('stays', shape.made, shape.id),
      n = spots.length,
      painted = new Float32Array(n * 2),
      lay = new Float32Array(n * 4),
      more = new Float32Array(n * 3),
      colours = new Float32Array(n * 3),
      began = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const spot = spots[i],
        dot = made.dots[spot[1]],
        lie = lieOf(made, dot);
      painted[i * 2] = acrossOf(made, dot) + spot[2];
      painted[i * 2 + 1] = downOf(made, dot) + spot[3];
      lay[i * 4] = lie === lie ? Math.cos(lie) : 0;
      lay[i * 4 + 1] = lie === lie ? Math.sin(lie) : 0;
      lay[i * 4 + 2] = lie === lie ? 1 : 0;
      lay[i * 4 + 3] = ownTurnOf(dot);
      more[i * 3] = made.carries ? made.carries[spot[1]] : -1;
      more[i * 3 + 1] = deepOf(made, dot);
      more[i * 3 + 2] = thickOf(dot);
      colours.set(bookColours[colour[i]].rgb, i * 3);
      began[i] = spot[0];
    }
    if (made.swings.length > SWINGS)
      throw new Error('A shape has more swings than the card is given room for: ' + shape.id);
    const rows = rowsOf(stays, [
        ['painted', painted, 2],
        ['lay', lay, 4],
        ['more', more, 3],
        ['colour', colours, 3],
        ['began', began, 1],
        ['since', new Float32Array(n * 2), 2]
      ]),
      arcs = shape.arrow ? arcsOf(holding, spots) : noArcs,
      sinceStood = shape.arrow ? runningFrom(holding, rows, n) : null,
      flowed = flowsTold(made.flows);
    return {
      first,
      n,
      letGo: () => letGo(rows, arcs === noArcs ? null : arcs),
      fill(sheet, base, moment, comes, rate, motion, way) {
        const { at } = stays;
        gl.useProgram(stays.program);
        placing(stays, sheet, holding, base + first, comes, moment, rate, motion, way);
        reading(stays, [['arcs', arcs], ...wayRead(way)]);
        gl.uniform1i(at('runs'), shape.arrow ? 1 : 0);
        gl.uniform1f(at('went'), shape.arrow ? shape.arrow.speed * sinceStood(moment) : 0);
        gl.uniform1f(at('each'), shape.arrow ? Math.abs(shape.arrow.speed) : 0);
        gl.uniform2f(at('by'), made.runs ? made.runs.by[0] : 0, made.runs ? made.runs.by[1] : 0);
        gl.uniform1f(at('slides'), made.slides);
        gl.uniform1f(at('slideTurn'), turnOf(BRUSH.turns * moment));
        const swing = new Float32Array(SWINGS * 4),
          lag = new Float32Array(SWINGS * 2);
        made.swings.forEach((s, k) => {
          swing.set([s.aboutX, s.aboutY, s.angle, turnOf(s.pace * moment + s.phase)], k * 4);
          lag.set([s.lag, s.power || 0], k * 2);
        });
        gl.uniform4fv(at('swing[0]'), swing);
        gl.uniform2fv(at('lag[0]'), lag);
        // (THE FORK: the bones of each swing that has them, as they are at this moment)
        const axes = new Float32Array(SWINGS * 4),
          rests = new Float32Array(SWINGS * JOINTS * 4),
          nows = new Float32Array(SWINGS * JOINTS * 4),
          softs = new Float32Array(SWINGS * JOINTS).fill(1),
          now = new Float64Array(JOINTS * 4);
        made.swings.forEach((s, k) => {
          if (!s.chain) return;
          axes.set([...s.chain.axis, s.chain.joints.length], k * 4);
          nows.set(bonesAt(s, moment, now), k * JOINTS * 4);
          s.chain.joints.forEach((joint, j) => {
            rests.set([joint.x, joint.y, joint.dx, joint.dy], (k * JOINTS + j) * 4);
            softs[k * JOINTS + j] = joint.soft;
          });
        });
        gl.uniform4fv(at('boneAxis[0]'), axes);
        gl.uniform4fv(at('boneRest[0]'), rests);
        gl.uniform4fv(at('boneNow[0]'), nows);
        gl.uniform1fv(at('boneSoft[0]'), softs);
        // (THE FORK: its flows, and the moment they are a sum of)
        gl.uniform1iv(at('flowKind[0]'), flowed.kinds);
        gl.uniform3fv(at('flowAxis[0]'), flowed.axes);
        gl.uniform4fv(at('flowBy[0]'), flowed.bys);
        gl.uniform1f(at('flowUnit'), made.placing.wide / made.placing.size);
        gl.uniform1f(at('flowNow'), moment);
        gl.uniform1f(at('solid'), made.solid ? 1 : 0);
        asked(rows, n, way ? way.places : 1);
      }
    };
  }

  // ONE SHAPE WHOSE PAINT RUNS ALONG A LINE (or goes to and fro on it), as the card is given it.
  function running(holding, first, bookColours) {
    const { spots, colour, seed } = holding,
      shape = shapeOf(holding),
      made = listed(shape.made.sum, shape.made, shape.id),
      stream = listed('stream', made.stream, 'The stream of ' + shape.id),
      rgbOf = Object.fromEntries(bookColours.map(one => [one.name, one.rgb])),
      // (which dot of the stream each dot of this shape is: all of them, for one that goes to
      // and fro)
      members = made.sum === 'runs' ? made.members : stream.dots.map((_, m) => m),
      many = members.length,
      rounds = !!(shape.arrow && shape.arrow.run > 0 && shape.arrow.again),
      n = spots.length,
      began = new Float32Array(n * 4),
      colours = new Float32Array(n * 3),
      kept = new Float32Array(many * 12);
    if (many > MEMBERS_MOST)
      throw new Error(shape.id + ' may show more dots than the card can take a chance among');
    for (let i = 0; i < n; i++) {
      const spot = spots[i];
      began[i * 4] = spot[0];
      began[i * 4 + 1] = spot[1];
      began[i * 4 + 2] = chanceOf(seed, i);
      began[i * 4 + 3] = rounds ? shape.arrow.run * holding.arcs.get(spot[1])[ARC] : 0;
      colours.set(bookColours[colour[i]].rgb, i * 3);
    }
    // (of each dot it may show: how far along the line it was painted, and how far across; its
    // own two measures; its colour; its nudge in depth; its share of a bulge)
    members.forEach((m, k) => {
      const dot = stream.dots[m];
      kept.set(
        [
          ...[stream.along[m], stream.across[m], ownOf(dot), ownOf(dot + 7)],
          ...[...rgbOf[colourOf(made, [0, k])], deepOf(made, dot)],
          ...[thickOf(dot), 0, 0, 0]
        ],
        k * 12
      );
    });
    const drawn = listed('line', stream.line, 'A drawn line'),
      { xs, ys, sideX, sideY, far } = drawn,
      line = new Float32Array(xs.length * 4);
    for (let k = 0; k < xs.length; k++) line.set([xs[k], ys[k], sideX[k], sideY[k]], k * 4);
    const rows = rowsOf(runs, [
        ['began', began, 4],
        ['colour', colours, 3],
        ['since', new Float32Array(n * 2), 2]
      ]),
      sinceStood = shape.arrow ? runningFrom(holding, rows, n) : null,
      flowed = flowsTold(made.flows),
      grids = [
        [
          'arcs',
          shape.arrow
            ? arcsOf(
                holding,
                members.map((_, k) => [0, k])
              )
            : noArcs
        ],
        ['members', gridOf(kept, MEMBERS_ACROSS, 4)],
        ['line', gridOf(line, xs.length, 4)],
        ['far', gridOf(Float32Array.from(far), far.length, 1)],
        ['widths', gridOf(Float32Array.from(stream.widths), stream.widths.length, 1)]
      ];
    return {
      first,
      n,
      letGo: () => letGo(rows, ...grids.map(([, grid]) => (grid === noArcs ? null : grid))),
      fill(sheet, base, moment, comes, rate, motion, way) {
        const { at } = runs;
        gl.useProgram(runs.program);
        placing(runs, sheet, holding, base + first, comes, moment, rate, motion, way);
        reading(runs, [...grids, ...wayRead(way)]);
        gl.uniform1i(at('how'), made.sum === 'to and fro' ? 2 : rounds ? 0 : 1);
        gl.uniform1f(at('went'), shape.arrow ? shape.arrow.speed * sinceStood(moment) : 0);
        gl.uniform1f(at('each'), shape.arrow ? Math.abs(shape.arrow.speed) : 0);
        gl.uniform1f(at('run'), rounds ? shape.arrow.run : 0);
        gl.uniform1ui(at('seed'), seed >>> 0);
        gl.uniform1i(at('many'), many);
        // (its to and fro is the dot's own: so the card is told the clock, and works out how far
        // to and fro each place of a dot's way is)
        const toAndFro = made.sum === 'to and fro';
        gl.uniform1f(at('fro'), toAndFro ? made.reach : 0);
        gl.uniform1f(at('froTurn'), toAndFro ? turnOf(moment / made.yoyo) : 0);
        gl.uniform1f(at('froPace'), toAndFro ? 1 / made.yoyo : 0);
        gl.uniform1f(at('vary'), made.vary);
        gl.uniform1f(at('long_'), made.long);
        gl.uniform1f(at('lineLength'), drawn.length);
        // (THE FORK: its flows, and the moment they are a sum of)
        gl.uniform1iv(at('flowKind[0]'), flowed.kinds);
        gl.uniform3fv(at('flowAxis[0]'), flowed.axes);
        gl.uniform4fv(at('flowBy[0]'), flowed.bys);
        gl.uniform1f(at('flowUnit'), made.placing.wide / made.placing.size);
        gl.uniform1f(at('flowNow'), moment);
        asked(rows, n, way ? way.places : 1);
      }
    };
  }

  // A SCENE ON THE CARD, from a picture of the engine.
  function scene(picture) {
    const made = listed('picture', picture.made, 'A picture'),
      { top, firstRow, rate } = made,
      shapes = [];
    // (a shape may be refused: then nothing of the scene is left on the card. Whoever makes a
    // thing on the card sees to that: card.js, "of")
    for (const held of top.holdings()) {
      const holding = listed('holding', held, 'What is held of ' + held.shapeId),
        // (which sum it is, is asked before the list it is read by is known)
        sum = holding.made && holding.made.sum,
        first = firstRow[holding.id];
      if (sum === 'stays') shapes.push(staying(holding, first, top.colours));
      else if (sum === 'runs' || sum === 'to and fro')
        shapes.push(running(holding, first, top.colours));
      else throw new Error('The card has no sum for the shape ' + holding.shapeId + ': ' + sum);
    }
    return writing({
      n: picture.n,
      // which rows it works out: every one, each shape's by itself
      rows: shapes.map(({ first, n }) => ({ first, n })),
      // It is no longer wanted: what it kept on the card is given back.
      letGo: () => shapes.forEach(shape => shape.letGo()),
      // (how long a dot comes, and how far motions go, may be turned: the picture then says it
      // has been retold, and its rows are written again. They are read at each writing.)
      told: tick => [tick, picture.retold],
      // ITS ROWS, WRITTEN WHERE IT IS TOLD (sheets.js, "writing"): where its dots are now; or
      // EACH DOT'S OWN WAY AT A TICK (docs/particle-two-clocks.md, 13.3), a row's places one
      // after another ("way": at how many places; how long a stroke is; and the reach of each
      // dot, as whoever asks says it).
      write(given, base, tick, way) {
        for (const shape of shapes)
          shape.fill(given, base, tick / rate, made.comes, rate, made.motion, way);
      }
    });
  }

  return scene;
}

export { sceneOn };
