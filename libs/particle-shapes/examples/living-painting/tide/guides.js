// Guides: the hand-composed way of the water in each of the four studies, in 960x720 art pixels.
//   chart(name, art) -> at(x, y, r, g, b) -> { kind, angle, span, lift, z }
// kind: sky, land, sea, face, lip, foam or jet. angle: radians, screen y down. span: full travel in
// pixels at motion 1. lift: change of depth over a mark's life. z: rest depth. Positive is nearer.
// Each study is composed from shapes read off its reference; colour only tells paint apart.

const clamp = (v, lo = 0, hi = 1) => (v > lo ? (v < hi ? v : hi) : lo);
const mix = (a, b, q) => a + (b - a) * q;
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const lumOf = (r, g, b) => r * 0.3 + g * 0.59 + b * 0.11;
const mark = (kind, angle, span, lift, z) => ({ kind, angle, span, lift, z: clamp(z, -1, 1) });

// y along a polyline given as [x, y] pairs with rising x, held flat past either end.
function along(line, x) {
  if (x <= line[0][0]) return line[0][1];
  for (let i = 1; i < line.length; i++) {
    const [bx, by] = line[i];
    if (x <= bx) {
      const [ax, ay] = line[i - 1];
      return mix(ay, by, (x - ax) / (bx - ax));
    }
  }
  return line[line.length - 1][1];
}

// Glass: a hollow barrel curling to the right.
const CREST = [[0, 58], [90, 24], [265, 20], [465, 46], [565, 84], [660, 140], [960, 150]];
const SPILL = [[560, 80], [625, 180], [645, 230], [705, 300], [745, 420], [830, 490], [960, 525]];
const SWELL = [[0, 558], [150, 575], [300, 590], [520, 600], [720, 560], [960, 535]];

function glass(x, y, r, g, b) {
  const lum = lumOf(r, g, b);
  const cream = lum > 178 && b > 135;

  // foreground swell, rolling right
  if (y > along(SWELL, x) + 7 * Math.sin(x * 0.045)) {
    const near = smooth(550, 720, y);
    const angle = 0.3 * Math.sin(x / 46 + y / 27) + 0.06;
    return mark(lum > 160 ? 'foam' : 'sea', angle, mix(38, 66, near), 0.2, mix(0.15, 0.85, near));
  }

  // the broken lip and the white water it throws down on the right
  const front = along(SPILL, x);
  const spill = x > 540 && y < front + 14;
  if (y < along(CREST, x) + (spill ? 0 : 8)) {
    if (r - g > 20 && lum < 232) return mark('sky', 0.04, 7, 0, -1);
    if (cream) return mark('jet', -0.75 + 0.35 * Math.sin(x / 41), x > 480 ? 92 : 62, 0.35, 0.3);
    if (y < along(CREST, x) - 6) return mark('sky', 0.04, 7, 0, -1);
  }
  if (spill && (cream || (x > 700 && lum > 140 && b > 115))) {
    // over the top it runs right, then tumbles steeply down
    const fall = smooth(30, 330, y);
    const angle = mix(0.4, 1.25, fall) + 0.28 * Math.sin(x / 33 + y / 47);
    const curl = 1 - smooth(10, 110, front - y);
    return mark('lip', angle, mix(72, 118, curl), 0.3 + 0.2 * curl, 0.35 + 0.4 * curl);
  }

  // the moving sheet: one directed way round an open C, up-left along the floor, upright at
  // mid height, up-right over the hollow, then curling forward and down into the lip
  const cy = mix(230, 318, smooth(20, 500, x));
  const vx = cy - y;
  const rise = -Math.hypot((580 - x) / 2.4, 55);
  // both bends only act above cy, where the water already runs right, so nothing reverses
  const bend = smooth(540, 680, x) * smooth(20, 100, vx);
  let angle = Math.atan2(mix(rise, 0.6 * Math.max(vx, 0), bend), vx);
  const inside = smooth(540, 640, x) * smooth(-30, 60, front - y) * smooth(0, 60, vx);
  const lipWay = mix(0.4, 1.25, smooth(30, 330, y)) + 0.28 * Math.sin(x / 33 + y / 47);
  angle = mix(angle, lipWay, inside) + 0.05 * Math.sin((x + 2 * y) / 61) + 0.06 * Math.sin((x + y) / 47);
  // the cavern is a ragged diagonal hollow, never a disc: u runs up-left along it, v across
  const u = -0.8 * (x - 578) - 0.6 * (y - 328), v = 0.6 * (x - 578) - 0.8 * (y - 328);
  const throat = Math.hypot(u / 215, v / 112) + 0.13 * Math.sin((x - y) / 37) + 0.08 * Math.sin((x + 2 * y) / 29);
  const open = smooth(0.45, 2.1, throat);
  const cave = 1 - smooth(0.7, 1.9, throat);
  const glow = smooth(130, 215, lum) * open;
  const skirt = smooth(430, 580, y);
  if (lum > 190 && b > 140) return mark('lip', angle, 74, 0.4, 0.45);
  const face = mark(
    'face',
    angle,
    mix(72, 100, open) + 15 * glow,
    mix(-0.12, 0.34, open) + 0.14 * glow,
    mix(-0.55, 0.18, open) + 0.32 * glow + 0.3 * skirt,
  );
  // longer, unevenly broken strokes that follow the curl
  face.long = 1.3 + 0.35 * Math.sin(x / 17 + y / 23) * Math.sin(x / 29 - y / 13) + 0.2 * cave;
  return face;
}

