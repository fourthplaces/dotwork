/* ============================================================
   WHOEVER PAINTS

   The layers hand over dots and say nothing of how they are drawn (docs/particle-named-dots.md, 3). This draws what
   the strokes hand over (strokes.js): for each dot one ribbon along the way it came, in its colour, as much seen as
   it says. No layer asks anything of it. It owns the canvas, and so the graphics card behind it: so it is the
   painter that offers a show strokes worked out on that card (card-strokes.js).

   HOW A STROKE LOOKS IS DECIDED HERE, and nowhere else: how wide it is (LOOK, below), and in the two programs for
   the graphics card, that it is round at both ends, its edge faded across one screen-dot, and a little fainter
   when it is drawn out.

   AND HOW DEPTH IS SEEN. Every dot says how far back it is. Craig: "It should get darker as I go further back into
   layers." The painter may be told two numbers (DEPTH, below), each nothing until it is turned: how much darker a
   dot is with distance, and how much smaller. (Which dot is painted over which is not here: that is the order the
   dots come in, which their scene settles: scene.js.)

   THE CANVAS IS THE PAINTER'S ALONE. It sets the graphics card up once, when it is made, and every painting after
   trusts that nothing else has drawn on that canvas.
   ============================================================ */
import { EYE } from './page.js';
import { sizedTo } from './canvas.js';
import { plainKey } from './chance.js';
// (how many across a sheet of dots is; and how many across the grid of ways: the painter's own
// grid of ways, from the processor, is as many across as the card's)
import { ACROSS, fine } from './sheets.js';
import { WAYS_ACROSS } from './card-strokes.js';
import { createCard } from './card.js';
import { createCardWind } from './card-wind.js';
import { toldOver, turnedBy, notLessThanNone } from './told.js';
import { styleOf } from './styles.js';
import { createPaperTexture } from './painterly-paper.js';
import { createImpastoPass } from './impasto.js';
import { createPainterlyPipeline } from './painterly.js';
import { createBackplatePass } from './backplates.js';

// HOW WIDE A STROKE IS: one unit of the page is so many strokes across; and never under so many of
// the canvas's own units.
const LOOK = { across: 130, least: 2 };
// WHAT IS TOO FAINT TO PAINT: a dot seen no more than this, and paint no stronger than this at a
// screen-dot, is not painted at all.
const FAINTEST = 0.004;
// (what the fade of a round's edge adds to its area, over pi: taken off its radius, squared)
const EDGE = 1 / 12;
// HOW DEPTH IS SEEN, as the painter may be told it. EVERY DOT BY ITSELF, at every moment: a dot
// that goes back into the page grows darker as it goes, whatever carries it there (a spin, a
// turn, a change from one state to another). Craig: "darken dots as they move through Z plane."
//   darker    how far a dot sinks into the dark of the page with distance, from 0 (not at all:
//             what is settled) to 1: at 1, the farthest is the colour of the page. (THE FORK:
//             by its colour, and not by how much of it is there.)
//   smaller   how much smaller a dot is with distance, from 0 to 1: at 1, the farthest is four
//             fifths as big
//   darkFrom  WHERE "FAR" BEGINS: a dot is at full strength up to so far back (in the page's own
//             measure: the page is 2.4 wide, and less than none is toward us)
//   darkOver  and it is at its darkest so much farther back than that: more than none
// (The two last are the older engine's numbers when nobody says, as Craig judged them there:
// ledger 4.2.)
const DEPTH = { darker: 0, smaller: 0, darkFrom: -1.1, darkOver: 3.5, glow: 0, glowWide: 5 };
// AND HOW A DOT GLOWS (the fork's; Craig, 28 November: "can we add a glow to particles?"). It is
// told with the rest, and turned the same way:
//   glow      how strong the light about each dot is, from 0 (none: the engine as it was) up
//   glowWide  how many times wider than the dot that light reaches: more than once
// A GLOW IS LIGHT, AND PAINT IS NOT: so it is painted after every dot, and ADDED to what is there
// (paint lies over paint; light adds to light). It is each dot's own colour, strongest at the
// dot and gone at its reach, and as much fainter as the dot is (seen less, or far back).
// IT ADDS LESS WHERE THERE IS MORE LIGHT ALREADY (each adds its share of what is still dark), so
// that a crowd of dots keeps its colours and does not burn out to white.
const GLOW = { strength: 0.2 };
// HOW BIG "FAR" IS. A dot is at its full size up to "full" times the eye's distance over what it
// is from the eye, and never under "least" of it. (How far off the eye is, is the page's:
// page.js.)
const FAR = { full: 1.3, least: 0.8 };
// WHERE EACH CORNER OF A RIBBON IS. A ribbon has two corners at each of its places, and two more
// at each end for its round ends: the graphics card counts them off, and this says where each is.
// (It is said in two parts. HOW A RIBBON LOOKS is one, written once. WHAT IT IS GIVEN is the
// other, and there are two of those: numbers from the processor, and sheets on the card.)
const GIVEN = `#version 300 es
  precision highp float;
  precision highp int;
  uniform int places;
  uniform vec2 half_;
  uniform float unit, wide, darker, smaller, darkFrom, darkOver, glow, glowWide, halo;
  /* (the style it wears: styles.js) */
  uniform float wideBy, still, vary, snap, strength, vivid, tone, rainbow, twinkle, now;
  uniform vec3 low, high, ground;
  /* (live 60fps theme role colour LUT: remaps procedural dots matching base role anchors) */
  uniform int roleCount;
  uniform vec3 roleFrom[8];
  uniform vec3 roleTo[8];
  out vec4 colour;
  out float lit;
  out vec3 place;
  out float radius;
  /* (of a brush's mark: how many times wider a drawn-out stroke is; and each dot's own chance) */
  uniform float fat;
  out float chance;
  /* (of a dab: which way the stroke lies on the screen, and how far from round it is here) */
  uniform float dab, big;
  out vec2 dabbed;
  /* (how long a stroke is at the most, in its own widths: styles.js, "longest") */
  uniform float longest;
  /* (optional per-dot focus brightness [0..1]; defaults to 1.0 when unset) */
  in float focus;
  /* (native scene G-Buffer payload: x=normDepth, yz=encoded screen-space flow tangent) */
  out vec3 gbufData;`;
