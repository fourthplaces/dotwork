/* ============================================================
   A CHANGE, WORKED OUT ON THE GRAPHICS CARD

   The pass for a change: where each of its dots is at a tick, between the two things it goes between. The sum is
   the engine's own, said again for the card: where each end of a row stands, which dot it is, how seen each end is
   (change-at.js, "twoEnds"), and how far along its way a dot is, by its ease, drawn toward its river (line.js). One
   thing is not said again but handed over: the ease, as numbers along its curve (see EASE_STEPS). The
   processor's is the one that is right, and a page holds this against it (checks/card-change-test.html).

   What it works out from, a change says itself ("made": dots.js).
   ============================================================ */
import { ACROSS, HEAD, REACH, fine } from './sheets.js';
import { listed } from './made.js';
import { SOONEST, AIR_TAKES, AIR_LETS_GO, AIR_WAVES_MOST, easeOfWay } from './line.js';
import { PAGE } from './page.js';
import { standsAt, sameTurn } from './standing.js';

// THE SUM FOR A CHANGE (what it says again is at the top of this file). One dot to each row;
// each reads its two scenes' sheets.
const ASIDES_ACROSS = 1024,
  // (an ease may be any function, and the card cannot be given a function: it is given the ease
  // as so many numbers along its curve, and goes straight between one and the next. So an ease
  // is followed to within one part in so many of a dot's own time)
  EASE_STEPS = 65536,
  EASE_ACROSS = 2048,
  PLACES_MOST = 32,
  // (how many waves the air of a change may be made of: line.js)
  AIR_MOST = AIR_WAVES_MOST,
  // (how many cells across the grid of an end's standings is: two cells to a standing)
  STANDS_ACROSS = 64,
  // (what a row's kind is said as, more, if it grows out of its own thing or is carried apart)
  GROWN = 8,
  CARRY_STEP = 16;
// WHAT EVERY SUM ON THE CARD FOR A DOT ON ITS WAY SAYS THE SAME (this pass, and card-wind.js).
// HOW FAR ALONG ITS WAY a dot is: by its time, and its ease, read between the numbers along its
// curve ("easeTable", a grid EASE_ACROSS across).
const EASED = `
  uniform highp sampler2D ease;
  float eased(float gone) {
    float f = gone * ${EASE_STEPS}.0;
    int k = min(${EASE_STEPS - 1}, int(floor(f)));
    float a = texelFetch(ease, ivec2(k % ${EASE_ACROSS}, k / ${EASE_ACROSS}), 0).r;
    float b = texelFetch(ease, ivec2((k + 1) % ${EASE_ACROSS}, (k + 1) / ${EASE_ACROSS}), 0).r;
    return a + (b - a) * (f - float(k));
  }
  float shareOf(float since, float wait, float takes, float rest) {
    float gone = (since - wait - rest) / max(${fine(SOONEST)}, takes - 2.0 * rest);
    return gone <= 0.0 ? 0.0 : gone >= 1.0 ? 1.0 : eased(gone);
  }`;
// HOW A ROW CARRIED APART FADES (change-at.js, "changeAt"): how much of it is seen (x), how dark
// it has gone (y), and how much of its size it keeps (z).
const CARRIED = `
  float smooth_(float t) { return t * t * (3.0 - 2.0 * t); }
  vec3 carriedFade(float share, bool leaves, bool inSpot) {
    float u = leaves ? share : 1.0 - share;
    float dark = inSpot ? smooth_(clamp(u / 0.92, 0.0, 1.0))
      : leaves ? smooth_(clamp((u - 0.08) / 0.46, 0.0, 1.0))
      : smooth_(clamp((u - 0.02) / 0.44, 0.0, 1.0));
    float vis = inSpot ? 1.0 - smooth_(clamp((u - 0.86) / 0.14, 0.0, 1.0))
      : leaves ? 1.0 - smooth_(clamp((u - 0.52) / 0.18, 0.0, 1.0))
      : 1.0 - smooth_(clamp((u - 0.46) / 0.14, 0.0, 1.0));
    return vec3(vis, dark, 1.0 - (inSpot ? 0.35 : 0.48) * dark);
  }`;