// Sound: a plume flung off a dark headland under a gold moon.
const ROCK = [[510, 585], [610, 450], [655, 439], [770, 340], [800, 333], [960, 402]];

function sound(x, y, r, g, b) {
  const lum = lumOf(r, g, b);
  if (Math.hypot(x - 137, y - 90) < 40) return mark('sky', 0, 0, 0, -1);
  if (x >= 510 && y >= along(ROCK, x) && y <= 635 && (lum < 80 || r > b * 1.12)) {
    return mark('land', 0, 3, 0, mix(0.05, 0.4, smooth(350, 630, y)));
  }

  // out from the impact, lifted, and bending further outward with distance
  const dx = x - 530, dy = y - 503;
  const far = Math.hypot(dx, dy);
  const out = smooth(30, 360, far);
  const burst = Math.atan2(Math.min(dy, 0) - 55 + 45 * out * out, dx * mix(0.55, 1.2, out))
    + 0.12 * Math.sin((x - y) / 39);
  const depth = mix(-0.55, 0.4, smooth(20, 290, far));
  const inPlume = y < 455 ? lum > 74 && x > 290 : lum > 112 && far < 190 && x > 330;
  if (inPlume) {
    const core = far < 165 && lum > 120;
    return mark(core ? 'lip' : 'jet', burst, mix(78, 126, out), mix(0.5, 0.32, out), depth);
  }
  if (y < 455) return mark('sky', 0, 2, 0, -1);

  // moonlight lies flat on the far water
  const near = smooth(455, 720, y);
  if (y < 565 && x < 240 && r > b * 1.05) return mark('sea', 0, 9, 0.02, mix(-0.6, -0.2, near));
  const angle = 0.3 * near * Math.sin(x / 55 + y / 26) + 0.02;
  const froth = lum > 96 && y > 500;
  return mark(
    froth ? 'foam' : 'sea',
    angle,
    mix(20, froth ? 82 : 68, near),
    mix(0.05, froth ? 0.34 : 0.22, near),
    mix(-0.7, 0.85, near),
  );
}

// Lace: surf seen from above, running diagonally down to the beach.
const SHOREWARD = Math.atan2(0.894, 0.447);
const CURLS = [[355, 284], [668, 138]];