// GIVEN BY THE PROCESSOR: one number for each dot of each thing it wears, and its way as a grid
// of fine numbers.
const FROM_ROWS = `
  in float r, g, b, size, seen, here, howLong, deep, key;
  uniform sampler2D ways;
  void given() {}
  /* one place of this dot's way (asked for one before the first, or after the last, it is that one) */
  vec2 placeAt(int k) {
    int at = gl_InstanceID * places + clamp(k, 0, places - 1);
    ivec2 cell = ivec2(at % ${WAYS_ACROSS}, at / ${WAYS_ACROSS});
    return texelFetch(ways, cell, 0).xy * vec2(1.0, -1.0) * unit;
  }`;
// GIVEN BY THE CARD: the sheets the strokes' pass filled (card-strokes.js), read where they are.
const FROM_SHEETS = `
  uniform highp usampler2D ways, longs, look, sight, stands;
  /* (each dot's own chance is given as a number of its own: strokes.js, "ownOf") */
  in float key;
  float r, g, b, size, seen, here, howLong, deep;
  vec4 rowOf(highp usampler2D grid) {
    ivec2 cell = ivec2(gl_InstanceID % ${ACROSS}, gl_InstanceID / ${ACROSS});
    return uintBitsToFloat(texelFetch(grid, cell, 0));
  }
  void given() {
    vec4 its = rowOf(look), seenAs = rowOf(sight);
    r = its.x;
    g = its.y;
    b = its.z;
    size = its.w;
    seen = seenAs.x;
    here = seenAs.y;
    howLong = rowOf(longs).x;
    deep = rowOf(stands).z;
  }
  vec2 placeAt(int k) {
    int at = gl_InstanceID * places + clamp(k, 0, places - 1);
    ivec2 cell = ivec2(at % ${WAYS_ACROSS}, at / ${WAYS_ACROSS});
    vec2 its = uintBitsToFloat(texelFetch(ways, cell, 0)).xy;
    return its * vec2(1.0, -1.0) * unit;
  }`;