// (the numbers along the curve of a way's ease, as "eased" reads them)
function easeTable(made) {
  const ease = easeOfWay(made);
  return Float32Array.from({ length: EASE_STEPS + 1 }, (_, k) => ease(k / EASE_STEPS));
}
const CHANGE = `${HEAD}
  /* rows: which row it is of the scene left, and of the scene come to; which kind of dot.
     names: which dot each of those rows held at the tap; and the brush its row of the scene
            left had then.
     times: when it sets out, how long it takes, how long it rests at each end. */
  in vec3 rows;
  in vec3 names;
  in vec3 times;
  /* stands: which standing carries its row at each end, if it goes round (line.js, "rounded");
     if it does not, none (-1). */
  in vec2 stands;
  /* drift: how far the end it does not have is from the end it has: a dot that only goes, or
     only comes (change-at.js, "drifted"). */
  in vec2 drift;
  /* sweep: how far round the whirl it is carried, if a whirl carries it (line.js, "whirledAt");
     none, and it goes as any dot. */
  in float sweep;
  /* since: how many ticks since the tap. early: it is asked about a tick before the tap.
     arrived: every dot has arrived. shows: how much of a dot that changes place is seen on its
     way.
     places: at how many places a dot is drawn toward its river.
     brush: how far back the stroke of a dot that travels reaches, in ticks. */
  /* base: the row its first row is written at, in what it is given to write into. */
  uniform ivec2 sheet;
  uniform int base;
  uniform highp usampler2D fromPlace, fromLook, fromSight, toPlace, toLook, toSight;
  uniform sampler2D asides;
  ${EASED}
  /* standsA, standsB: each end's standings, two cells to each: which way it is turned (four
     numbers); and where its middle is at the tick, and how many times deeper its scene is. */
  uniform sampler2D standsA, standsB;
  uniform int places, same, turned, became, goes, comes;
  uniform float since, shows, brush;
  uniform bool early, arrived;
  /* THE AIR IT GOES THROUGH (change.js, "airOf"): how many waves it is, none if it is still;
     and each wave: how quickly its crests come across, down and in time, and where it begins;
     and how far it pushes, across and down. */
  /* whirl: where the middle of the whirl is, and the least a dot counts as being out. */
  uniform vec3 whirl;
  uniform int airs;
  uniform vec4 airWaves[${AIR_MOST}];
  uniform vec2 airPush[${AIR_MOST}];
  /* fromWays, toWays: its two ends' own ways, a row's places one after another, so many across.
     And a dot's reach, as every sum that is asked for ways is told it (sheets.js, REACH). */
  uniform int waysAcross;
  uniform highp usampler2D fromWays, toWays;
  ${REACH}
  flat out uvec4 place_, look_, sight_;

  vec4 cellOf(highp usampler2D grid, int row) {
    if (row < 0) return vec4(0.0);
    return uintBitsToFloat(texelFetch(grid, ivec2(row % ${ACROSS}, row / ${ACROSS}), 0));
  }
  /* where an end's dot was at this place of its way */
  vec2 wayOf(highp usampler2D grid, int row) {
    if (row < 0) return vec2(0.0);
    int at = row * ofWay + PLACE;
    return uintBitsToFloat(texelFetch(grid, ivec2(at % waysAcross, at / waysAcross), 0)).xy;
  }
  vec4 standOf(sampler2D grid, int cell) {
    return texelFetch(grid, ivec2(cell % ${STANDS_ACROSS}, cell / ${STANDS_ACROSS}), 0);
  }
  /* a place, turned by a turn; and so far from one turn to another, the short way round
     (standing.js, "turned", "turnBetween") */
  vec3 turnedBy(vec4 q, vec3 v) {
    vec3 t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
  }
  vec4 turnBetween(vec4 qa, vec4 qb, float share) {
    float d = dot(qa, qb);
    float way = d < 0.0 ? -1.0 : 1.0;
    d = min(1.0, d * way);
    float angle = acos(d), sine = sin(angle);
    /* (two turns all but alike: straight between them is as good, and divides by nothing) */
    vec2 f = sine < 0.0001
      ? vec2(1.0 - share, share)
      : vec2(sin((1.0 - share) * angle), sin(share * angle)) / sine;
    return f.x * qa + way * f.y * qb;
  }
  ${CARRIED}
  /* how long a row's dot has been, from how long the dot whose name it has has been: a dot that
     only comes was no dot before the tap (change-at.js, "beenAs") */
  float beenAs(int kind, float been) { return kind == comes ? min(been, since) : been; }
  /* from a toward b, by so much at the most (change-at.js, "toward") */
  float toward(float a, float b, float by) { return a < b ? min(b, a + by) : max(b, a - by); }
  /* THE CARD'S OWN SINES ARE NOT NEAR ENOUGH (some give a sine to a ten-thousandth, and a dot
     far out on a whirl is then a thousandth of the page off). So a sine and its cosine are
     worked out here: the nearest quarter turn is taken off, and what is left (never more than an
     eighth of a turn) is summed as its series, to a hundred-millionth. And which way a place
     lies, the same way: an arc's series, on what is left when an eighth turn is taken off. */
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
  float lies(float y, float x) {
    float ax = abs(x), ay = abs(y), most = max(ax, ay);
    float t = most > 0.0 ? min(ax, ay) / most : 0.0, from = 0.0;
    if (t > 0.41421356) {
      t = (t - 1.0) / (t + 1.0);
      from = TAU / 8.0;
    }
    float t2 = t * t;
    float a = from + t * (1.0 + t2 * (-1.0 / 3.0 + t2 * (1.0 / 5.0 + t2 * (-1.0 / 7.0
      + t2 * (1.0 / 9.0 + t2 * (-1.0 / 11.0 + t2 / 13.0))))));
    if (ay > ax) a = TAU / 4.0 - a;
    if (x < 0.0) a = TAU / 2.0 - a;
    return y < 0.0 ? -a : a;
  }

  void main() {
    int a = int(rows.x), b = int(rows.y), flags = int(rows.z);
    /* (rows grown of their own thing, or carried apart, pack flags into rows.z) */
    int carry = flags / ${CARRY_STEP};
    flags -= carry * ${CARRY_STEP};
    bool grown = flags >= ${GROWN};
    int kind = grown ? flags - ${GROWN} : flags;
    vec4 placeA = cellOf(fromPlace, a), placeB = cellOf(toPlace, b);
    /* HOW LONG BEFORE NOW THIS PLACE OF ITS WAY IS, in ticks (card-scene.js, "ago"). Each end is
       where its own dot was then, its carrying held as now: the end says that itself. Which dot
       a row holds, and how it looks, are as now. */
    float before = ticksAgo(base + DOT);
    placeA.xy = wayOf(fromWays, a);
    placeB.xy = wayOf(toWays, b);
    vec4 sightA = cellOf(fromSight, a), sightB = cellOf(toSight, b);
    vec4 lookA = cellOf(fromLook, a), lookB = cellOf(toLook, b);
    vec4 place, look, sight;
    if (arrived) {
      /* every row is only its place in the scene come to */
      place = b >= 0 ? placeB : vec4(0.0, 0.0, 0.0, -1.0);
      look = lookB;
      sight = sightB;
      /* (how long it has been: as long as its place's dot) */
      sight.w = beenAs(kind, sight.w);
    } else {
      /* whether its place in each scene holds its dot: the same dot in both scenes, whatever dot
         its place holds; any other, only the dot its place held at the tap */
      bool itsA = a >= 0 && placeA.w >= 0.0 && (kind == same || placeA.w == names.x);
      bool holdsA = itsA && sightA.x > 0.0;
      bool holdsB = b >= 0 && sightB.x > 0.0;
      /* an end stands on its own place if that has its dot, seen or not; if not, on the other
         end's, unseen (change-at.js, "standsOn") */
      bool ownA = itsA || b < 0, ownB = b >= 0 || a < 0;
      vec3 atA = ownA ? placeA.xyz : placeB.xyz, atB = ownB ? placeB.xyz : placeA.xyz;
      /* (the end it does not have is a way off on the wind) */
      if (kind == goes) atB.xy += drift;
      if (kind == comes) atA.xy += drift;
      vec4 lookOfA = ownA ? lookA : lookB, lookOfB = ownB ? lookB : lookA;
      vec2 seenA = ownA ? sightA.xy : sightB.xy, seenB = ownB ? sightB.xy : sightA.xy;
      if (!holdsA) seenA.x = 0.0;
      if (!holdsB) seenB.x = 0.0;
      float wait = times.x, takes = times.y, rest = times.z;
      if (shows < 1.0 && kind == became) {
        /* a dot that changes place lets go of its old place where it is, and comes up where it
           lands */
        float own = since - wait;
        float gone = rest > 0.0
          ? (own <= 0.0 ? 0.0 : own >= rest ? 1.0 : smooth_(own / rest))
          : (own > 0.0 ? 1.0 : 0.0);
        float come = rest > 0.0
          ? (own >= takes ? 1.0
            : own <= takes - rest ? 0.0 : smooth_((own - takes + rest) / rest))
          : (own >= takes ? 1.0 : 0.0);
        seenA.x *= 1.0 + (shows - 1.0) * gone;
        seenB.x *= shows + (1.0 - shows) * come;
      }
      /* which dot the row holds */
      bool travels = kind == turned || kind == became;
      float name = -1.0;
      /* and how long it has been that dot (change-at.js, "whichDot"): a dot that travels is
         one dot from before the tap to after the window, the dot it set out as; any other, the
         dot whose name it has; and a dot that only comes was no dot before the tap */
      float been = 0.0;
      if (travels ? !itsA : (early && kind == comes)) name = -1.0;
      else if (early && travels) {
        name = names.y;
        been = sightA.w;
      } else if (holdsB) {
        name = placeB.w;
        been = beenAs(kind, travels && placeB.w == names.y ? sightA.w : sightB.w);
      } else if (itsA) {
        name = placeA.w;
        been = sightA.w;
      }

      /* how far along its way it is, by its ease */
      /* (a dot that leaves its thing for another, or moves apart as a particle: how far along
         it is, is its own, and read at its own moment. Any other is carried across: read now.) */
      float sinceOwn = (kind == became || carry > 0) ? since - before : since;
      float share = shareOf(sinceOwn, wait, takes, rest);
      vec3 at = share <= 0.0 ? atA : share >= 1.0 ? atB : atA + (atB - atA) * share;
      /* A THING TURNED ANOTHER WAY AT THE ONE END THAN AT THE OTHER GOES ROUND (line.js,
         "rounded"): its middle goes straight, its turn the short way round, and where the dot
         is from its middle, before the turn, straight. */
      if (share > 0.0 && share < 1.0 && stands.x >= 0.0 && ownA && ownB) {
        int sa = int(stands.x) * 2, sb = int(stands.y) * 2;
        vec4 qa = standOf(standsA, sa), ma = standOf(standsA, sa + 1);
        vec4 qb = standOf(standsB, sb), mb = standOf(standsB, sb + 1);
        vec3 va = atA - ma.xyz, vb = atB - mb.xyz;
        va.z /= ma.w;
        vb.z /= mb.w;
        va = turnedBy(vec4(qa.xyz, -qa.w), va);
        vb = turnedBy(vec4(qb.xyz, -qb.w), vb);
        vec3 v = turnedBy(turnBetween(qa, qb, share), va + (vb - va) * share);
        v.z *= ma.w + (mb.w - ma.w) * share;
        at = ma.xyz + (mb.xyz - ma.xyz) * share + v;
      }
      /* and drawn toward each place of its river: the line used on itself so many times over */
      bool aside = !grown && (kind == comes || (itsA && (kind == became || kind == goes)));
      if (share > 0.0 && share < 1.0 && aside) {
        float down[${PLACES_MOST + 2}];
        down[0] = 1.0;
        for (int q = 1; q <= places + 1; q++) down[q] = down[q - 1] * (1.0 - share);
        float up = 1.0, ways = 1.0;
        for (int j = 0; j < places; j++) {
          ways = ways * float(places + 1 - j) / float(j + 1);
          up *= share;
          int cell = DOT * places + j;
          ivec2 where_ = ivec2(cell % ${ASIDES_ACROSS}, cell / ${ASIDES_ACROSS});
          vec2 aside = texelFetch(asides, where_, 0).rg;
          at.xy += aside * (ways * up * down[places - j]);
        }
      }
      /* or carried round a whirl: how far out it is goes straight, and how far round by how
         much turning it has done (line.js, "whirledAt") */
      if (sweep != 0.0 && share > 0.0 && share < 1.0 && aside) {
        vec2 va = atA.xy - whirl.xy, vb = atB.xy - whirl.xy;
        float ra = length(va), rb = length(vb);
        vec2 swept = sines(sweep);
        float c = swept.x, s = swept.y;
        vec2 u = ra > 0.0 ? va / ra
          : rb > 0.0 ? vec2(vb.x * c + vb.y * s, vb.y * c - vb.x * s) / rb : vec2(1.0, 0.0);
        vec2 w = vec2(u.x * c - u.y * s, u.x * s + u.y * c);
        float off = rb > 0.0 ? lies(w.x * vb.y - w.y * vb.x, w.x * vb.x + w.y * vb.y) : 0.0;
        float fa = max(ra, whirl.z), fb = max(rb, whirl.z);
        float round_ = (sweep + off) * ((share * fb) / (fa + (fb - fa) * share));
        vec2 gone_ = sines(round_);
        float rc = gone_.x, rs = gone_.y;
        at.xy = whirl.xy
          + (ra + (rb - ra) * share) * vec2(u.x * rc - u.y * rs, u.x * rs + u.y * rc);
      }
      /* and pushed aside by the air it goes through, where it is and at its own tick: taken
         hold of as it leaves, let go as it lands (line.js, "stirred"). */
      if (airs > 0 && share > 0.0 && share < 1.0 && aside && carry != 3) {
        float held = smooth_(min(1.0, share / ${fine(AIR_TAKES)}))
          * smooth_(min(1.0, (1.0 - share) / ${fine(AIR_LETS_GO)}));
        vec2 here = at.xy, pushed = vec2(0.0);
        for (int m = 0; m < airs; m++) {
          vec4 wave = airWaves[m];
          float crest = wave.x * here.x + wave.y * here.y + wave.z * sinceOwn + wave.w;
          pushed += airPush[m] * sines(crest).x;
        }
        at.xy += pushed * held;
      }
      place = vec4(at, name);
      look = share <= 0.0 ? lookOfA : share >= 1.0 ? lookOfB : lookOfA + (lookOfB - lookOfA) * share;
      vec2 seen = share <= 0.0 ? seenA : share >= 1.0 ? seenB : seenA + (seenB - seenA) * share;
      if (carry > 0 && (kind == goes || kind == comes)) {
        vec3 fade = carriedFade(share, kind == goes, carry == 3);
        float dark = fade.y;
        vec4 srcLook = kind == goes ? lookOfA : lookOfB;
        float srcSeen = kind == goes ? seenA.x : seenB.x;
        vec3 bg = vec3(${PAGE.colour.map(fine).join(', ')});
        vec3 rel = clamp((srcLook.rgb - bg) / max(vec3(1.0), vec3(255.0) - bg), 0.0, 1.0);
        vec3 crushed = pow(max(rel, vec3(1e-5)), vec3(1.0 + 3.2 * dark)) * step(vec3(1e-5), rel);
        look = vec4(
          bg + (vec3(255.0) - bg) * crushed * (1.0 - dark),
          srcLook.w * fade.z
        );
        seen.x = srcSeen * fade.x;
      }
      /* its brush: that of its two ends, as every number of a dot */
      float ofA = ownA ? sightA.z : sightB.z, ofB = ownB ? sightB.z : sightA.z;
      float brushNow = share <= 0.0 ? ofA : share >= 1.0 ? ofB : ofA + (ofB - ofA) * share;
      sight = vec4(seen, brushNow, been);
    }
    /* A DOT THAT TRAVELS: its brush goes toward its target by a tick a tick. Toward the
       change's own while it is on its way, from what its place had at the tap; and toward what
       its new place has, once it has landed (change-at.js, "travellingBrush"). */
    if (kind == became && a >= 0 && b >= 0) {
      float sets = times.x + times.z, lands = times.x + times.y - times.z;
      /* (before it sets out it has what its place gives it now, as above. Once it has landed
         it is the dot that travelled only while its place still holds that dot) */
      if (since >= sets && since < lands) sight.z = toward(names.z, brush, since - sets);
      else if (since >= lands)
        sight.z = placeB.w == names.y
          ? toward(toward(names.z, brush, lands - sets), sightB.z, since - lands)
          : sightB.z;
    } else if (carry == 1) {
      float sets = times.x, lands = times.x + times.y;
      if (kind == goes && a >= 0 && since >= sets)
        sight.z = toward(names.z, brush, since - sets);
      else if (kind == comes && b >= 0) {
        if (since < lands) sight.z = brush;
        else sight.z = placeB.w == names.y ? toward(brush, sightB.z, since - lands) : sightB.z;
      }
    }
    place_ = floatBitsToUint(place);
    look_ = floatBitsToUint(look);
    sight_ = floatBitsToUint(sight);
    int at = (base + DOT) * ofWay + PLACE;
    vec2 cell = vec2(at % sheet.x, at / sheet.x) + 0.5;
    gl_Position = vec4(cell / vec2(sheet) * 2.0 - 1.0, 0.0, 1.0);
    gl_PointSize = 1.0;
  }`;