function lace(x, y, r, g, b) {
  const lum = lumOf(r, g, b);
  const cream = lum > 180 && g > 182 && r - g < 36 && b > 130;
  const wave = 13 * Math.sin(x / 47) + 7 * Math.sin(x / 19 + 2);
  const back = y + 0.5 * x - 465 - wave;
  const fore = y + 0.45 * x - 703 - wave;
  const rock = x > 710 && y > 510 && b > g * 0.82 && lum < 150;
  const sand = fore > 8 && r > g * 1.08 && !cream;

  if (rock || (fore > 135 && !cream) || (sand && fore > 105)) return mark('land', 0, 3, 0, rock ? 0.35 : 0.05);
  // the thin return wash drains back off the wet sand
  if (sand) return mark('sea', SHOREWARD + Math.PI + 0.18 * Math.sin(x / 37), 18, -0.12, 0.08);

  const shore = smooth(120, 760, y + 0.5 * x);
  const crest = Math.max(Math.exp(-((back / 48) ** 2)), Math.exp(-((fore / 52) ** 2)));
  let angle = SHOREWARD + 0.22 * Math.sin((x - 2 * y) / 73);
  let span = mix(44, 72, shore);
  let curled = 0;
  for (const [cx, cy] of CURLS) {
    const d = Math.hypot(x - cx, y - cy);
    const w = 1 - smooth(25, 95, d);
    if (w <= curled) continue;
    curled = w;
    const tx = -(y - cy) / (d || 1), ty = (x - cx) / (d || 1);
    angle = Math.atan2(mix(Math.sin(angle), ty, w), mix(Math.cos(angle), tx, w));
  }
  span += 26 * curled;

  const z = mix(-0.75, 0.1, shore) + 0.55 * crest + (cream ? 0.08 : 0);
  if (cream) {
    const breaking = crest > 0.4;
    return mark(breaking ? 'lip' : 'foam', angle, breaking ? mix(62, 96, curled) : 46, 0.18 + 0.3 * crest, z);
  }
  if (curled > 0.15) return mark('face', angle, span + 10, 0.42 * curled, z - 0.15 * curled);
  return mark('sea', angle, span, mix(-0.08, 0.36, crest), z);
}

// Breakers: a jade wall rising under a torn ivory crest, a smaller wave before it, rocks and a beach.
const WALL = [[0, 274], [155, 218], [253, 180], [322, 126], [402, 93], [495, 60], [559, 45],
  [637, 69], [690, 209], [826, 235], [960, 270]];
const LIP2 = [[0, 470], [165, 450], [300, 415], [405, 362], [480, 385], [560, 378], [660, 395], [960, 385]];
// the way of the wall by height: up-left from low right, upright, up-right to the light, over
const GESTURE = [[95, 0.15], [150, -0.75], [230, -1.57], [285, -2.25], [345, -2.75]];
// the way of the ivory crest from left to right: climbing, tipping over, spilling
const LIPWAY = [[200, -0.55], [420, -0.35], [520, 0.05], [600, 0.55], [660, 1.1], [720, 0.9], [960, 0.4]];
const ROCKS = [
  [[0, 558], [18, 518], [75, 503], [98, 477], [143, 473], [165, 488], [210, 468], [255, 488],
    [285, 525], [315, 578], [240, 588], [195, 582], [150, 596], [105, 593], [75, 570], [30, 588], [0, 578]],
  [[293, 540], [318, 522], [350, 526], [396, 562], [372, 570], [315, 558]],
  [[458, 537], [478, 521], [515, 519], [545, 537], [510, 546]],
  [[505, 612], [528, 590], [568, 584], [620, 601], [590, 615], [540, 620]],
  [[557, 549], [588, 513], [638, 510], [653, 477], [705, 468], [750, 477], [773, 438], [818, 408],
    [870, 398], [908, 423], [960, 435], [960, 567], [885, 570], [855, 548], [795, 560], [675, 550]],
];
const shore = (x) => 725 - 0.17 * x;
const SEAWARD = Math.atan2(-0.986, -0.168);

// distance outside the rocks, 0 on them
function offRock(x, y) {
  let best = Infinity;
  for (const rock of ROCKS) {
    let inside = false;
    for (let i = 0, j = rock.length - 1; i < rock.length; j = i++) {
      const [ax, ay] = rock[i], [bx, by] = rock[j];
      if (ay > y !== by > y && x < ax + ((y - ay) / (by - ay)) * (bx - ax)) inside = !inside;
    }
    if (inside) return 0;
    best = Math.min(best, toLine(rock, x, y), toLine([rock[rock.length - 1], rock[0]], x, y));
  }
  return best;
}