const RIBBON = `
  /* a place on this dot's way, between two of its places: so far from the one to the next */
  vec2 wayAt(float q) {
    int j = int(floor(q));
    float part = q - float(j);
    return part > 0.0 ? mix(placeAt(j), placeAt(j + 1), part) : placeAt(j);
  }
  void main() {
    given();
    /* which place this corner is at (one less than the first: the round end behind it; one more
       than the last: the one ahead), and which side of the way */
    int column = gl_VertexID / 2 - 1;
    float side = gl_VertexID % 2 == 0 ? -1.0 : 1.0;
    /* (a mark that stands where its dot is, is all at the last place of its way: where it is) */
    bool stands = still > 0.5;
    int k = stands ? places - 1 : clamp(column, 0, places - 1);
    float cap = column < 0 ? -1.0 : column >= places ? 1.0 : 0.0;

    /* how depth is seen (DEPTH, FAR): how much of it is left by distance, and how big it is */
    float sunk = 1.0 - darker * clamp((deep - darkFrom) / darkOver, 0.0, 1.0);
    float off = ${fine(EYE)} + max(0.0, deep);
    float by = clamp(${fine(FAR.full * EYE)} / off, ${fine(FAR.least)}, 1.0);
    /* (each dot's own chance, for a style in which dots differ: the dot's, whatever row it is
       in. strokes.js, "ownOf") */
    float own = key;
    float sized = size * mix(1.0, by, smaller) * wideBy * mix(1.0, 0.3 + 2.0 * own * own, vary);

    float len = stands ? 0.0 : howLong * unit;
    float rawBody = wide * sized * 0.5;
    /* (a brush pressed down and drawn along leaves a wider mark than one touched to the canvas) */
    float drawn = clamp(len / (max(0.35, rawBody) * 5.0 + 0.001), 0.0, 1.0);
    /* (and a dot that stands may be bigger than the book says: styles.js, "big"; floor after
       scaling so intentionally fine per-dot strands can stay genuinely hair-thin even in brushed) */
    float body = seen * here > ${fine(FAINTEST)} ? max(0.35, rawBody * mix(big, fat, drawn)) : 0.0;
    chance = own;
    /* A STROKE IS NO LONGER THAN SO MANY OF ITS OWN WIDTHS (styles.js, "longest"): a mark of
       paint has a length on the canvas, however fast what left it was going. So only the end of
       its way nearest the dot is painted: FROM says where on its way that begins (in places, and
       parts of one), found by going back along the way from where the dot is until the mark is
       as long as it may be. (It is the way itself that is cut: nothing is squeezed.) */
    float from = 0.0;
    if (!stands && longest > 0.0 && len > longest * 2.0 * body) {
      float most = longest * 2.0 * body, gone = 0.0;
      vec2 ahead = placeAt(places - 1);
      from = float(places - 1);
      for (int j = places - 2; j >= 0; j--) {
        vec2 back = placeAt(j);
        float step_ = length(ahead - back);
        if (gone + step_ >= most) {
          from = float(j) + 1.0 - (most - gone) / max(step_, 0.0001);
          gone = most;
          break;
        }
        gone += step_;
        from = float(j);
        ahead = back;
      }
      len = gone;
    }
    /* the place, and the way the ribbon is going there: from a little before it to a little after */
    float last = float(places - 1), share = (last - from) / last;
    float q = from + float(k) * share;
    vec2 P = wayAt(q);
    vec2 T = stands ? vec2(0.0) : wayAt(min(last, q + share)) - wayAt(max(from, q - share));
    vec2 whole = stands ? vec2(0.0) : placeAt(places - 1) - wayAt(from);
    vec2 u = length(T) > 0.01 ? normalize(T) : length(whole) > 0.01 ? normalize(whole) : vec2(1.0, 0.0);
    vec2 n = vec2(-u.y, u.x);
    /* A DAB (styles.js, "dab"): a dot that stands is not round. One that is drawn out is a
       stroke, and is as it was. (Its edge is drawn in from its round: so it is made so much
       bigger, and has as much paint as the round had.) */
    dabbed = vec2(atan(u.y, u.x), dab * (1.0 - drawn));
    body /= 1.0 - 0.3 * dabbed.y;
    /* (set on a grid, as tiles are: each the size of its square, less the line between) */
    if (snap > 0.5) {
      float cell = max(3.0, wide * wideBy);
      P = (floor(P / cell) + 0.5) * cell;
      body = body > 0.0 ? cell * 0.5 - 0.6 : 0.0;
    }
    /* (painted a second time as its glow, it reaches so many times wider: GLOW) */
    float litFocus = clamp(focus, 0.0, 1.0);
    lit = halo * glow * ${fine(GLOW.strength)} * sunk * litFocus;
    radius = halo > 0.5 ? body * glowWide : body;
    /* (what is drawn on reaches half a screen-dot past its edge: the edge is faded across one
       screen-dot, half of it either side. See PAINT.) */
    float reach = radius > 0.0 ? radius + 0.5 : 0.0;
    float along = len * float(k) / float(places - 1) + cap * reach;
    float across = side * reach;
    gl_Position = vec4((P + u * cap * reach + n * across) / half_, 0.0, 1.0);
    place = vec3(along, across, len);

    /* a drawn-out stroke is a little fainter, not thinner */
    float fainter = mix(1.0, 0.6, clamp(len / (body * 16.0 + 0.001), 0.0, 1.0));
    /* (but a brush's paint is as thick however far it is drawn: it gives out bristle by bristle) */
    if (fat > 1.0) fainter = 1.0;
    /* its colour, as its style has it: how strong, how far onto the style's two colours (by how
       light it was), how far onto a rainbow that lies across the page */
    vec3 c = vec3(r, g, b) / 255.0;
    if (roleCount > 0) {
      float curL = dot(c, vec3(0.299, 0.587, 0.114));
      float curMax = max(c.r, max(c.g, c.b));
      float curMin = min(c.r, min(c.g, c.b));
      float curSat = curMax > 0.001 ? (curMax - curMin) / curMax : 0.0;
      vec3 cChrom = c / max(curL, 0.12);
      float bestDist = 10.0;
      int bestIdx = -1;
      for (int i = 0; i < 8; i++) {
        if (i >= roleCount) break;
        vec3 rf = roleFrom[i];
        float rfL = dot(rf, vec3(0.299, 0.587, 0.114));
        float rfMax = max(rf.r, max(rf.g, rf.b));
        float rfMin = min(rf.r, min(rf.g, rf.b));
        float rfSat = rfMax > 0.001 ? (rfMax - rfMin) / rfMax : 0.0;
        vec3 rgbD = c - rf;
        float rgbDist = sqrt(dot(rgbD * rgbD, vec3(0.299, 0.587, 0.114)));
        // For chromatic dots on 3D shaded shapes, compare normalized chromaticity + gentle luminance
        // so shaded sides of a ball remap cleanly while preserving near-white highlights.
        float dist = rgbDist;
        if (rfSat > 0.12 && curSat > 0.10) {
          vec3 chD = cChrom - (rf / max(rfL, 0.12));
          float chDist = length(chD) * 0.34 + abs(curL - rfL) * 0.18;
          dist = min(rgbDist, chDist);
        }
        if (dist < bestDist) {
          bestDist = dist;
          bestIdx = i;
        }
      }
      if (bestIdx >= 0 && bestDist < 0.42) {
        float w = 1.0 - smoothstep(0.06, 0.42, bestDist);
        float srcL = max(0.05, dot(roleFrom[bestIdx], vec3(0.299, 0.587, 0.114)));
        float shade = clamp(curL / srcL, 0.35, 1.55);
        c = mix(c, clamp(roleTo[bestIdx] * shade, 0.0, 1.0), w);
      }
    }
    float light = dot(c, vec3(0.299, 0.587, 0.114));
    c = clamp(mix(vec3(light), c, vivid), 0.0, 1.0);
    c = mix(c, mix(low, high, light), tone);
    float where = P.x / (half_.x * 2.0) + 0.6 * P.y / (half_.y * 2.0) + now * 0.03;
    vec3 bow = 0.5 + 0.5 * cos(6.2832 * (where + vec3(0.0, 0.33, 0.67)));
    c = mix(c, bow * (0.35 + 0.65 * light), rainbow);
    float comes = 0.5 + 0.5 * sin(now * (1.5 + 3.0 * own) + own * 40.0);
    float shown = clamp(seen * here, 0.0, 1.0) * strength * mix(1.0, comes * comes, twinkle);
    /* WHAT IS FAR SINKS INTO THE GROUND BY ITS COLOUR, and is as much there as ever: paint that
       is far is not thin paint. Craig, 29 November: "far fade should be color change. Not
       alpha change". */
    float dimColor = mix(0.22, 1.0, litFocus);
    float dimAlpha = mix(0.35, 1.0, litFocus);
    colour = vec4(mix(ground, c, sunk * dimColor), min(1.0, shown) * fainter * dimAlpha);
    float normDepth = clamp((deep + 0.8) / 2.2, 0.0, 1.0);
    vec2 flowVec = (!stands && len > 0.5 && halo <= 0.5)
      ? u * clamp(len / 14.0, 0.0, 1.0)
      : vec2(0.0);
    gbufData = vec3(normDepth, flowVec * 0.5 + 0.5);
  }`;