// ---------------------------------------------------------------

// HOW A THING'S DOTS ARE CARRIED, read from what it is made of (dots.js, "carried"): for each
// row, which standing carries it; which way each standing is turned; and each standing's frame,
// with the picture whose it is. A picture says it of its holdings, and a thing made of things if
// every one of them does: their standings end to end. Anything else says nothing.
function carriedOf(thing) {
  const made = thing.made || {};
  if (made.top && made.by && made.top.carried)
    return {
      by: made.by,
      turns: made.top.carried.turns,
      frames: made.top.holdings().map(holding => ({ frame: holding.frame, made }))
    };
  if (!made.things) return null;
  const all = made.things.map(carriedOf);
  if (!all.every(Boolean)) return null;
  const n = made.things.reduce((rows, child) => rows + child.n, 0),
    by = new Int32Array(n).fill(-1);
  let count = 0;
  all.forEach((its, k) => {
    for (let i = 0; i < made.things[k].n; i++)
      by[made.firstRow[k] + i] = its.by[i] < 0 ? -1 : count + its.by[i];
    count += its.frames.length;
  });
  return {
    by,
    turns: Float64Array.from(all.flatMap(its => [...its.turns])),
    frames: all.flatMap(its => its.frames)
  };
}
// AN END'S STANDINGS AT A TICK, as the numbers the card is given: two cells to each (above).
const STOOD = { by: new Float64Array(9), about: [0, 0, 0] };
function standsNow(carried, tick) {
  const cells = new Float32Array(carried.frames.length * 8);
  carried.frames.forEach(({ frame, made }, k) => {
    const { about } = standsAt(frame, tick / made.rate, made.motion ?? 1, STOOD);
    cells.set(carried.turns.subarray(k * 5, k * 5 + 4), k * 8);
    cells.set([about[0], about[1], about[2], carried.turns[k * 5 + 4]], k * 8 + 4);
  });
  return cells;
}

