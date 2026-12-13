/* ============================================================
   THE RIVER SCENE: the book's own dots, composed into one living landscape.

   Pure: no DOM, no canvas. It is handed a book (PS.bookOf, rate 60, budget 25000), takes the
   dots of pictures 1 (the maple), 4 (mountain and hills) and 8 (sky, boat, gull) once, and at
   each asking writes ONE reusable stroke frame ({ n, places, path, keys, long, now }) that any
   stroke painter draws. Design space is 960 x 720 px, y down; a page unit is 400 px.
   ============================================================ */
import { createStrokes } from '../../src/strokes.js';
import { dots } from '../../src/dots.js';
import { riverWind } from './river-wind.js';
import { riverPaint } from './river-paint.js';
import { illustratedMaple } from './illustrated-maple.js';

// THE GOUACHE PALETTES of the two illustrated studies: [mix, dark r g b, light r g b] by what a dab
// is; three hills far to near; and the boat's [hull, sail, the rest].
const GOUACHE = {
  // (1960s, on faded cream: apricot sky, ivory cloud, stormy teal to pale stone, sage and olive)
  book: {
    sky: [0.9, 224, 158, 94, 251, 218, 158],
    cloud: [0.9, 202, 150, 88, 255, 248, 228],
    peak: [0.8, 52, 92, 98, 214, 204, 180],
    water: [0.7, 58, 104, 108, 238, 206, 150],
    hill: [
      [0.75, 96, 122, 100, 178, 186, 140],
      [0.75, 83, 104, 75, 164, 166, 109],
      [0.75, 70, 86, 50, 150, 146, 78]
    ],
    sail: [206, 66, 38, 232, 160, 44, 34, 48, 84]
  },
  // (1970s, on dusky petrol: honey twilight, dusty blue water, rust and ochre)
  dusk: {
    sky: [0.6, 30, 56, 70, 150, 128, 104],
    cloud: [0.7, 150, 96, 70, 226, 170, 110],
    peak: [0.7, 28, 52, 64, 150, 140, 130],
    water: [0.7, 38, 66, 84, 206, 160, 104],
    hill: [
      [0.7, 40, 70, 80, 120, 140, 136],
      [0.7, 59, 62, 60, 155, 140, 103],
      [0.7, 78, 54, 40, 190, 140, 70]
    ],
    sail: [176, 78, 44, 210, 150, 62, 26, 50, 62]
  }
};

const PLACES = 3,
  TICK = 75,
  // (the wind, cached once a frame on a grid of 40 px cells)
  CELL = 40,
  GW = 25,
  GH = 19;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  hash = (i, s) => {
    const v = Math.sin(i * 12.9898 + s * 78.233) * 43758.5453;
    return v - Math.floor(v);
  };