// WHAT IS PAINTED AT EACH PLACE IN IT: its colour, out to its edge, and round at both ends.
// THE EDGE IS FADED ACROSS ONE SCREEN-DOT, AND NO MORE: half of it outside, half inside, so that
// it is not jagged and the paint is no less for it. ALL THE LIGHT A DOT GIVES IS ITS AREA, at
// every size: so the fade is centred a hair inside the edge (a round's fade, summed, is its area
// and a twelfth more: "EDGE" takes that off). Craig, of a boat shown small: "why is it dim to
// begin with? Why is there opacity?" (The edge was faded over more than a screen-dot, inside
// the dot, whatever its size: a dot one screen-dot in radius gave a quarter of its light, and
// one that lay between the screen's dots gave none.)
const PAINT = `#version 300 es
  precision highp float;
  uniform int mark, blend;
  in vec4 colour;
  in vec3 place;
  in float radius;
  in float lit;
  in float chance;
  in vec2 dabbed;
  in vec3 gbufData;
  uniform int gbufMode;
  uniform float bristles, dry, grain, bend, relief, paper;
  layout(location = 0) out vec4 paint_;
  layout(location = 1) out vec4 height_;
  /* (a chance for each whole number: the same wherever it is asked) */
  float chanceOf(float n) { return fract(sin(n * 12.9898 + 4.1414) * 43758.5453); }
  float toothNoise(vec2 p) {
    vec2 cell = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = fract(sin(dot(cell, vec2(12.9898, 78.233))) * 43758.5453);
    float b = fract(sin(dot(cell + vec2(1.0, 0.0), vec2(12.9898, 78.233))) * 43758.5453);
    float c = fract(sin(dot(cell + vec2(0.0, 1.0), vec2(12.9898, 78.233))) * 43758.5453);
    float d = fract(sin(dot(cell + vec2(1.0, 1.0), vec2(12.9898, 78.233))) * 43758.5453);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
  }

  void main() {
    float dx = place.x - clamp(place.x, 0.0, place.z);
    /* Optional parabolic stroke curvature inspired by Maxime Heckel painting9 */
    float py = place.y;
    if (bend > 0.001 && place.z > 0.5 && lit <= 0.0) {
      float sn = clamp(place.x / max(place.z, 0.001), 0.0, 1.0) * 2.0 - 1.0;
      float sgn = chance > 0.5 ? 1.0 : -1.0;
      py -= sgn * bend * radius * 0.75 * (1.0 - sn * sn);
    }
    float far = length(vec2(dx, py));
    if (far > radius + 0.5) discard;
    float edge = sqrt(max(radius * radius - ${fine(EDGE)}, 0.0));
    float out_ = 1.0 - clamp(far / max(radius, 0.001), 0.0, 1.0);
    /* A DAB OF PAINT IS NOT ROUND (styles.js, "dab"). Its edge is nearer its middle one way
       round than another: longer than it is wide, three-cornered, and a little ragged, each
       as its own chance has it, and lying its own way on the screen (not turned with whatever
       carries it). Never past the round it was: so nothing of it is cut off. (Mostly the first
       of those: a small dab that is very ragged only looks rough. Craig: "They still feel a
       bit rough".) */
    if (dabbed.y > 0.0 && lit <= 0.0) {
      float turn = (far > 0.001 ? atan(py, dx) : 0.0) + dabbed.x;
      float wave = 0.68 * cos(2.0 * turn + chance * 39.0) + 0.26 * cos(3.0 * turn + chance * 91.0)
        + 0.06 * cos(5.0 * turn + chance * 57.0);
      edge *= 1.0 - 0.3 * dabbed.y * (1.0 - wave);
    }
    /* THE MARK (styles.js, MARKS). 0, a stroke: out to its edge, round at both ends */
    float shape = clamp(edge + 0.5 - far, 0.0, 1.0);
    if (mark == 1) {
      /* a soft round: most at its middle, none at its edge */
      shape = out_ * out_ * (3.0 - 2.0 * out_);
    } else if (mark == 2) {
      /* a ring: only its edge */
      float thick = max(0.6, radius * 0.12);
      shape = clamp(thick + 0.5 - abs(far - (edge - thick)), 0.0, 1.0);
    } else if (mark == 3) {
      /* a tile: square */
      shape = clamp(edge + 0.5 - max(abs(dx), abs(py)), 0.0, 1.0);
    } else if (mark == 4) {
      /* chalk: the stroke, where the board's grain takes it */
      vec2 grain = floor(gl_FragCoord.xy / 1.5);
      float took = fract(sin(dot(grain, vec2(12.9898, 78.233))) * 43758.5453);
      shape *= 0.2 + 0.8 * step(0.45, took);
    } else if (mark == 5) {
      /* a star: four points, and a bright middle */
      float r_ = max(radius, 0.001);
      float points = 1.0 - sqrt(abs(dx) / r_) - sqrt(abs(py) / r_);
      shape = max(clamp(points * 2.5, 0.0, 1.0), clamp(radius * 0.22 + 0.5 - far, 0.0, 1.0));
    }
    vec3 tint = colour.rgb;
    float ridgeHeight = 0.55 * out_;
    if (mark == 6 && lit <= 0.0) {
      /* A BRUSH (styles.js, "brushed"). How far along the stroke this is, from its end (0) to
         where the brush is now (1); and how far across, from one side to the other. */
      float r_ = max(radius, 0.001);
      float s = place.z > 0.5 ? clamp(place.x / place.z, 0.0, 1.0) : 1.0;
      /* ITS BRISTLES: so many lanes across it, each with its own share of paint, the same all
         along (they weave a little); between two lanes, between their two shares. */
      float lane = (py / r_ * 0.5 + 0.5) * bristles + chance * 37.0
        + 0.35 * sin(place.x / (r_ * 3.0) + chance * 6.2832);
      float within = fract(lane), first = floor(lane) + floor(chance * 977.0);
      float paint = mix(chanceOf(first), chanceOf(first + 1.0),
        within * within * (3.0 - 2.0 * within));
      float tooth = toothNoise(gl_FragCoord.xy * 0.55);
      /* (a mark too small to show a bristle is not striped: it would only flicker) */
      float fine_ = smoothstep(1.2, 3.5, radius);
      /* (nor is one that is told to be flat: styles.js, "grain") */
      paint = mix(0.5, paint * 0.82 + tooth * 0.18, fine_ * grain);
      /* IT IS NARROWER AT ITS END, where the brush was leaving the canvas */
      float held = mix(0.5, 1.0, smoothstep(0.0, 0.4, s));
      shape = clamp(edge * mix(1.0, held, fine_) + 0.5 - far, 0.0, 1.0);
      /* AND ITS PAINT GIVES OUT toward that end: only the fullest bristles still leave any */
      float gone = dry * (1.0 - s) * fine_ * grain;
      shape *= smoothstep(gone - 0.12, gone + 0.12, paint + 0.12);
      /* (more paint is a ridge that takes the light; less lets the dark under it through) */
      float load = mix(0.32, 0.96, smoothstep(0.0, 0.78, s));
      ridgeHeight = load * (0.28 + 0.72 * paint) * (0.82 + 0.18 * tooth) * (0.4 + 0.6 * out_);
      /* When real impasto Sobel lighting is active, let the light pass sculpt the ridges instead of double-shading */
      float bakedShade = 1.0 - clamp(relief, 0.0, 1.0) * 0.65;
      vec3 shaded = colour.rgb * (0.78 + 0.4 * paint)
        + 0.08 * smoothstep(0.75, 1.0, paint) * fine_ * grain;
      tint = mix(colour.rgb, shaded, grain * bakedShade);
    } else if (mark == 7 && lit <= 0.0) {
      /* ULTRA-FINE MICRO-GRAIN (styles.js, "grain"): soft Gaussian core with tapering tail. */
      float u = far / max(radius, 0.001);
      float s = place.z > 0.5 ? clamp(place.x / place.z, 0.0, 1.0) : 1.0;
      shape = exp(-u * u * 2.4) * clamp((1.0 - u) * 3.0, 0.0, 1.0) * mix(0.28, 1.0, s);
      ridgeHeight = shape * 0.6;
    }
    float a = colour.a * shape;
    /* (as a glow: strongest at the dot, and gone at its reach) */
    if (lit > 0.0) a = colour.a * lit * out_ * out_ * out_;
    if (a <= ${fine(FAINTEST)}) discard;
    /* HOW IT LIES ON WHAT IS THERE (styles.js, BLENDS; and where it is added, "ribbons"): ink
       darkens (it is handed over as what is left of white); light is handed over already as much
       as it is; paint is handed over with how much of it there is */
    paint_ = blend == 2 ? vec4(mix(vec3(1.0), tint, a), 1.0)
      : blend == 1 || lit > 0.0 ? vec4(tint * a, a) : vec4(tint, a);
    height_ = gbufMode == 1
      ? (lit > 0.0 ? vec4(0.0) : vec4(gbufData, a))
      : (lit > 0.0 ? vec4(0.0) : vec4(vec3(clamp(ridgeHeight, 0.0, 1.0)), a));
  }`;