// A CHANGE ON A CARD. "kit": what a pass is made with (sheets.js). It gives
// changing(change, of): a change on the card, from a change of the engine; "of" gives a thing
// on the card (card.js), and its two ends are asked of it. IT WRITES ITS ROWS WHERE IT IS TOLD,
// as a scene and a thing made of things do (sheets.js, "writing"): so it may be held by another
// thing, and is kept and let go as they are.
function changeOn(kit) {
  const { gl, sumOf, writing, gridOf, gridFor, rowsOf, reading, asked, into, letGo } = kit,
    changes = sumOf(CHANGE),
    // (for a change asked only where its dots are now: it reads nobody's reach, and is given this)
    noReach = gridFor(1, 1).grid;

  // A CHANGE ON THE CARD, from a change of the engine and its two ends on the card.
  function changing(change, of) {
    const made = listed('change', change.made, 'A change'),
      n = change.n,
      K = made.asides.x.length,
      rows = new Float32Array(n * 3),
      names = new Float32Array(n * 3),
      times = new Float32Array(n * 3),
      stands = new Float32Array(n * 2).fill(-1),
      drifts = Float32Array.from({ length: n * 2 }, (_, k) => made.drift[k % 2 ? 'y' : 'x'][k >> 1]),
      sweeps = made.whirl ? made.whirl.sweep : new Float32Array(n),
      // (how each end's dots are carried, if it says: so what is turned another way goes round)
      carriedA = carriedOf(change.from),
      carriedB = carriedOf(change.to),
      keeps = ['same', 'turned'].map(name => made.kinds.indexOf(name)),
      asides = new Float32Array(n * K * 2),
      // (which row of the change each row of each end is: each is one, or none)
      backA = new Float32Array(change.from.n).fill(-1),
      backB = new Float32Array(change.to.n).fill(-1);
    let goesRound = false;
    // (refused before anything is made on the card: so a refusal leaves nothing there)
    if (K > PLACES_MOST)
      throw new Error('A change is drawn toward more places than the card has room for');
    for (let i = 0; i < n; i++) {
      const a = made.fromRow[i],
        b = made.toRow[i],
        carry = made.carry ? made.carry[i] : 0;
      rows.set(
        [a, b, made.kind[i] + (made.grown && made.grown[i] ? GROWN : 0) + carry * CARRY_STEP],
        i * 3
      );
      if (a >= 0) backA[a] = i;
      if (b >= 0) backB[b] = i;
      names.set(
        [a >= 0 ? made.idA[a] : -1, b >= 0 ? made.idB[b] : -1, a >= 0 ? made.brushAtTap[a] : 0],
        i * 3
      );
      times.set([made.wait[i], made.takes[i], made.rests[i]], i * 3);
      // (THE ROWS THAT GO ROUND: change-at.js, "goesRound")
      if (carriedA && carriedB && a >= 0 && b >= 0 && keeps.includes(made.kind[i])) {
        const [sa, sb] = [carriedA.by[a], carriedB.by[b]];
        if (sa >= 0 && sb >= 0 && !sameTurn(carriedA.turns, sa * 5, carriedB.turns, sb * 5)) {
          stands.set([sa, sb], i * 2);
          goesRound = true;
        }
      }
      for (let j = 0; j < K; j++)
        asides.set([made.asides.x[j][i], made.asides.y[j][i]], (i * K + j) * 2);
    }
    const given = rowsOf(changes, [
        ['rows', rows, 3],
        ['names', names, 3],
        ['times', times, 3],
        ['stands', stands, 2],
        ['drift', drifts, 2],
        ['sweep', sweeps, 1]
      ]),
      drawnTo = gridOf(asides, ASIDES_ACROSS, 2),
      numberOf = name => made.kinds.indexOf(name);
    // (its ease, as a row of numbers along its curve: made again when the change is retold)
    let eases = null,
      told = NaN,
      // (where its ends' standings are at the tick: told again at each asking)
      stoodA = null,
      stoodB = null;
    // ITS SUM, ASKED: into a sheet (where its dots are now), or into a grid of ways ("way": at
    // how many places, and by whose reach; with its two ends' own ways). From the row "base".
    function worked(sheet, base, tick, P, Q, arrived, way) {
      const { at } = changes;
      gl.useProgram(changes.program);
      reading(changes, [
        ...[['fromPlace', P.grids[0]], ['fromLook', P.grids[1]], ['fromSight', P.grids[2]]],
        ...[['toPlace', Q.grids[0]], ['toLook', Q.grids[1]], ['toSight', Q.grids[2]]],
        ...[['asides', drawnTo], ['ease', eases]],
        ...[['standsA', stoodA || drawnTo], ['standsB', stoodB || drawnTo]],
        // (asked only where its dots are now, an end's way is the one place its sheet says)
        ...[['fromWays', way ? way.from.grid : P.grids[0]], ['toWays', way ? way.to.grid : Q.grids[0]]],
        ...[['reaches', way ? way.reaches : noReach], ['asks', way && way.asks ? way.asks : drawnTo]]
      ]);
      gl.uniform2i(at('sheet'), sheet.across, sheet.down);
      gl.uniform1i(at('base'), base);
      gl.uniform1i(at('ofWay'), way ? way.places : 1);
      gl.uniform1i(at('waysAcross'), way ? way.to.across : ACROSS);
      gl.uniform1f(at('tail'), way ? way.tail : 0);
      gl.uniform1i(at('mapped'), way && way.asks ? 1 : 0);
      gl.uniform1i(at('places'), K);
      for (const name of ['same', 'turned', 'became', 'goes', 'comes'])
        gl.uniform1i(at(name), numberOf(name));
      gl.uniform1f(at('since'), tick - made.tap);
      gl.uniform1f(at('shows'), made.shows);
      gl.uniform1f(at('brush'), made.brush);
      if (made.whirl) gl.uniform3f(at('whirl'), made.whirl.x, made.whirl.y, made.whirl.least);
      gl.uniform1i(at('airs'), made.air ? made.air.push.length / 2 : 0);
      if (made.air) {
        gl.uniform4fv(at('airWaves'), made.air.waves);
        gl.uniform2fv(at('airPush'), made.air.push);
      }
      gl.uniform1i(at('early'), tick < made.tap ? 1 : 0);
      gl.uniform1i(at('arrived'), arrived ? 1 : 0);
      asked(given, n, way ? way.places : 1);
    }
    function easeNow() {
      if (change.retold === told) return;
      const table = easeTable(made);
      letGo(eases);
      eases = gridOf(table, EASE_ACROSS, 1);
      told = change.retold;
    }
    // (the grids its two ends' ways are written into, and the grids that say whose reach a row
    // of an end has: made when first asked for)
    let waysP = null,
      waysQ = null;
    const handed = new Map();
    // WHOSE REACH EACH ROW OF AN END HAS: that of the row of this change it is, where that row
    // is written ("base") in what whoever asks reads; or, asked with rows of their own
    // ("rowsAsked"), the row that says. A row of an end that is no row of this change has none.
    // BOTH ENDS ARE MAPPED, as the processor maps them (change-at.js, "were"): a row of the
    // change need not be the same row of the scene it left.
    function handedDown(back, base, rowsAsked) {
      const key = [back === backA ? 'a' : 'b', base].join(' ');
      let byRows = handed.get(key);
      if (!byRows) handed.set(key, (byRows = new Map()));
      if (!byRows.has(rowsAsked)) {
        const rows = back.map(mine =>
          mine < 0 ? -1 : rowsAsked ? rowsAsked[base + mine] : base + mine
        );
        byRows.set(rowsAsked, { rows, asks: gridOf(rows, ACROSS, 1) });
      }
      return byRows.get(rowsAsked);
    }
    const everyHanded = () => [...handed.values()].flatMap(byRows => [...byRows.values()]),
      ends = tick => {
        const leaving = change.leaving(tick),
          Q = of(change.to);
        return { leaving, Q, P: leaving ? of(change.from) : Q };
      };
    return writing({
      n,
      // (it works out every one of its rows)
      rows: [{ first: 0, n }],
      // WHAT ITS ANSWER AT A TICK IS WORKED OUT FROM: the tick, how often it has been retold,
      // and what its ends say theirs are (the end it set out from, only while it is leaving).
      told(tick) {
        const { leaving, P, Q } = ends(tick);
        return [tick, change.retold, ...Q.told(tick), ...(leaving ? P.told(tick) : [])];
      },
      // ITS ROWS, WRITTEN WHERE IT IS TOLD: where its dots are now; or EACH DOT'S OWN WAY AT A
      // TICK ("way": card-scene.js). Its two ends are asked for theirs, each row by the reach
      // of the row of this change it is. Until a stroke's length after every dot has arrived, a
      // dot's way may reach back to before it landed: the change says how long ("leaving").
      write(given, base, tick, way) {
        const arrived = !change.leaving(tick, way ? way.tail : 0),
          Q = of(change.to),
          P = arrived ? Q : of(change.from),
          Qnow = Q.fill(tick),
          Pnow = arrived ? Qnow : P.fill(tick);
        let from = null;
        if (way) {
          const cells = Math.max(change.from.n, change.to.n) * way.places;
          if (!waysQ || waysQ.cells !== cells || waysQ.across !== given.across) {
            letGo(waysP, waysQ);
            waysP = gridFor(cells, given.across);
            waysQ = gridFor(cells, given.across);
          }
          Q.way(tick, { ...way, ...handedDown(backB, base, way.rows) }, waysQ);
          if (!arrived) P.way(tick, { ...way, ...handedDown(backA, base, way.rows) }, waysP);
          from = { ...way, from: arrived ? waysQ : waysP, to: waysQ };
        }
        easeNow();
        letGo(stoodA, stoodB);
        stoodA = stoodB = null;
        if (goesRound && !arrived) {
          stoodA = gridOf(standsNow(carriedA, tick), STANDS_ACROSS, 4);
          stoodB = gridOf(standsNow(carriedB, tick), STANDS_ACROSS, 4);
        }
        // (its ends were written meanwhile: what it was given is taken up again)
        into(given.frame, given.across, given.down);
        worked(given, base, tick, Pnow, Qnow, arrived, from);
      },
      // It is no longer wanted: what it kept on the card is given back.
      letGo: () =>
        letGo(
          ...[given, drawnTo, eases, stoodA, stoodB, waysP, waysQ],
          ...everyHanded().map(one => one.asks)
        )
    });
  }

  return changing;
}

export { changeOn, EASED, CARRIED, EASE_ACROSS, easeTable };