// maple (optional): job.maple of maple-study.mjs, an illustrated maple in place of the book's own.
export function riverScene(book, maple) {
  const CAP = maple ? 80000 : 60000,
    PAL = maple ? GOUACHE[maple.book ? 'book' : 'dusk'] : null,
    BOOK = !!(maple && maple.book),
    // (the sky is one wrapping field, -200..1160, so what leaves on the right returns on the left)
    SKY_SPAN = 1360,
    CLOUD_X = [160, 540, 842],
    CLOUD_Y = [100, 152, 122],
    paintIllustration = maple ? illustratedMaple(maple) : null,
    wind = riverWind(maple ? maple.homes : undefined),
    water = riverPaint(),
    strokes = createStrokes({ tail: 6 });

  // ------------------------------------------------------------ THE SOURCE DOTS, taken once
  // Every dot of a picture that "keep" says yes to: its place, depth, colour, size, how much is
  // seen, and a chance of its own.
  const groupsOf = n => {
    const pic = book.picture(n),
      st = strokes.at(pic, TICK),
      now = st.now;
    return keep => {
      let m = 0,
        most = 0;
      for (let i = 0; i < pic.n; i++) if (now.id[i] >= 0 && keep(i, pic, now)) m++;
      const g = { n: m };
      for (const p of ['x', 'y', 'z', 'r', 'g', 'b', 's', 'a', 'k'])
        g[p] = new Float32Array(m);
      m = 0;
      for (let i = 0; i < pic.n; i++) {
        if (!(now.id[i] >= 0 && keep(i, pic, now))) continue;
        g.x[m] = now.x[i];
        g.y[m] = now.y[i];
        g.z[m] = now.z[i];
        g.r[m] = now.r[i];
        g.g[m] = now.g[i];
        g.b[m] = now.b[i];
        g.s[m] = now.size[i];
        g.a[m] = clamp(now.seen[i], 0, 1);
        g.k[m] = st.keys ? st.keys[i] : hash(i, 3);
        most = Math.max(most, now.r[i], now.g[i], now.b[i]);
        m++;
      }
      // (colours are 0..255 here, whichever way the book says them)
      if (most <= 1.5)
        for (let i = 0; i < m; i++) {
          g.r[i] *= 255;
          g.g[i] *= 255;
          g.b[i] *= 255;
        }
      return g;
    };
  };
  const named = name => {
    const id = book.entityId(name);
    return (i, pic) => pic.entity[i] === id;
  };

  const of1 = groupsOf(1),
    trunk = of1(named('maple_trunk')),
    leafage = [of1(named('maple_left')), of1(named('maple_top')), of1(named('maple_right'))];
  const of4 = groupsOf(4),
    mountain = of4(named('mountain')),
    hills = [of4(named('hill_far')), of4(named('hill_mid')), of4(named('hill_near'))];
  const of8 = groupsOf(8),
    boat = of8(named('boat')),
    gull = of8(named('her'));
  let sky = of8(named('sky'));
  if (sky.n < 200) {
    // (the sky by what it is not: all that stands above the horizon and is neither boat nor gull)
    const b = book.entityId('boat'),
      h = book.entityId('her');
    sky = of8((i, pic, now) => pic.entity[i] !== b && pic.entity[i] !== h && now.y[i] < -0.02);
  }

  // THE HILLS' CRESTS: how near each dot is to the top of its own layer, column by column.
  for (const g of hills) {
    const BINS = 64,
      top = new Float32Array(BINS).fill(Infinity),
      bin = x => clamp(Math.floor(((x + 1.4) / 2.8) * BINS), 0, BINS - 1);
    for (let i = 0; i < g.n; i++) top[bin(g.x[i])] = Math.min(top[bin(g.x[i])], g.y[i]);
    g.c = new Float32Array(g.n);
    for (let i = 0; i < g.n; i++) g.c[i] = 1 - clamp((g.y[i] - top[bin(g.x[i])]) / 0.07, 0, 1);
  }

  // THE BOAT: vivid, once. A red hull low, a yellow sail above; and how high each dot rides.
  boat.h = new Float32Array(boat.n);
  for (let i = 0; i < boat.n; i++) {
    const h = clamp((0.47 - boat.y[i]) / 0.94, 0, 1),
      m = (boat.r[i] + boat.g[i] + boat.b[i]) / 3;
    let r = m + (boat.r[i] - m) * 1.4,
      g = m + (boat.g[i] - m) * 1.4,
      b = m + (boat.b[i] - m) * 1.4;
    if (h < 0.14) {
      r = r * 0.55 + 216 * 0.45;
      g = g * 0.55 + 50 * 0.45;
      b = b * 0.55 + 40 * 0.45;
    } else if (r > b + 25 && g > b + 10) {
      r = r * 0.6 + 255 * 0.4;
      g = g * 0.6 + 214 * 0.4;
      b = b * 0.6 + 36 * 0.4;
    }
    boat.h[i] = h;
    boat.r[i] = clamp(r, 0, 255);
    boat.g[i] = clamp(g, 0, 255);
    boat.b[i] = clamp(b, 0, 255);
  }

  // THE MAPLE AT REST, and how freely each dot gives to the wind: none at the root, all at the tips.
  const ROOT_X = 215,
    ROOT_Y = 515,
    TIPS = [106, 211, 246, 146, 372, 224];
  for (const g of [trunk, ...leafage]) {
    g.px = new Float32Array(g.n);
    g.py = new Float32Array(g.n);
    g.f = new Float32Array(g.n);
    for (let i = 0; i < g.n; i++) {
      const px = 195 + 240 * g.x[i],
        py = 300 + 265 * g.y[i],
        far = clamp(Math.hypot(px - ROOT_X, py - ROOT_Y) / 330, 0, 1);
      g.px[i] = px;
      g.py[i] = py;
      g.f[i] = g === trunk ? far * far * 0.14 : Math.pow(far, 1.5);
    }
  }

  // THE CLOUDS: three long soft drifts of dabs, each dab's place in its cloud settled once.
  const CLOUDS = 3,
    PER = 240,
    cloudX = new Float32Array(CLOUDS * PER),
    cloudY = new Float32Array(CLOUDS * PER);
  for (let i = 0; i < CLOUDS * PER; i++) {
    const u = (hash(i, 11) + hash(i, 12) + hash(i, 13) - 1.5) / 1.5;
    cloudX[i] = u * 120;
    cloudY[i] = (hash(i, 14) + hash(i, 15) - 1) * 15 * (1 - u * u * 0.6);
  }

  // THE LEAVES' COLOURS: warm orange to gold.
  const WARM = [232, 118, 34, 244, 158, 40, 250, 196, 70, 214, 86, 30, 255, 214, 110];

  // ------------------------------------------------------------ THE ONE FRAME, written over
  const frame = {
    n: 0,
    places: PLACES,
    path: new Float32Array(CAP * PLACES * 2),
    keys: new Float32Array(CAP),
    long: new Float32Array(CAP),
    now: dots(CAP)
  };
  // THE CHANCES: one table, never written again. Each dab copies the chance under "q" into the
  // frame, and each major pass starts q at its own fixed place, so a pass that paints more or
  // fewer dabs (the water's rings) never re-deals the chances of the passes after it.
  const KEYS = new Float32Array(CAP);
  for (let i = 0; i < CAP; i++) KEYS[i] = hash(i, 7);
  const LEAF_IDS = 512,
    LEAF_DABS = 14,
    K_REFLECT =
      (sky.n + CLOUDS * PER + mountain.n + hills[0].n + hills[1].n + hills[2].n) % CAP,
    K_BOAT = (K_REFLECT + boat.n) % CAP,
    K_MAPLE = (K_BOAT + boat.n) % CAP,
    K_GULL =
      (K_MAPLE +
        (maple
          ? Math.floor(maple.dabs.length / 3)
          : 2 * trunk.n + leafage[0].n + leafage[1].n + leafage[2].n)) %
      CAP,
    K_LEAF = (K_GULL + gull.n) % CAP,
    K_WATER = (K_LEAF + LEAF_IDS * LEAF_DABS) % CAP;
  const { path, keys, long, now } = frame;
  let n = 0,
    q = 0,
    still = false,
    sceneT = 0;

  // THE GOUACHE GRADE (illustrated studies only): a dab's pigment, told by its depth, is drawn
  // toward its palette by its own lightness. The maple and its leaves (z <= -0.44) and the gull
  // keep theirs. Left in cr, cg, cb.
  let cr = 0,
    cg = 0,
    cb = 0;
  const grade = (r, g, b, z, slot) => {
    cr = r;
    cg = g;
    cb = b;
    let T;
    if (maple.book && z === 0.3) {
      // (the gull, on cream paper: dark teal ink, so her silhouette reads)
      cr = 31 + r * 0.12;
      cg = 52 + g * 0.12;
      cb = 57 + b * 0.12;
      return;
    }
    if (slot !== undefined) T = PAL.water;
    else if (z > 1.17) T = PAL.sky;
    else if (z > 1) T = PAL.cloud;
    else if (z > 0.8) T = PAL.peak;
    else if (z > 0.55) T = PAL.hill[Math.round((0.7 - z) / 0.05)];
    else if (z < -0.28 && z > -0.37) {
      // (the boat and its reflection: hull, sail, and all the rest)
      const S = PAL.sail,
        o = r > b + 40 ? (g > r * 0.62 ? 3 : 0) : 6;
      cr = r + (S[o] - r) * 0.55;
      cg = g + (S[o + 1] - g) * 0.55;
      cb = b + (S[o + 2] - b) * 0.55;
      return;
    }
    if (!T) return;
    const l = (r * 0.3 + g * 0.59 + b * 0.11) / 255,
      u = l > 1 ? 1 : l * l,
      m = T[0];
    cr = r + (T[1] + (T[4] - T[1]) * u - r) * m;
    cg = g + (T[2] + (T[5] - T[2]) * u - g) * m;
    cb = b + (T[3] + (T[6] - T[3]) * u - b) * m;
  };

  // ONE REAL DOT: its head at (x, y), the way it came from (x - dx, y - dy).
  const dab = (x, y, r, g, b, size, opacity, z, dx = 0, dy = 0, slot) => {
    if (PAL) {
      grade(r, g, b, z, slot);
      r = cr;
      g = cg;
      b = cb;
    }
    // (the chance is taken even when the dot is not, so the ones after keep theirs; a water dab
    // names its own slot, so a dab skipped or a ripple come and gone moves no one else's)
    let key;
    if (slot === undefined) {
      key = KEYS[q];
      if (++q >= CAP) q = 0;
    } else key = KEYS[(K_WATER + slot) % CAP];
    if (n >= CAP) return;
    keys[n] = key;
    if (still) dx = dy = 0;
    // (nothing painted is ever quite still: each dab turns a tiny ellipse of its own, by its key)
    const oa = sceneT * (0.8 + 0.65 * key) + key * 628.3,
      ok = (key * 37) % 1;
    x += (0.57 + 0.39 * ok) * Math.cos(oa);
    y += (0.42 + 0.31 * ok) * Math.sin(oa);
    const hx = (x - 480) / 400,
      hy = (y - 360) / 400,
      tx = dx / 400,
      ty = dy / 400,
      o = n * 6;
    path[o] = hx - tx;
    path[o + 1] = hy - ty;
    path[o + 2] = hx - tx * 0.5;
    path[o + 3] = hy - ty * 0.5;
    path[o + 4] = hx;
    path[o + 5] = hy;
    long[n] = Math.hypot(tx, ty);
    now.x[n] = hx;
    now.y[n] = hy;
    now.z[n] = z;
    now.r[n] = r < 0 ? 0 : r > 255 ? 255 : r;
    now.g[n] = g < 0 ? 0 : g > 255 ? 255 : g;
    now.b[n] = b < 0 ? 0 : b > 255 ? 255 : b;
    now.size[n] = size;
    now.seen[n] = opacity > 1 ? 1 : opacity > 0 ? opacity : 0;
    now.here[n] = 1;
    now.id[n] = 0;
    n++;
  };

  // ------------------------------------------------------------ THE WIND, cached on a grid
  const W = { vx: 18, vy: 0, strength: 0 },
    gvx = new Float32Array(GW * GH),
    gvy = new Float32Array(GW * GH),
    gst = new Float32Array(GW * GH);
  let wx = 0,
    wy = 0,
    ws = 0;
  const gridWind = t => {
    for (let j = 0, c = 0; j < GH; j++)
      for (let i = 0; i < GW; i++, c++) {
        wind.sample(i * CELL, j * CELL, t, W);
        gvx[c] = W.vx || 0;
        gvy[c] = W.vy || 0;
        gst[c] = W.strength || 0;
      }
  };
  // (the wind at a place, between the four corners of its cell: left in wx, wy, ws)
  const windAt = (x, y) => {
    const fx = clamp(x / CELL, 0, GW - 1.001),
      fy = clamp(y / CELL, 0, GH - 1.001),
      i = fx | 0,
      j = fy | 0,
      u = fx - i,
      v = fy - j,
      c = j * GW + i,
      a = (1 - u) * (1 - v),
      b = u * (1 - v),
      d = (1 - u) * v,
      e = u * v;
    wx = gvx[c] * a + gvx[c + 1] * b + gvx[c + GW] * d + gvx[c + GW + 1] * e;
    wy = gvy[c] * a + gvy[c + 1] * b + gvy[c + GW] * d + gvy[c + GW + 1] * e;
    ws = gst[c] * a + gst[c + 1] * b + gst[c + GW] * d + gst[c + GW + 1] * e;
  };
  // (the same, handed out in the one reused W: for the illustrated maple)
  const windW = (x, y) => {
    windAt(x, y);
    W.vx = wx;
    W.vy = wy;
    W.strength = ws;
    return W;
  };

  // ------------------------------------------------------------ WHAT IS CARRIED BETWEEN FRAMES
  // (only what gives slowly: the boat's heel and sail, the three branches, the gull's drift)
  const pose = { x: 685, y: 508, tilt: 0, billow: 0.2 },
    bendX = new Float32Array(3),
    bendY = new Float32Array(3);
  let last = NaN,
    gullX = 0,
    gullY = 0;

  // ------------------------------------------------------------ 1. SKY, MOUNTAIN, HILLS
  function paintSky(t) {
    for (let i = 0; i < sky.n; i++) {
      const k = sky.k[i],
        py = 360 + 400 * sky.y[i],
        // (rest places are spread over the whole wrapping field, so no gap ever sails through)
        rx = -200 + (480 + 400 * sky.x[i]) * (SKY_SPAN / 960),
        fade = clamp((350 - py) / 170, 0, 1),
        // (the paint gathers in drifts, whole in the field's span, and thins between them)
        drift = smooth(0.3, 0.72, 0.5 + 0.5 * Math.sin(rx * 0.01386 + 1.3) * Math.cos(py * 0.017 + 0.4)),
        a = sky.a[i] * fade * (0.3 + 0.7 * drift);
      // (culled by its rest place alone, so the chances never move with time)
      if (!(a > 0.01)) continue;
      // (the whole field goes steadily right, in layers by height; each dab rides a slow round
      // eddy as it goes, and its stroke lies along the way it is travelling)
      const speed = 7 + 2 * Math.sin(py * 0.021 + 0.6),
        run = rx + 200 + speed * t,
        fx = run - SKY_SPAN * Math.floor(run / SKY_SPAN) - 200,
        th =
          1.3 * Math.sin(fx * 0.0065 + t * 0.06) + 1.3 * Math.cos(py * 0.009 - t * 0.045) + fx * 0.002,
        ea = t * 0.4 + rx * 0.012 + py * 0.02 + k * 1.2,
        er = 10 * (0.7 + 0.3 * Math.sin(t * 0.13 + rx * 0.005 + k * 6.283)),
        ec = Math.cos(ea),
        es = Math.sin(ea),
        vx = speed - er * 0.4 * es,
        vy = er * 0.24 * ec + speed * 0.3 * Math.sin(th),
        vl = Math.hypot(vx, vy) || 1,
        cx = vx / vl,
        cy = vy / vl,
        len = 6 + 11 * k,
        x = fx + er * ec,
        y = py + er * 0.6 * es;
      if (k > 0.9) {
        const tw = 0.45 + 0.55 * Math.sin(t * (0.8 + k * 2) + k * 50);
        dab(x, y, 238, 198, 112, sky.s[i] * 0.7, a * (0.35 + 0.5 * tw), 1.2, cx * 3, cy * 3);
      } else {
        // (on the book some streaks are lifted pale, so the moving paint reads in two tones)
        const pale = BOOK ? 120 * smooth(0.55, 0.9, k) : 0;
        dab(
          x,
          y,
          sky.r[i] * 0.25 + 22 + 30 * k + pale,
          sky.g[i] * 0.25 + 40 + 40 * k + pale,
          sky.b[i] * 0.3 + 78 + 62 * k + pale,
          sky.s[i] * 0.85,
          a * (BOOK ? 0.64 : 0.5),
          1.2,
          cx * len,
          cy * len
        );
      }
    }
    for (let c = 0, i = 0; c < CLOUDS; c++) {
      // (three clouds, one speed, one span: they never catch each other)
      const run = CLOUD_X[c] + 200 + t * 8,
        cx = run - SKY_SPAN * Math.floor(run / SKY_SPAN) - 200,
        cy = CLOUD_Y[c] + 4 * Math.sin(t * 0.09 + c * 2);
      for (let j = 0; j < PER; j++, i++) {
        const lift = clamp(0.5 - cloudY[i] / 30, 0, 1),
          breathe = 3 * Math.sin(t * 0.21 + i * 0.37),
          ox = cloudX[i] * 0.95,
          // (tufts the wind has carved from the top: lifted, and trailing upwind)
          tuft = cloudY[i] < 0 ? Math.max(0, Math.sin(ox * 0.085 + c * 1.9 + t * 0.07)) : 0,
          carve = tuft * tuft * lift,
          // (on the book: warm ivory light above, ochre beneath, by the grade)
          tone = 70 + 185 * lift,
          // (a smaller cloud, its top billowing and its underside rippling, each unevenly)
          rip =
            cloudY[i] < 0
              ? 0.72 + 0.36 * Math.sin(ox * 0.055 + c * 2.3) + 0.16 * Math.sin(ox * 0.17 + c)
              : 0.5 + 0.3 * Math.sin(ox * 0.08 + c * 1.1 + 2) + 0.15 * Math.sin(ox * 0.23 + c * 3);
        dab(
          cx + ox + breathe - 7 * carve,
          cy + cloudY[i] * rip + 1.6 * Math.sin(ox * 0.11 + c * 1.7) - 5 * carve,
          BOOK ? tone : 96 + 50 * lift,
          BOOK ? tone : 112 + 48 * lift,
          BOOK ? tone : 150 + 40 * lift,
          BOOK ? 1.5 : 1.2,
          BOOK ? 0.16 + 0.07 * lift : 0.065,
          1.15,
          15,
          -1.5 * lift - 2 * carve
        );
      }
    }
  }

  // THE LAKE'S UNDERPAINTING (the 1960s book only): broad soft strokes of dusty sage sinking to
  // teal, laid behind the water so the cream paper does not shout through it. Its chances are
  // borrowed and handed back; z 0.4 is no one's depth, so the grade leaves its pigment alone.
  function paintUnderlake(t) {
    const held = q,
      ROWS = 74,
      COLS = 60;
    for (let j = 0, i = 0; j < ROWS; j++)
      for (let c = 0; c < COLS; c++, i++) {
        const k = hash(i, 91),
          k2 = hash(i, 92),
          k3 = hash(i, 93),
          v = clamp((j + (hash(i, 94) - 0.5) * 1.5) / (ROWS - 1), 0, 1),
          x = -5 + ((c + (j & 1) * 0.5 + (k - 0.5) * 1.1) / (COLS - 0.5)) * 996,
          // (the far shore wanders a little; the wander dies away toward the foreground)
          shore = 4 * Math.sin(x * 0.013 + 0.8) + 2.5 * Math.sin(x * 0.041 + 2.1) + 3 * k2,
          y = 382 + v * 351 + shore * (1 - smooth(0, 0.25, v)),
          // (sage to teal by depth, each stroke a little off its row's tone)
          u = clamp(smooth(0, 1, v) + (k3 - 0.5) * 0.16, 0, 1),
          tint = (k2 - 0.5) * 12,
          ph = t * 0.8 + y * 0.06 + k * 6.283;
        dab(
          x + 2.4 * Math.sin(ph),
          y + 1.6 * Math.sin(t * 1.1 + x * 0.021 + k3 * 6.283),
          173 - 108 * u + tint,
          178 - 64 * u + tint * 0.8,
          145 - 28 * u + tint * 0.6,
          2.4 + (k3 - 0.5) * 1.04,
          0.54,
          0.4,
          20 + 9 * k2,
          (k - 0.5) * 2.4 + 0.8 * Math.sin(ph)
        );
      }
    q = held;
  }

  function paintLand(t) {
    // (the mountain, moonlit: cool, and paler toward its peaks)
    for (let i = 0; i < mountain.n; i++) {
      const k = mountain.k[i],
        px = 605 + 345 * mountain.x[i],
        py = 348 + 208 * mountain.y[i],
        lit = clamp((335 - py) / 165, 0, 1),
        side = k < 0.5 ? 1 : -1,
        shimmer = 0.6 * Math.sin(t * 0.5 + k * 31);
      // (and the whole face drifts in slow pockets, as if seen through moving air)
      dab(
        px + shimmer + 1.3 * Math.sin(t * 0.72 + px * 0.021 + py * 0.013),
        py + 0.9 * Math.cos(t * 0.6 + px * 0.015 - py * 0.024),
        mountain.r[i] * 0.5 + 34 + 86 * lit * k,
        mountain.g[i] * 0.5 + 46 + 92 * lit * k,
        mountain.b[i] * 0.5 + 70 + 96 * lit * k,
        mountain.s[i] * 0.85,
        mountain.a[i] * (0.7 + 0.3 * lit) * 0.8,
        0.9,
        4 * side,
        5 + 3 * k
      );
    }
    // (the hills, far to near: one ripple running with the wind, dabs along the rolling contour)
    for (let h = 0; h < 3; h++) {
      const g = hills[h],
        sx = 380 + h * 10,
        oy = 308 + h * 13,
        sy = 152 + h * 8,
        cr = h === 0 ? 38 : h === 1 ? 58 : 106,
        cg = h === 0 ? 98 : h === 1 ? 124 : 124,
        cb = h === 0 ? 108 : h === 1 ? 74 : 52,
        amp = (1.6 + h * 0.7) * 1.8;
      for (let i = 0; i < g.n; i++) {
        const k = g.k[i],
          px = 480 + sx * g.x[i],
          py = oy + sy * g.y[i];
        windAt(px, py);
        const phase = px * 0.018 - t * 0.9 + h * 1.7,
          wave = Math.sin(phase),
          crest = g.c[i] * (0.55 + 0.45 * wave),
          roll = 0.26 * Math.cos(px * 0.012 + h * 2.1) + 0.12 * Math.cos(phase),
          len = (8 + 6 * k + 5 * ws) * 0.75,
          // (lit near the crest, sinking to deep blue teal in the shade below it)
          near = g.c[i],
          shade = 1 - near;
        dab(
          px + amp * 0.6 * Math.cos(phase) * (0.5 + ws),
          py + amp * wave * (0.5 + ws),
          (g.r[i] * 0.45 + cr * 0.55) * (0.72 + 0.28 * near) + 86 * crest,
          ((g.g[i] * 0.45 + cg * 0.55) * (0.78 + 0.22 * near) + 70 * crest) * 0.84,
          (g.b[i] * 0.45 + cb * 0.55) * (0.9 + 0.1 * near) + 13 + 14 * shade + 22 * crest,
          g.s[i],
          g.a[i] * (0.78 + 0.22 * crest),
          0.7 - h * 0.05,
          len,
          len * roll
        );
      }
    }
  }

  // ------------------------------------------------------------ 2. THE BOAT
  // (the hull is seated in the water: its measured bottom, -7 + 0.155 lx, is brought 6 px under
  // pose.y, the mast and sail above -75 left alone; and the one rippling waterline, at pose.y,
  // that the boat sinks into, its reflection mirrors about, and the keel's water lies along)
  const sink = (lx, ly) => ly + (13 - 0.155 * lx) * smooth(-75, -22, ly),
    waterline = x =>
      pose.y + 0.8 * Math.sin(x * 0.06 - sceneT * 1.3) + 0.45 * Math.sin(x * 0.17 + sceneT * 2.2);

  function poseAt(t, ease) {
    pose.x = 685 + 17 * Math.sin(t * 0.09) + 4 * Math.sin(t * 0.31 + 1);
    pose.y = 508 + 0.9 * Math.sin(t * 1.1) + 0.4 * Math.sin(t * 1.9 + 0.7);
    wind.sample(pose.x, pose.y - 150, t, W);
    const push = clamp((W.vx || 0) / 90, -1, 1),
      tilt = clamp(push * 0.038 + 0.007 * Math.sin(t * 0.8), -0.045, 0.045),
      billow = push * (0.6 + 0.4 * (W.strength || 0));
    pose.tilt += (tilt - pose.tilt) * ease(1.6);
    pose.billow += (billow - pose.billow) * ease(2.4);
  }

  function paintReflection(t) {
    const c = Math.cos(pose.tilt),
      s = Math.sin(pose.tilt);
    for (let i = 0; i < boat.n; i += 2) {
      const k = boat.k[i],
        rx = (boat.x[i] + 0.045) * 224,
        raw = (boat.y[i] - 0.47) * 224;
      // (culled by its rest place alone, so the chances never move with time)
      if (raw > 0) continue;
      // (the boat as it is painted, seated and heeled, mirrored in the one waterline; what is
      // under the water casts nothing, but is still emitted, unseen)
      const h = boat.h[i],
        ly = sink(rx, raw),
        lx = rx + h * h * pose.billow * 16,
        bx = pose.x + lx * c - ly * s,
        wl = waterline(bx),
        up = wl - (pose.y + lx * s + ly * c),
        deep = (up > 0 ? up : 0) * 0.62,
        dim = 1 - clamp(deep / 135, 0, 1),
        y = wl + deep,
        band = Math.sin(y * 0.55 - t * 1.3 + k * 0.8),
        x = bx + Math.sin(y * 0.21 - t * 2.1 + k * 1.5) * (2 + deep * 0.07),
        a =
          0.36 *
          Math.pow(dim, 1.3) *
          (0.22 + 0.78 * smooth(-0.45, 0.15, band)) *
          boat.a[i] *
          smooth(0, 3, up);
      if (k > 0.62)
        dab(x, y, 58, 104, 168, boat.s[i] * 0.6, a * 0.8, -0.3, 10 + 8 * k, 0);
      else
        dab(
          x,
          y,
          boat.r[i] * 0.55 + 232 * 0.45,
          boat.g[i] * 0.55 + 170 * 0.45,
          boat.b[i] * 0.55 + 66 * 0.45,
          boat.s[i] * 0.6,
          a,
          -0.3,
          8 + 7 * k,
          0
        );
    }
  }

  function paintBoat(t) {
    const c = Math.cos(pose.tilt),
      s = Math.sin(pose.tilt);
    windAt(pose.x, pose.y - 150);
    const gust = ws;
    for (let i = 0; i < boat.n; i++) {
      const h = boat.h[i],
        rx = (boat.x[i] + 0.045) * 224,
        ly = sink(rx, (boat.y[i] - 0.47) * 224),
        // (the sail gives to the wind high up, and shivers along its length)
        lx = rx + h * h * (pose.billow * 16 + 1.5 * gust * Math.sin(t * 3.1 + ly * 0.05)),
        x = pose.x + lx * c - ly * s,
        y = pose.y + lx * s + ly * c;
      // (what is under the waterline fades out within 3 px, but keeps its place and its chance)
      dab(
        x,
        y,
        boat.r[i],
        boat.g[i],
        boat.b[i],
        boat.s[i] * 0.52,
        boat.a[i] * (1 - smooth(0, 3, y - waterline(x))),
        -0.35
      );
    }
  }

  // THE WATER AT THE KEEL: a narrow broken row of deep teal and dusty sage and cream strokes,
  // sliding along the waterline over the hull's foot, fading at both ends. Each names its own
  // water slot, so it takes no one's chance; and so the grade paints it as water.
  function paintKeel(t) {
    const N = 132,
      SPAN = 157;
    for (let i = 0; i < N; i++) {
      const k = hash(i, 101),
        k2 = hash(i, 102),
        k3 = hash(i, 103),
        light = hash(i, 104) > 0.6,
        run = k * SPAN + t * (3 + 4 * k2),
        ox = run - SPAN * Math.floor(run / SPAN) - 72,
        len = 5 + 13 * k3,
        x = pose.x + ox,
        y = waterline(x) - 1.5 + 6 * k2 + 0.7 * Math.sin(t * 1.7 + k * 40),
        a =
          smooth(-72, -48, ox) *
          (1 - smooth(58, 85, ox)) *
          (0.7 + 0.3 * Math.sin(t * 1.1 + k3 * 30));
      dab(
        x + len * 0.5,
        y,
        light ? 176 + 60 * k : 34 + 16 * k,
        light ? 188 + 38 * k : 78 + 18 * k,
        light ? 160 + 36 * k : 88 + 16 * k,
        1.1 + 0.9 * k3,
        a * (light ? 0.5 : 0.66),
        -0.36,
        len,
        (k - 0.5) * 1.2,
        30000 + i
      );
    }
  }

  // ------------------------------------------------------------ 3. THE MAPLE
  function paintMaple(t, ease) {
    // (each branch is a lever on the trunk: it follows the wind at its tip, and slowly)
    let allX = 0,
      allY = 0;
    for (let b = 0; b < 3; b++) {
      windAt(TIPS[b * 2], TIPS[b * 2 + 1]);
      bendX[b] += (wx * 0.07 - bendX[b]) * ease(2.5);
      bendY[b] += (wy * 0.07 - bendY[b]) * ease(2.5);
      allX += bendX[b] / 3;
      allY += bendY[b] / 3;
    }
    // (the trunk, twice over: warm on its lit edge, cool brown within, and dense on the dark)
    for (let pass = 0; pass < 2; pass++)
      for (let i = 0; i < trunk.n; i++) {
        const k = pass ? hash(i, 21) : trunk.k[i],
          f = trunk.f[i],
          x = trunk.px[i] + allX * f + (pass ? (hash(i, 22) - 0.5) * 4 : 0),
          y = trunk.py[i] + allY * f + (pass ? (hash(i, 23) - 0.5) * 4 : 0),
          settle = 0.3 * Math.sin(t * 0.5 + k * 20);
        let r = 108,
          g = 72,
          b = 50;
        if (k > 0.62) {
          r = 204;
          g = 134;
          b = 74;
        } else if (k < 0.22) {
          r = 84;
          g = 76;
          b = 84;
        }
        dab(
          x + settle,
          y,
          trunk.r[i] * 0.35 + r * 0.65,
          trunk.g[i] * 0.35 + g * 0.65,
          trunk.b[i] * 0.35 + b * 0.65,
          trunk.s[i] * (pass ? 0.8 : 1.1),
          Math.max(0.85, trunk.a[i]),
          -0.42,
          1.5,
          4 + 3 * k
        );
      }
    // (the limbs: three crooked boughs from the fork to the hearts of the leafage, two twigs
    // apiece, and warm knots where they part. Laid out once; each frame only leans them.)
    const STRIDE = 12;
    let limbs = paintMaple.limbs;
    if (!limbs) {
      const P = [
          205, 330, 174, 291, 155, 266, 105, 210, 221, 305, 239, 255, 223, 203, 240, 150, 223, 313,
          283, 296, 322, 247, 380, 215
        ],
        MAIN = 150,
        TWIG = 34,
        KNOT = 22,
        FOOT = 40,
        at = [0, 0, 0, 0];
      limbs = paintMaple.limbs = new Float32Array((3 * (MAIN + 2 * TWIG + 2 * KNOT) + FOOT) * STRIDE);
      let m = 0;
      // (a place along a bough, through its four points, and the way it runs there)
      const along = (b, u) => {
        const seg = Math.min(2, Math.floor(u * 3)),
          s = u * 3 - seg,
          o = b * 8 + seg * 2;
        for (let d = 0; d < 2; d++) {
          const p1 = P[o + d],
            p2 = P[o + 2 + d],
            p0 = seg > 0 ? P[o - 2 + d] : 2 * p1 - p2,
            p3 = seg < 2 ? P[o + 4 + d] : 2 * p2 - p1,
            c1 = p2 - p0,
            c2 = 2 * p0 - 5 * p1 + 4 * p2 - p3,
            c3 = -p0 + 3 * p1 - 3 * p2 + p3;
          at[d] = 0.5 * (2 * p1 + c1 * s + c2 * s * s + c3 * s * s * s);
          at[2 + d] = 0.5 * (c1 + 2 * c2 * s + 3 * c3 * s * s);
        }
        const l = Math.hypot(at[2], at[3]) || 1;
        at[2] /= l;
        at[3] /= l;
      };
      // (one dab of bark, or of a warm knot: mottled, lit on its upper side)
      const put = (b, x, y, tx, ty, u, flex, size, alpha, lit, knot) => {
        const o = m * STRIDE,
          k = hash(m, 31),
          k2 = hash(m, 32),
          far = clamp(Math.hypot(x - ROOT_X, y - ROOT_Y) / 330, 0, 1),
          tone = k + 0.22 * lit,
          len = 3 + 4 * k2;
        let r = 96,
          g = 64,
          bl = 44;
        if (knot) {
          if (k > 0.6) {
            r = 196;
            g = 120;
            bl = 44;
          } else {
            r = 132;
            g = 60;
            bl = 32;
          }
        } else if (tone > 0.74) {
          r = 198;
          g = 142;
          bl = 72;
        } else if (tone < 0.3) {
          r = 58;
          g = 44;
          bl = 46;
        }
        const mottle = (k2 - 0.5) * 22;
        limbs[o] = x;
        limbs[o + 1] = y;
        limbs[o + 2] = tx * len;
        limbs[o + 3] = ty * len;
        limbs[o + 4] = far * far * 0.14 * (1 - u);
        limbs[o + 5] = Math.pow(far, 1.5) * u * u * (3 - 2 * u) * flex;
        limbs[o + 6] = b;
        limbs[o + 7] = r + mottle;
        limbs[o + 8] = g + mottle * 0.8;
        limbs[o + 9] = bl + mottle * 0.6;
        limbs[o + 10] = size;
        limbs[o + 11] = alpha;
        m++;
      };
      for (let b = 0; b < 3; b++) {
        for (let j = 0; j < MAIN; j++) {
          const u = Math.pow((j + hash(j, 33 + b)) / MAIN, 1.15),
            thin = Math.pow(1 - u, 1.4),
            side = hash(j, 36 + b) + hash(j, 39 + b) - 1;
          along(b, u);
          const off = side * (1 + 7.5 * thin) + 2.4 * Math.sin(u * 9 + b * 2.1) * (1 - u);
          put(
            b,
            at[0] - at[3] * off,
            at[1] + at[2] * off,
            at[2],
            at[3],
            u,
            1,
            (1.3 + 2.5 * thin) * (0.75 + 0.5 * hash(j, 42 + b)),
            (0.92 - 0.3 * u) * (1 - 0.55 * smooth(0.82, 1, u)),
            // (the light falls from above)
            side * (at[2] < 0 ? 1 : -1),
            false
          );
        }
        for (let w = 0; w < 2; w++) {
          const u0 = w ? 0.68 : 0.42,
            reach = w ? 34 : 48,
            turn = (w ? -1 : 1) * (b === 1 ? -1 : 1) * (0.55 + 0.12 * b),
            curl = (w ? 9 : -11) * (b === 2 ? -1 : 1);
          along(b, u0);
          const sx = at[0],
            sy = at[1],
            ca = Math.cos(turn),
            sa = Math.sin(turn),
            dx = at[2] * ca - at[3] * sa,
            dy = at[2] * sa + at[3] * ca;
          for (let j = 0; j < TWIG; j++) {
            const v = (j + hash(j, 45 + b * 2 + w)) / TWIG,
              thin = 1 - v,
              side = (hash(j, 51 + b * 2 + w) - 0.5) * 2 * (0.6 + 2.2 * thin),
              gx = dx * reach - 2 * dy * curl * v,
              gy = dy * reach + 2 * dx * curl * v,
              gl = Math.hypot(gx, gy) || 1;
            put(
              b,
              sx + dx * reach * v - dy * curl * v * v - (gy / gl) * side,
              sy + dy * reach * v + dx * curl * v * v + (gx / gl) * side,
              gx / gl,
              gy / gl,
              u0 + (1 - u0) * v * 0.7,
              1,
              0.9 + 1.5 * thin,
              (0.8 - 0.25 * v) * (1 - 0.6 * smooth(0.75, 1, v)),
              side > 0 ? -0.5 : 0.5,
              false
            );
          }
          // (a loose knot of burnt sienna and amber where the twig leaves the bough)
          for (let j = 0; j < KNOT; j++) {
            const ang = hash(j, 57 + b * 2 + w) * 6.283,
              rad = 11 * Math.sqrt(hash(j, 63 + b * 2 + w)),
              lean = (hash(j, 69 + b * 2 + w) - 0.3) * 14;
            put(
              b,
              sx + Math.cos(ang) * rad + at[2] * lean,
              sy + Math.sin(ang) * rad * 0.8 + at[3] * lean,
              at[2],
              at[3],
              u0,
              1,
              2 + 1.5 * hash(j, 75 + b),
              0.34 + 0.24 * hash(j, 78 + b),
              0,
              true
            );
          }
        }
      }
      // (and at the fork itself, where the three leave the trunk and overlap it softly)
      for (let j = 0; j < FOOT; j++) {
        const ang = hash(j, 81) * 6.283,
          rad = Math.sqrt(hash(j, 82));
        put(
          0,
          212 + Math.cos(ang) * rad * 17,
          322 + Math.sin(ang) * rad * 15,
          0.2,
          -1,
          0,
          0,
          2.2 + 1.8 * hash(j, 83),
          0.4 + 0.3 * hash(j, 84),
          -Math.cos(ang),
          j % 3 === 0
        );
      }
    }
    {
      // (their chances are borrowed and handed back, so the leaves keep their own)
      const held = q;
      for (let o = 0, i = 0; o < limbs.length; o += STRIDE, i++) {
        const b = limbs[o + 6] | 0,
          fa = limbs[o + 4],
          fb = limbs[o + 5] * 1.2;
        dab(
          limbs[o] + allX * fa + bendX[b] * fb + 0.3 * Math.sin(t * 0.5 + i * 1.7),
          limbs[o + 1] + allY * fa + bendY[b] * fb,
          limbs[o + 7],
          limbs[o + 8],
          limbs[o + 9],
          limbs[o + 10],
          limbs[o + 11],
          -0.435,
          limbs[o + 2],
          limbs[o + 3]
        );
      }
      q = held;
    }
    // (the leaves: each patch goes the way the wind is going where it hangs)
    for (let p = 0; p < 3; p++) {
      const g = leafage[p],
        bx = bendX[p] * 0.7,
        by = bendY[p] * 0.7;
      for (let i = 0; i < g.n; i++) {
        const k = g.k[i],
          f = g.f[i],
          px = g.px[i],
          py = g.py[i];
        windAt(px, py);
        const speed = Math.hypot(wx, wy) + 0.001,
          rustle = Math.sin(t * (5 + 4 * k) + k * 40) * ws * 1.5 * f,
          settle = 0.35 * Math.sin(t * 0.6 + k * 20),
          pull = 0.05 * f * (0.5 + ws);
        dab(
          px + (bx + wx * 0.035) * f - (wy / speed) * rustle + settle,
          py + (by + wy * 0.035) * f + (wx / speed) * rustle,
          g.r[i] * 1.06,
          g.g[i] * 1.03,
          g.b[i],
          g.s[i],
          g.a[i],
          -0.45,
          wx * pull,
          wy * pull
        );
      }
    }
  }

  // ------------------------------------------------------------ 4. THE GULL AND THE LEAVES
  function paintGull(t, ease) {
    let x = 549 + 116 * Math.sin(t * 0.21),
      y = 109 + 29 * Math.sin(t * 0.42 + 0.6);
    windAt(x, y);
    gullX += (wx * 0.2 - gullX) * ease(0.9);
    gullY += (wy * 0.2 - ws * 9 - gullY) * ease(0.9);
    x += gullX;
    y += gullY;
    const bank = 0.22 * Math.cos(t * 0.42 + 0.6) + gullX * 0.008,
      c = Math.cos(bank),
      s = Math.sin(bank),
      // (she beats a while, then glides with her wings a little raised, trembling in a gust)
      beats = smooth(-0.2, 0.6, Math.sin(t * 0.37 + 1)),
      lift = 0.14 + beats * 0.55 * Math.sin(t * 6.5) + 0.06 * ws * Math.sin(t * 11),
      vx = 116 * 0.21 * Math.cos(t * 0.21),
      vy = 29 * 0.42 * Math.cos(t * 0.42 + 0.6),
      HINGE = 4,
      SPAN = 1.1;
    for (let i = 0; i < gull.n; i++) {
      let lx = (gull.x[i] - 0.5) * 311,
        ly = (gull.y[i] + 0.43) * 311;
      const out = Math.abs(lx) - HINGE;
      if (out > 0) {
        // (a wing turns about its hinge at the body, and its tip trails the beat)
        const a = lift - out * 0.012 * beats * Math.cos(t * 6.5);
        lx = (lx < 0 ? -1 : 1) * (HINGE + out * SPAN * Math.cos(a));
        ly -= out * SPAN * Math.sin(a);
      }
      const k = gull.k[i];
      dab(
        x + lx * c - ly * s,
        y + lx * s + ly * c,
        gull.r[i] * 0.3 + 246 * 0.7,
        gull.g[i] * 0.3 + 247 * 0.7,
        gull.b[i] * 0.3 + 240 * 0.7,
        gull.s[i] * 0.48,
        gull.a[i] * (0.62 + 0.3 * k),
        0.3,
        vx * 0.07,
        vy * 0.07
      );
    }
  }

  function paintLeaves(t) {
    const leaves = wind.leaves;
    if (!leaves) return;
    for (let l = 0; l < leaves.length; l++) {
      const leaf = leaves[l],
        id = leaf.id >= 0 ? leaf.id | 0 : l,
        alpha = leaf.alpha === undefined ? 1 : leaf.alpha;
      if (!(alpha > 0)) continue;
      // (each leaf's chances are its own, by its id: leaves coming and going move no one else's)
      q = (K_LEAF + (id & (LEAF_IDS - 1)) * LEAF_DABS) % CAP;
      const count = 4 + (id % 4),
        length = 5 + (id % 5),
        c = Math.cos(leaf.angle || 0),
        s = Math.sin(leaf.angle || 0),
        wet = leaf.state === 'water',
        air = leaf.state === 'air';
      for (let j = 0; j < count; j++) {
        const u = j / (count - 1) - 0.5,
          taper = 1 - Math.abs(u) * 1.5,
          side = (j & 1 ? 1 : -1) * taper * 1.1,
          w = ((id + j) % 5) * 3,
          x = leaf.x + c * u * length - s * side,
          y = leaf.y + s * u * length + c * side;
        dab(
          x,
          y,
          WARM[w],
          WARM[w + 1],
          WARM[w + 2],
          0.45 + 0.55 * taper,
          alpha * (wet ? 0.8 : 0.95),
          -0.5,
          air ? c * 2.5 : 0,
          air ? s * 2.5 : 0
        );
        if (wet)
          dab(
            x + 1.5 * Math.sin(t * 2.3 + id + j),
            leaf.y + 3 + (j & 1) * 2 + Math.abs(y - leaf.y) * 0.6,
            WARM[w] * 0.8,
            WARM[w + 1] * 0.75,
            WARM[w + 2] * 0.7,
            0.4 + 0.4 * taper,
            alpha * 0.3,
            -0.48,
            5,
            0
          );
      }
    }
  }

  // ------------------------------------------------------------ THE SCENE AT A TIME
  function at(t, dotsOnly = false) {
    // (what gives slowly gives by how long it has been; and all at once when time has jumped)
    const dt = t - last,
      snap = !(dt >= 0 && dt < 0.25),
      ease = rate => (snap ? 1 : 1 - Math.exp(-dt * rate));
    last = t;
    n = 0;
    q = 0;
    still = dotsOnly;
    sceneT = t;

    wind.step(t);
    gridWind(t);
    paintSky(t);
    if (maple?.book) paintUnderlake(t);
    paintLand(t);

    poseAt(t, ease);
    q = K_WATER;
    water(t, wind, pose, dab);
    q = K_REFLECT;
    paintReflection(t);
    q = K_BOAT;
    paintBoat(t);
    paintKeel(t);

    q = K_MAPLE;
    if (paintIllustration) paintIllustration(t, dab, windW);
    else paintMaple(t, ease);
    q = K_GULL;
    paintGull(t, ease);
    paintLeaves(t);

    frame.n = n;
    return frame;
  }

  return {
    frame: at,
    wind,
    setStrokes: list => wind.setStrokes(list),
    get pose() {
      return pose;
    }
  };
}