function breakers(x, y, r, g, b) {
  const lum = lumOf(r, g, b);
  const cream = lum > 170 && b > 135 && r - g < 40;

  if (!cream && offRock(x, y) === 0) return mark('land', 0, 3, 0, mix(0.3, 0.6, smooth(400, 620, y)));
  const beach = y - shore(x);
  if (!cream && (beach > 40 || (beach > 0 && r > g * 1.08))) return mark('land', 0, 3, 0, 0.05);
  // the thin wash drains back off the wet sand
  if (!cream && beach > -90 && r > g * 1.02) {
    return mark('sea', SEAWARD + 0.18 * Math.sin(x / 37), 18, -0.12, 0.1);
  }

  const crest = along(WALL, x);
  if (y < crest) {
    // ragged spindrift torn up and to the right off the crown
    if (cream && x > 180 && x < 760) {
      return mark('jet', -0.75 + 0.3 * Math.sin(x / 41 + y / 29), x > 380 ? 78 : 50, 0.34, 0.3);
    }
    if (r - g > 20 || y < 200) return mark('sky', 0.04, 6, 0, -1);
    return mark('sea', 0.02, 8, 0.02, -0.85);
  }
  if (cream && y < crest + 80) {
    const angle = along(LIPWAY, x) + 0.15 * Math.sin(x / 33 + y / 47);
    return mark('lip', angle, mix(60, 92, smooth(300, 620, x)), 0.42, 0.5);
  }

  const second = along(LIP2, x);
  if (x > 285 && x < 668 && y < Math.min(345, second - 10)) {
    const angle = along(GESTURE, y + 9 * Math.sin(x / 53)) + 0.12 * Math.sin((x + 2 * y) / 41);
    if (cream) return mark('foam', angle, 48, 0.3, 0.3);
    // translucent jade comes forward, the blue-green shadow falls back behind it
    const glow = smooth(70, 150, lum);
    const face = mark('face', angle, mix(68, 94, glow), mix(-0.12, 0.36, glow), mix(-0.55, 0.22, glow));
    face.long = 1.35 + 0.35 * Math.sin(x / 17 + y / 23) * Math.sin(x / 29 - y / 13);
    return face;
  }

  const near = smooth(330, 640, y);
  const ridge = Math.exp(-(((y - second) / 30) ** 2));
  // the green under the second peak climbs into its lip
  if (!cream && x > 250 && x < 540 && y >= second && y < second + 85) {
    return mark('face', -0.95 + 0.35 * Math.sin((x - y) / 39), 50, 0.3, mix(-0.1, 0.35, smooth(75, 150, lum)));
  }
  // the shoulder climbs to the crown, the back of the spill runs down, the near water rolls in
  const upper = y < 345;
  const angle = (upper ? (x < 480 ? -0.55 : 0.4) : -0.22) + 0.2 * Math.sin(x / 46 + y / 27);
  const z = mix(-0.4, 0.65, near) + 0.2 * ridge + (cream ? 0.08 : 0);
  if (cream) {
    const breaking = ridge > 0.35;
    return mark(breaking ? 'lip' : 'foam', angle, breaking ? 56 : 42, 0.18 + 0.24 * ridge, z);
  }
  return mark('sea', angle, mix(44, 58, near), mix(-0.08, 0.24, ridge), z);
}

// Slow secondary swells: whole groups of neighbouring paint moving together, once a loop.
// Every field is a smooth function of home position alone, so all layers under a local crest
// envelope travel together, with no global motion, and the surroundings stretch to fill behind.
// Nothing here may depend on a mark's kind.
//   stir(name) -> at(x, y) -> { sx, sy, rest, parts: [[lag, dx, dy, dz], ...] }
const gauss = (d, radius) => Math.exp(-((d / radius) ** 2));
// held still at the page edges
const page = (x, y) => smooth(0, 50, x) * smooth(0, 50, 960 - x) * smooth(0, 50, y) * smooth(0, 50, 720 - y);