// THE PAINTER OF STROKES. It owns its canvas, and so the graphics card behind it. It gives:
//   paint(s)        "s" is what the strokes answer with: the dots as they are, and for each THE WAY
//                   IT CAME, as places along it, and how long that way is. It may be rows of
//                   numbers the processor worked out (strokes.js), or sheets on this painter's
//                   card (card-strokes.js): the picture is the same
//   set(name, to),  how depth is seen (DEPTH), turned by name; and as it is now. It may be told the
//   settings        same when it is made
//   strokes(told)   a maker of strokes that are worked out on this painter's card: for a show to
//                   be told (show.js, "strokes")
//   wind            a turn's wind worked out ahead on this painter's card (card-wind.js): for a
//                   playback to be told (motion/playback.js, "wind"). Made when first asked for
//   card           the card itself, for whoever checks it
// A STROKE IS ONE RIBBON ALONG THE WAY ITS DOT CAME: from where it was, through every place it is
// given, to where it is. Round at both ends, and as wide all along. Craig: "they're a
// little bit stiff and so they need to curve to their path." (One ribbon, not pieces end to end:
// pieces would lie over each other at each join, and paint that is partly seen would show darker
// there.) A drawn-out stroke is a little fainter, not thinner. A dot at rest is a round dot.
function strokePainter(canvas, told = {}) {
  const { style: toldStyle, transparent: toldTransparent, ...toldDepth } = told;
  let transparentGround = Boolean(toldTransparent);
  // (the canvas is asked to keep what was painted: a style may leave a trail of it)
  const attributes = {
      antialias: false,
      alpha: transparentGround,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true
    },
    gl = canvas.getContext('webgl2', attributes),
    how = toldOver(DEPTH, toldDepth, 'A painter'),
    asDepth = (to, name) => {
      // (where far begins is any number; how far it goes on is more than none; the rest are
      // shares, not less than none)
      if (name === 'glowWide') {
        if (!(Number.isFinite(to) && to > 1))
          throw new Error('A painter is told how wide a glow is as a number, more than 1');
        return to;
      }
      if (name !== 'darkFrom' && name !== 'darkOver')
        return notLessThanNone(to, 'A painter is told how much ' + name + ' with depth');
      if (!(Number.isFinite(to) && (name === 'darkFrom' || to > 0)))
        throw new Error('A painter is told ' + name + ' as a number: where far is');
      return to;
    },
    looked = Object.keys(how).map(name => asDepth(how[name], name)),
    // (each dot's own numbers, and the row of the dots each is: how far back it is, is "z")
    PAINTED = ['r', 'g', 'b', 'size', 'seen', 'here', 'howLong', 'deep', 'key'],
    // (whoever hands on strokes without each dot's own chance: every row has one of its own)
    plainKeys = { n: 0, keys: null },
    keysOf = s => {
      if (s.keys) return s.keys;
      if (plainKeys.n < s.n) {
        plainKeys.n = s.n;
        plainKeys.keys = Float32Array.from({ length: s.n }, (_, i) => plainKey(i));
      }
      return plainKeys.keys;
    },
    rowOf = { howLong: s => s.long, deep: s => s.now.z, key: keysOf },
    make = (type, text) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, text);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
  // THE STYLE IT WEARS (styles.js): the book's own until it is told another.
  let style = styleOf(toldStyle === undefined ? {} : toldStyle, 'The style of a painter'),
    fresh = true,
    last = { w: 0, h: 0 };
  for (const name in DEPTH) if (toldDepth[name] === undefined) how[name] = style[name];
  const NUMBERS = [
      ...['wideBy', 'still', 'vary', 'snap', 'strength', 'vivid', 'tone', 'rainbow', 'twinkle'],
      ...['fat', 'bristles', 'dry', 'grain', 'dab', 'big', 'longest', 'relief', 'paper', 'bend']
    ],
    WORN = [...NUMBERS, 'mark', 'blend', 'low', 'high', 'now', 'ground'],
    blended = as =>
      as === 'ink'
        ? gl.blendFunc(gl.ZERO, gl.SRC_COLOR)
        : as === 'light'
          ? gl.blendFunc(gl.ONE_MINUS_DST_COLOR, gl.ONE)
          : gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
  // A thin coat of one colour over the whole canvas (for a style that leaves a trail).
  const coat = (() => {
    const program = gl.createProgram();
    gl.attachShader(
      program,
      make(
        gl.VERTEX_SHADER,
        `#version 300 es
        void main() {
          gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
        }`
      )
    );
    gl.attachShader(
      program,
      make(
        gl.FRAGMENT_SHADER,
        `#version 300 es
        precision mediump float;
        uniform vec4 colour;
        layout(location = 0) out vec4 paint_;
        layout(location = 1) out vec4 height_;
        void main() {
          paint_ = colour;
          height_ = vec4(0.0, 0.0, 0.0, colour.a);
        }`
      )
    );
    gl.linkProgram(program);
    return {
      program,
      colour: gl.getUniformLocation(program, 'colour'),
      corners: gl.createVertexArray()
    };
  })();
  // Lazy surface passes sharing one pre-baked cold-press paper texture and one SurfacePass seam:
  //   { gbufMode, writeBackplateAux, beginScene, present, reset, dispose }.
  // Zero GPU allocation or shader compilation unless a style actually uses impasto or painterly.
  let sharedPaperTex = null;
  const getPaperTex = () => {
    if (!sharedPaperTex) sharedPaperTex = createPaperTexture(gl, 256).tex;
    return sharedPaperTex;
  };
  const impasto = createImpastoPass(gl, { makeShader: make, getPaperTex });
  const painterly = createPainterlyPipeline(gl, { makeShader: make, getPaperTex });
  const backplates = createBackplatePass(gl, { makeShader: make });
  let activeSurface = null;
  let surfaceDirectSmall = false;
  let clockSeconds = 0;
  // A ribbon's program, for one of the two things it may be given; with where each thing it is
  // told goes.
  const ribbonOf = (given, names) => {
    const program = gl.createProgram();
    gl.attachShader(program, make(gl.VERTEX_SHADER, GIVEN + given + RIBBON));
    gl.attachShader(program, make(gl.FRAGMENT_SHADER, PAINT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(program));
    const told = Object.fromEntries(
      [
        'half_',
        'unit',
        'wide',
        'places',
        'halo',
        'gbufMode',
        'roleCount',
        'roleFrom',
        'roleTo',
        ...WORN,
        ...Object.keys(DEPTH),
        ...names
      ].map(name => [name, gl.getUniformLocation(program, name)])
    );
    return { program, told };
  };
  let roleRemapCount = 0;
  const roleRemapFrom = new Float32Array(24);
  const roleRemapTo = new Float32Array(24);
  // What is the same whichever it is given: the canvas at its size, the ground, how wide a stroke
  // is, and how paint lies over paint. It is set at every painting: the card's passes use the
  // same graphics card, and leave it otherwise.
  // (a steady frame clock for twinkle, taking no wall-clock time from the machine)
  let painted = 0;
  let lastGround = [0, 0, 0];
  function begun({ program, told }, places) {
    const { w, h, unit } = sizedTo(canvas),
      ground = style.ground.map(v => v / 255),
      hasBackplates = backplates.hasAny(),
      sameSize = w === last.w && h === last.h;
    lastGround = ground;

    const candidate =
      style.painterly > 0.001
        ? painterly
        : style.relief > 0.001 || style.paper > 0.001
          ? impasto
          : null;
    const surfaceTarget = candidate
      ? candidate.beginScene(w, h, unit, style, ground, fresh || !sameSize, hasBackplates)
      : null;
    activeSurface = surfaceTarget ? candidate : null;
    surfaceDirectSmall = Boolean(surfaceTarget && surfaceTarget.directSmall);

    let drawW = w, drawH = h, drawUnit = unit;
    if (surfaceTarget) {
      drawW = surfaceTarget.drawW;
      drawH = surfaceTarget.drawH;
      drawUnit = surfaceTarget.drawUnit;
    } else {
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, drawW, drawH);
    }
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

    // THE GROUND: the page, in the style's colour. Or, in a style that leaves a trail, a thin coat
    // of it over the last picture (which the canvas was asked to keep), so that what was painted
    // sinks into the ground a little at each painting.
    const needsTrailCoat = surfaceTarget
      ? Boolean(surfaceTarget.needsTrailCoat)
      : !hasBackplates && style.trail > 0 && !fresh && sameSize;
    if (needsTrailCoat) {
      gl.useProgram(coat.program);
      if (transparentGround) {
        // Destination-out alpha decay so trails dissolve smoothly to transparent ground
        gl.blendFunc(gl.ZERO, gl.ONE_MINUS_SRC_ALPHA);
        gl.uniform4f(coat.colour, 0, 0, 0, 1 - style.trail);
      } else {
        gl.uniform4f(coat.colour, ...ground, 1 - style.trail);
      }
      gl.bindVertexArray(coat.corners);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      if (transparentGround) {
        gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      }
    } else if (!surfaceTarget) {
      if (transparentGround) {
        gl.clearColor(0, 0, 0, 0);
      } else {
        gl.clearColor(...ground, 1);
      }
      gl.clear(gl.COLOR_BUFFER_BIT);
    }

    if (hasBackplates) {
      backplates.draw({ drawW, drawH, drawUnit, ground, vivid: style.vivid, clockSeconds, activeSurface });
    }
    fresh = false;
    last = { w, h };

    // (paint lies over paint; light is added to light, less where there is more; ink darkens)
    if (activeSurface && activeSurface.gbufMode === 1 && style.blend !== 'paint') {
      gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
    }
    blended(style.blend);
    gl.useProgram(program);
    gl.uniform1i(told.mark, style.markAs);
    gl.uniform1i(told.blend, style.blendAs);
    gl.uniform1i(told.gbufMode, activeSurface ? activeSurface.gbufMode : 0);
    for (const name of NUMBERS) gl.uniform1f(told[name], style[name]);
    gl.uniform3f(told.ground, ...ground);
    gl.uniform3f(told.low, ...style.low.map(v => v / 255));
    gl.uniform3f(told.high, ...style.high.map(v => v / 255));
    gl.uniform1f(told.now, (painted++ / 60) % 3600);
    gl.uniform2f(told.half_, drawW / 2, drawH / 2);
    gl.uniform1f(told.unit, drawUnit);
    gl.uniform1f(told.wide, Math.max(LOOK.least, drawUnit / LOOK.across));
    gl.uniform1i(told.places, places);
    gl.uniform1i(told.roleCount, roleRemapCount);
    if (roleRemapCount > 0) {
      gl.uniform3fv(told.roleFrom, roleRemapFrom);
      gl.uniform3fv(told.roleTo, roleRemapTo);
    }
    for (const name in DEPTH) gl.uniform1f(told[name], how[name]);
    gl.uniform1f(told.halo, 0);
  }
  const ribbons = ({ told }, places, n) => {
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 2 * (places + 2), n);
    // (and, if it glows, every ribbon again as its light, added to what is painted; in ink, as
    // the wash that runs out from it)
    if (how.glow > 0) {
      if (activeSurface) gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
      blended(style.blend === 'ink' ? 'ink' : 'light');
      gl.uniform1f(told.halo, 1);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 2 * (places + 2), n);
      if (activeSurface) gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    }
    gl.bindVertexArray(null);
    if (activeSurface) {
      activeSurface.present(lastGround, style, surfaceDirectSmall);
    }
  };

  // ---------------------------------------------------------------
  // GIVEN ROWS OF NUMBERS, from the processor.
  const rows = ribbonOf(FROM_ROWS, ['ways']),
    // (one number for each dot, of each of these: its colour, how big, how seen, how much of it
    // is here, and how long its way is)
    given = gl.createVertexArray(),
    // (the grid of ways: two numbers at each place, across and down)
    waysGrid = gl.createTexture();
  gl.bindVertexArray(given);
  const rowsOf = Object.fromEntries(
    PAINTED.map(name => {
      const at = gl.getAttribLocation(rows.program, name),
        buffer = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 1, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(at, 1);
      return [name, buffer];
    })
  );
  gl.bindVertexArray(null);
  gl.bindTexture(gl.TEXTURE_2D, waysGrid);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  // Optional per-dot focus mask ([0..1] per instance). Defaults to constant 1.0 when unset.
  const focusBuf = gl.createBuffer();
  let focusMask = null;
  let focusUploaded = null;
  const applyFocusAttrib = (prog, vao, n) => {
    const at = gl.getAttribLocation(prog, 'focus');
    if (at < 0) return;
    gl.bindVertexArray(vao);
    if (focusMask && focusMask.length >= n) {
      gl.bindBuffer(gl.ARRAY_BUFFER, focusBuf);
      if (focusUploaded !== focusMask) {
        gl.bufferData(gl.ARRAY_BUFFER, focusMask, gl.DYNAMIC_DRAW);
        focusUploaded = focusMask;
      }
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 1, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(at, 1);
    } else {
      gl.disableVertexAttribArray(at);
      gl.vertexAttrib1f(at, 1.0);
    }
    gl.bindVertexArray(null);
  };

  let rowsOfGrid = 0,
    filled = null;
  function fromRows(s) {
    const d = s.now,
      n = s.n,
      places = s.places,
      numbers = n * places * 2,
      down = Math.max(1, Math.ceil((n * places) / WAYS_ACROSS));
    begun(rows, places);
    for (const name of PAINTED) {
      gl.bindBuffer(gl.ARRAY_BUFFER, rowsOf[name]);
      gl.bufferData(
        gl.ARRAY_BUFFER,
        (rowOf[name] ? rowOf[name](s) : d[name]).subarray(0, n),
        gl.DYNAMIC_DRAW
      );
    }
    applyFocusAttrib(rows.program, given, n);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, waysGrid);
    gl.uniform1i(rows.told.ways, 0);
    // (the grid is as many rows as the ways need; what is past the last way is not read)
    if (down !== rowsOfGrid) {
      rowsOfGrid = down;
      filled = new Float32Array(WAYS_ACROSS * down * 2);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG32F, WAYS_ACROSS, down, 0, gl.RG, gl.FLOAT, null);
    }
    filled.set(s.path.subarray(0, numbers));
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, WAYS_ACROSS, down, gl.RG, gl.FLOAT, filled);
    gl.bindVertexArray(given);
    ribbons(rows, places, n);
  }

  // ---------------------------------------------------------------
  // GIVEN SHEETS, on this painter's card: drawn from where they are. Nothing is brought back to
  // the processor. (The card is made when it is first wanted.)
  let card = null,
    sheets = null,
    corners = null,
    wind = null;
  // (the chances last given to the card, and for how many dots: given again only when another)
  const keyed = { buffer: null, keys: null, n: 0 };
  const cardOf = () => {
    if (!card) {
      card = createCard(gl);
      sheets = ribbonOf(FROM_SHEETS, ['ways', 'longs', 'look', 'sight', 'stands']);
      // (a ribbon's corners are counted off by the card: it is given no numbers of its own, but
      // each dot's own chance, one for each ribbon)
      corners = gl.createVertexArray();
      gl.bindVertexArray(corners);
      const at = gl.getAttribLocation(sheets.program, 'key');
      keyed.buffer = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, keyed.buffer);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 1, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(at, 1);
      gl.bindVertexArray(null);
    }
    return card;
  };
  function fromSheets(s) {
    if (s.ways.across !== WAYS_ACROSS)
      throw new Error('The ways are not as many across as a ribbon reads');
    begun(sheets, s.places);
    [
      ['ways', s.ways.grid],
      ['longs', s.long.grid],
      ['look', s.now.grids[1]],
      ['sight', s.now.grids[2]],
      ['stands', s.now.grids[0]]
    ].forEach(([name, grid], k) => {
      gl.activeTexture(gl.TEXTURE0 + k);
      gl.bindTexture(gl.TEXTURE_2D, grid);
      gl.uniform1i(sheets.told[name], k);
    });
    const keys = keysOf(s);
    if (keyed.keys !== keys || keyed.n !== s.n) {
      [keyed.keys, keyed.n] = [keys, s.n];
      gl.bindBuffer(gl.ARRAY_BUFFER, keyed.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, keys.subarray(0, s.n), gl.DYNAMIC_DRAW);
    }
    applyFocusAttrib(sheets.program, corners, s.n);
    gl.bindVertexArray(corners);
    ribbons(sheets, s.places, s.n);
  }

  return {
    // (what it is given says which it is: ways on the card, or a path of numbers)
    paint: s => (s.ways ? fromSheets(s) : fromRows(s)),
    strokes: told => cardOf().strokes(told),
    focus(mask) {
      focusMask = mask && mask.length > 0 ? mask : null;
      focusUploaded = null;
      fresh = true;
    },
    setClock(seconds) {
      clockSeconds = Number.isFinite(seconds) ? seconds : 0;
    },
    setBackplates(list) {
      backplates.set(list);
      fresh = true;
    },
    setBackplateState(stateMap) {
      backplates.setState(stateMap);
      fresh = true;
    },
    dispose() {
      painterly.dispose();
      impasto.dispose();
      backplates.dispose();
      if (sharedPaperTex) {
        gl.deleteTexture(sharedPaperTex);
        sharedPaperTex = null;
      }
      gl.deleteProgram(coat.program);
      gl.deleteVertexArray(coat.corners);
      gl.deleteProgram(rows.program);
      gl.deleteVertexArray(given);
      for (const buf of Object.values(rowsOf)) gl.deleteBuffer(buf);
      gl.deleteTexture(waysGrid);
      gl.deleteBuffer(focusBuf);
      if (sheets) gl.deleteProgram(sheets.program);
      if (corners) gl.deleteVertexArray(corners);
      if (keyed.buffer) gl.deleteBuffer(keyed.buffer);
      wind?.dispose();
      activeSurface = null;
    },
    // HOW DEPTH IS SEEN MAY BE TURNED WHILE IT PLAYS, by name: heard at the next painting.
    set: turnedBy(
      'A painter',
      Object.fromEntries(Object.keys(DEPTH).map(name => [name, to => (how[name] = asDepth(to, name))]))
    ),
    get settings() {
      return { ...how };
    },
    // IT MAY BE TOLD ANOTHER STYLE WHILE IT PLAYS (styles.js): by name, or as its words. How depth
    // is seen, and how it glows, are the style's too, and are turned to what it says.
    wear(another) {
      const prev = style;
      style = styleOf(another, 'The style of a painter');
      for (const name in DEPTH) how[name] = asDepth(style[name], name);
      const keepPainterly =
        prev.painterly > 0.001 &&
        style.painterly > 0.001 &&
        prev.brushScale === style.brushScale &&
        prev.framed === style.framed &&
        prev.accumulate === style.accumulate &&
        prev.depthBrush === style.depthBrush &&
        prev.flowOrient === style.flowOrient &&
        prev.pigmentMix === style.pigmentMix &&
        prev.ground[0] === style.ground[0] &&
        prev.ground[1] === style.ground[1] &&
        prev.ground[2] === style.ground[2];
      if (!keepPainterly) {
        fresh = true;
        painterly.reset();
      }
    },
    get style() {
      return { ...style };
    },
    setRoleRemaps(pairs) {
      const list = Array.isArray(pairs) ? pairs.slice(0, 8) : [];
      roleRemapCount = list.length;
      for (let i = 0; i < list.length; i++) {
        const [fromRgb, toRgb] = list[i];
        roleRemapFrom[i * 3] = fromRgb[0];
        roleRemapFrom[i * 3 + 1] = fromRgb[1];
        roleRemapFrom[i * 3 + 2] = fromRgb[2];
        roleRemapTo[i * 3] = toRgb[0];
        roleRemapTo[i * 3 + 1] = toRgb[1];
        roleRemapTo[i * 3 + 2] = toRgb[2];
      }
      fresh = true;
      painterly.reset();
    },
    setTransparent(enabled) {
      transparentGround = Boolean(enabled);
      fresh = true;
      painterly.reset();
    },
    get card() {
      return cardOf();
    },
    get wind() {
      return (wind ??= createCardWind(gl));
    }
  };
}

export { strokePainter };