function toLine(line, x, y) {
  let best = Infinity;
  for (let i = 1; i < line.length; i++) {
    const [ax, ay] = line[i - 1], [bx, by] = line[i];
    const vx = bx - ax, vy = by - ay;
    const q = clamp(((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy));
    best = Math.min(best, Math.hypot(x - ax - vx * q, y - ay - vy * q));
  }
  return best;
}

// Glass: the ivory lip sits forward into the opening, and froth rolls off it, peeling down-right.
function glassStir(x, y) {
  const w = gauss(toLine(SPILL, x, y), 78) * page(x, y);
  const uneven = 0.7 + 0.3 * Math.sin(y / 31 + x / 67);
  const lag = y / 310 + 0.08 * Math.sin(x / 43);
  const a = w * uneven;
  return {
    sx: -9.5 * w,
    sy: 3.5 * w,
    rest: 0.4,
    // the peel, then the curl under it a quarter turn later
    parts: [[lag, 8 * a, 10 * a, 0.34 * a], [lag + 0.25, -7 * a, 2 * a, -0.12 * a]],
  };
}

// Sound: three fingers of spray thrown from the impact, each cresting after the last.
const FINGERS = [ // [heading, lift in px, lag]
  [-2.18, 18, 0],
  [-1.62, 23, 0.19],
  [-1.02, 17, 0.4],
];

function soundStir(x, y) {
  const dx = x - 535, dy = y - 510;
  const far = Math.hypot(dx, dy), heading = Math.atan2(dy, dx);
  // signed distance clear of the cliff: it and its foot never move
  const clear = Math.max(along(ROCK, x) - y, y - 635, 510 - x);
  const reach = smooth(40, 250, far) * (1 - smooth(370, 500, far)) * smooth(0, 75, clear) * page(x, y);
  const parts = FINGERS.map(([way, lift, lag]) => {
    const off = Math.atan2(Math.sin(heading - way), Math.cos(heading - way)) / 0.32;
    const w = reach * gauss(off, 1);
    const ux = Math.cos(way), uy = Math.sin(way), bloom = 0.28 * off;
    return [lag + far / 1300, (ux - uy * bloom) * lift * w, (uy + ux * bloom) * lift * w, 0.38 * w];
  });
  return { sx: 0, sy: 0, rest: 0.12, parts };
}

// Lace: two slanted ridges, each running up the shore and drawing back, one behind the other.
function laceStir(x, y) {
  const wave = 13 * Math.sin(x / 47);
  const back = (y + 0.5 * x - 465 - wave) * 0.89;
  const fore = y + 0.45 * x - 703 - wave;
  const rocks = smooth(0, 75, Math.max(710 - x, 510 - y));
  const hold = rocks * (1 - smooth(45, 135, fore)) * page(x, y);
  const parts = [[back, 0, 82], [fore * 0.91, 0.24, 74]].map(([d, lag, radius]) => {
    const w = gauss(d, radius) * hold * (0.85 + 0.15 * Math.sin(x / 83 + lag * 20));
    const fold = 4.5 * Math.sin(x / 53 + lag * 17);
    // mostly along the shoreward normal, a little along the ridge so the foam folds and spreads
    return [lag + x / 2600, (0.447 * 17 + 0.894 * fold) * w, (0.894 * 17 - 0.447 * fold) * w, 0.36 * w];
  });
  return { sx: 0, sy: 0, rest: 0.4, parts };
}

// Breakers: three tips of the crown peel up then over, the small wave lifts, a wash runs the gap.
const TIPS = [ // [x, y, lag]
  [390, 108, 0],
  [500, 72, 0.17],
  [612, 80, 0.36],
];

function breakersStir(x, y) {
  // rocks and beach never move
  const hold = smooth(2, 45, offRock(x, y)) * smooth(0, 40, shore(x) - y) * page(x, y);
  const parts = TIPS.flatMap(([cx, cy, lag]) => {
    const w = gauss(Math.hypot(x - cx, y - cy), 55) * hold;
    return [
      [lag, 3 * w, -11 * w, 0.24 * w],
      [lag + 0.22, 10 * w, 5 * w, 0.12 * w],
    ];
  });
  const small = gauss(toLine(LIP2, x, y), 32) * gauss(x - 405, 130) * hold;
  parts.push([0.52 + x / 2600, 5 * small, -7 * small, 0.26 * small]);
  const wash = gauss(Math.hypot(x - 440, y - 605), 60) * hold;
  parts.push([0.68, 2.5 * wash, 13 * wash, 0.14 * wash]);
  return { sx: 0, sy: 0, rest: 0.3, parts };
}

const STIRS = { Glass: glassStir, Sound: soundStir, Lace: laceStir, Breakers: breakersStir };

export function stir(name) {
  return STIRS[name] || glassStir;
}

const STUDIES = { Glass: glass, Sound: sound, Lace: lace, Breakers: breakers };

// The art is not needed beyond the colour passed to at(): the composition is drawn here.
export function chart(name) {
  return STUDIES[name] || glass;
}
