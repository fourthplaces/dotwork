/* ============================================================
   SURF: painted water that builds, curls, plunges and rushes ashore.

   Pure and deterministic: every pose is a function of the row's home and the time alone. Only rows
   already painted are moved: none are added, none are copied. Page px 960 x 720, y down.

   With `crest` and `toe`, one directed breaker: the painted face and lip are the moving mass, a few
   fine froth rows are thrown from the lip as spray, and a few fine face rows are laid behind as sky
   and far sea, so the falling wave never leaves a hole or a white copy of itself.
   With `water` alone, a steep travelling swell with its own decaying whitewater.
   ============================================================ */

const UNDER = 13000, ROWS = 44000, STEP = 8, COLS = 960 / STEP + 3, GRAVITY = 430, TAU = Math.PI * 2;
const R2X = 0.7548776662466927, R2Y = 0.5698402909980532;
// (what a bound row does)
const ROCK = 1, MASS = 2, SHORE = 3, SPRAY = 4, BACK_SKY = 5, BACK_SEA = 6, SWELL = 7,
  // (still sky close to the crest, repainted so no ghost of the wave stays)
  HALO = 8;
// (clouds, sails, bird and anchored buildings belong to others)
const FOREIGN = new Set([13, 14, 15, 16, 17, 18, 19, 24]);

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  fract = v => v - Math.floor(v),
  smooth = (a, b, v) => {
    const u = clamp((v - a) / (b - a), 0, 1);
    return u * u * (3 - 2 * u);
  },
  mix = (a, b, u) => a + (b - a) * u,
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453);

const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};

const lineAt = (line, x) => {
  if (x <= line[0][0]) return line[0][1];
  for (let j = 1; j < line.length; j++) {
    const [x0, y0] = line[j - 1], [x1, y1] = line[j];
    if (x <= x1) return mix(y0, y1, (x - x0) / (x1 - x0 || 1));
  }
  return line[line.length - 1][1];
};

// HOW FAR THE CREST HAS FALLEN (0 standing as painted, 1 struck down), over one wave's life:
// it rises from low, hangs, plunges ever faster, eases into the collapse, and draws back.
const fallen = u =>
  u < 0.42 ? 0.82 * (1 - smooth(0, 0.42, u))
    : u < 0.52 ? -0.04 * smooth(0.42, 0.52, u)
      : u < 0.74 ? -0.04 + 1.04 * smooth(0, 1, ((u - 0.52) / 0.22) ** 1.5)
        : u < 0.8 ? 1
          : 1 - 0.18 * smooth(0.8, 1, u);
const curled = u => smooth(0.42, 0.62, u) * (1 - smooth(0.7, 0.86, u));
// (px toward shore: a quick rush, then a slight draw back past home)
const rushed = u =>
  30 * (smooth(0.66, 0.79, u) - smooth(0.8, 0.93, u)) - 7 * (smooth(0.84, 0.93, u) - smooth(0.93, 1, u));
const frothed = u => smooth(0.63, 0.73, u) * (1 - smooth(0.82, 0.98, u));

export function surf(config, rows, count) {
  const { HX, HY, CL, CR, CG, CB, KEY, SZ, LN, TX, TY, AL } = rows;
  const water = config.water?.length > 2 ? config.water : null,
    rocks = (config.rocks ?? []).filter(p => p?.length > 2),
    crest = config.crest?.length > 1 ? config.crest : null,
    toe = config.toe?.length > 1 ? config.toe : [[0, 390], [960, 390]],
    [f0, f1] = config.focus ?? [80, 800],
    period = config.period > 0 ? config.period : 8.8,
    power = config.power ?? 1,
    horizon = config.horizon ?? 205,
    top = water ? Math.min(...water.map(p => p[1])) : 0,
    bottom = water ? Math.max(...water.map(p => p[1])) : 720;

  const bound = new Uint8Array(count), depth = new Float32Array(count).fill(-1), role = new Uint8Array(count);

  // ------------------------------------------------------------ THE BREAKER, column by column
  const column = () => new Float32Array(COLS),
    CREST = column(), TOE = column(), REACH = column(), DELAY = column(),
    FALL = column(), DROP = column(), CURL = column(), RUSH = column(), FROTH = column();
  // (how much of the full wave a column has: all of it in the focus, a little beyond)
  const strength = x => 0.2 + 0.8 * smooth(f0 - 120, f0 + 100, x) * (1 - smooth(f1 - 80, f1 + 150, x));
  const delay = x => 0.2 * clamp((x - f0) / (f1 - f0 || 1), -0.3, 1.3) + 0.022 * Math.sin(x * 0.013);
  if (crest)
    for (let c = 0; c < COLS; c++) {
      const x = c * STEP;
      CREST[c] = lineAt(crest, x);
      TOE[c] = Math.max(lineAt(toe, x), CREST[c] + 40);
      REACH[c] = strength(x);
      DELAY[c] = delay(x);
    }
  const at = (line, x) => {
    const p = clamp(x / STEP, 0, COLS - 1.001), c = p | 0;
    return line[c] + (line[c + 1] - line[c]) * (p - c);
  };
  // (when in its life the wave is at a column; at t = 0 it stands near as painted)
  const phase = (t, x) => fract(t / period + 0.4 - delay(x));
  const fullDrop = (x, amp) =>
    Math.min(170 * amp * at(REACH, x), 0.57 * (at(TOE, x) - at(CREST, x)));

  let time = 0, gain = 1, amp = power, boat = null, drawnAt = null;

  // (the breaker's displacement of a place in the face or on the shore: left in ox, oy)
  let ox = 0, oy = 0;
  const breaker = (x, y) => {
    const base = at(TOE, x), height = base - at(CREST, x), v = clamp((base - y) / height, 0, 1),
      lip = smooth(0.6, 1, v), curl = at(CURL, x), rush = at(RUSH, x),
      // (the whole rush fades out down the beach)
      near = 1 - smooth(20, 260, y - base), low = (1 - v) * (1 - v) * near;
    ox = 32 * curl * lip + 0.3 * rush * low * Math.sin(x * 0.021 + y * 0.03);
    oy = at(DROP, x) * v ** 1.6 + 11 * curl * lip * lip * Math.sin(x * 0.068 + 1.4 * Math.sin(x * 0.019)) +
      rush * low;
  };

  // (the travelling swell's displacement, and the age of the last crest to pass: ox, oy, age)
  let age = 0;
  const swell = (x, y) => {
    const d = y - top, near = clamp(d / (bottom - top || 1), 0, 1), edge = smooth(0, 34, d),
      // (a becalmed sea still stirs)
      a = (4 + 15 * near) * power * Math.max(gain, 0.15) * edge,
      turn = time / period * 2.2 - d / 92 - x / 330 + 0.09 * Math.sin(x * 0.012),
      q = TAU * turn, p = TAU * (time / period * 3.5 - d / 53 + x / 205),
      c = 0.5 + 0.5 * Math.cos(q), e = 0.5 + 0.5 * Math.cos(p);
    ox = 0.55 * a * Math.sin(q);
    oy = -a * (c * c * c - 0.31) - 0.3 * a * (e * e - 0.375);
    age = fract(turn);
  };

  // ------------------------------------------------------------ EVERY ROW, bound once
  const limit = Math.min(count, ROWS);
  const lumOf = i => CR[i] * 0.3 + CG[i] * 0.59 + CB[i] * 0.11;
  const bind = (i, what, z) => {
    bound[i] = 1;
    role[i] = what;
    depth[i] = z;
  };
  const SKYBINS = 24, skySum = new Float64Array(SKYBINS * 4), sea = [0, 0, 0, 0], faceFine = [], lipFine = [];
  // (sunset sky, as against the near-neutral white of foam)
  const sunset = i => CR[i] > 180 && CR[i] > CG[i] + 38 && CB[i] < CG[i] - 19,
    froth = i => lumOf(i) > 170 && CR[i] - CG[i] < 30,
    // (froth mixed with the sunset behind it: too warm to read as foam, too pale to be sky)
    blended = i => CG[i] > 183 && CB[i] > 140 && CR[i] - CG[i] < 55;
  const seeSky = i => {
    if (CR[i] <= CG[i] || CR[i] <= 130 || froth(i) || blended(i)) return;
    const b = clamp((HY[i] / 720 * SKYBINS) | 0, 0, SKYBINS - 1) * 4;
    skySum[b] += CR[i]; skySum[b + 1] += CG[i]; skySum[b + 2] += CB[i]; skySum[b + 3]++;
  };
  const halo = [],
    // (the far sea as painted, by small cells: what the laid sea feathers back into)
    seaCells = new Map(),
    cellOf = (x, y) => Math.floor(x / 48) + 64 * Math.floor(y / 20),
    crestFrom = crest ? crest[0][0] - 40 : 0,
    crestTo = crest ? crest[crest.length - 1][0] + 40 : 0;
  for (let i = 0; i < limit; i++) {
    if (FOREIGN.has(CL[i])) continue;
    const x = HX[i], y = HY[i], under = i < UNDER;
    if (rocks.some(p => inPolygon(p, x, y))) {
      bind(i, ROCK, under ? 0.075 : 0.06);
    } else if (crest) {
      const high = at(CREST, x), base = at(TOE, x);
      // (teal water below the horizon gives the far sea its colour: neither foam nor black)
      if (y > horizon && CG[i] > CR[i] + 15 && CB[i] > CR[i] + 15 && lumOf(i) > 45 && lumOf(i) < 150) {
        sea[0] += CR[i]; sea[1] += CG[i]; sea[2] += CB[i]; sea[3]++;
        const key = cellOf(x, y), cell = seaCells.get(key) ?? [0, 0, 0, 0];
        cell[0] += CR[i]; cell[1] += CG[i]; cell[2] += CB[i]; cell[3]++;
        seaCells.set(key, cell);
      }
      // (loose and blended froth about the crest goes with the lip, sunset just under it stays in the
      // sky; close about the crest, bright near-white all goes with it and the rest is repainted)
      const along = x >= crestFrom && x <= crestTo,
        close = along && y < horizon && y > high - 70 && y <= high + 40,
        white = close && y <= high + 10 && froth(i),
        mixed = along && Math.abs(y - high) <= 35 && blended(i);
      if (!white && !mixed &&
        ((y < high - 14 && !(y >= high - 40 && froth(i))) || (y < high + 40 && sunset(i)))) {
        if (close) {
          bind(i, HALO, -1);
          halo.push(i);
        } else seeSky(i);
      } else if (y <= base) {
        const v = (base - y) / (base - high), lip = v > 0.72;
        bind(i, MASS, lip ? (under ? 0.215 : 0.2) : under ? 0.29 : 0.25);
        if (!under) (lip ? lipFine : faceFine).push(i);
      } else if (!water || inPolygon(water, x, y)) bind(i, SHORE, under ? 0.17 : 0.15);
    } else if (water && inPolygon(water, x, y)) bind(i, SWELL, -1);
  }

  // (spray: the lip's own froth, the bright rows first choice; a thinner share of the rest)
  const bright = lipFine.filter(i => lumOf(i) > 165),
    share = Math.min(1, 1500 / (bright.length || 1));
  for (const i of bright) if (fract(KEY[i] * 13.37) < share * 0.75) bind(i, SPRAY, 0.13);
  if (bright.length < 500)
    for (const i of lipFine) if (role[i] === MASS && fract(KEY[i] * 17.91) < 0.12) bind(i, SPRAY, 0.13);

  // (behind: fine face rows laid over what the fallen crest uncovers, the sea level from edge to edge)
  const BX = new Map();
  if (crest) {
    const upper = x => Math.min(at(CREST, x) - 36, horizon),
      span = x => at(CREST, x) + fullDrop(x, power) + 30 - upper(x);
    let area = 0;
    for (let x = 4; x < 960; x += 8) area += 8 * Math.max(0, span(x));
    const donors = faceFine.concat(lipFine.filter(i => role[i] === MASS)),
      want = Math.min(area / 44, donors.length * 0.4), part = want / (donors.length || 1);
    // (sky by height, from the sky the painting shows; below any seen, the nearest above)
    const sky = [];
    let last = null;
    for (let b = 0; b < SKYBINS; b++) {
      const o = b * 4, n = skySum[o + 3];
      if (n) last = [skySum[o] / n, skySum[o + 1] / n, skySum[o + 2] / n];
      sky[b] = last;
    }
    const first = sky.find(Boolean) ?? [190, 165, 170];
    const skyAt = y => sky[clamp((y / 720 * SKYBINS) | 0, 0, SKYBINS - 1)] ?? first;
    const deep = sea[3] ? [sea[0] / sea[3], sea[1] / sea[3], sea[2] / sea[3]] : [50, 105, 125],
      far = skyAt(horizon);
    let j = 0;
    for (const i of donors) {
      if (fract(KEY[i] * 7.31) >= part) continue;
      j++;
      const x = fract(0.5 + j * R2X) * 960,
        y = upper(x) + fract(0.5 + j * R2Y) * Math.max(0, span(x)),
        ocean = y >= horizon,
        // (the laid sea belongs to the moving wave: it thins and takes the painted colour beside it)
        main = smooth(f0 - 120, f0 + 40, x) * (1 - smooth(f1, f1 + 120, x));
      if (ocean && hash(i, 71) >= main) continue;
      const cell = ocean ? seaCells.get(cellOf(x, y)) : null,
        // (broken horizontal bands of pigment, a little hazed at the horizon)
        band = ocean ? 8 * Math.sin(y * 0.23 + 1.6 * Math.sin(x * 0.011 + y * 0.031)) : 0,
        tone = (hash(i, 31) - 0.5) * (ocean ? 16 : 8) + band,
        haze = 0.22 * (1 - smooth(horizon, horizon + 70, y)),
        laid = ocean ? deep.map((c, n) => mix(c, far[n], haze)) : skyAt(y),
        colour = cell ? laid.map((c, n) => mix(cell[n] / cell[3], c, main)) : laid;
      bind(i, ocean ? BACK_SEA : BACK_SKY, ocean ? 0.34 : 0.445);
      BX.set(i, [x, y, colour[0] + tone, colour[1] + tone, colour[2] + tone]);
    }
    // (the sky about the crest: the sunset at its own height, broken in tone)
    for (const i of halo) {
      const x = HX[i], y = HY[i],
        tone = (hash(i, 73) - 0.5) * 12 + 4 * Math.sin(y * 0.19 + 1.5 * Math.sin(x * 0.023));
      BX.set(i, [x, y, ...skyAt(y + (hash(i, 79) - 0.5) * 18).map(c => c + tone)]);
    }
  }

  // ------------------------------------------------------------ EACH MOMENT
  const begin = (t, env = {}) => {
    time = t;
    gain = clamp(env.gain ?? 1, 0, 1.6);
    amp = power * gain;
    boat = env.boat ?? null;
    drawnAt = env.drawnAt ?? null;
    if (!crest) return;
    for (let c = 0; c < COLS; c++) {
      const u = fract(t / period + 0.4 - DELAY[c]), reach = amp * REACH[c];
      FALL[c] = fallen(u);
      DROP[c] = FALL[c] * fullDrop(c * STEP, amp);
      CURL[c] = curled(u) * reach;
      RUSH[c] = rushed(u) * reach;
      FROTH[c] = frothed(u) * Math.min(1, reach);
    }
  };

  // (a surface mark: carried, its stroke turned with the surface, lit by the slope)
  const carry = (i, out, move) => {
    const x = HX[i], y = HY[i];
    move(x, y);
    const dx = ox, dy = oy, since = age;
    move(x + 4, y);
    const xx = (ox - dx) / 4, yx = (oy - dy) / 4;
    move(x, y + 4);
    const xy = (ox - dx) / 4, yy = (oy - dy) / 4,
      tx = TX[i] * (1 + xx) + TY[i] * xy, ty = TX[i] * yx + TY[i] * (1 + yy),
      long = LN[i] / (Math.hypot(tx, ty) || 1);
    out.x = x + dx;
    out.y = y + dy;
    out.dx = tx * long;
    out.dy = ty * long;
    ox = dx;
    oy = dy;
    age = since;
    return yx;
  };

  const tint = (out, r, g, b, w) => {
    out.r = mix(out.r, r, w);
    out.g = mix(out.g, g, w);
    out.b = mix(out.b, b, w);
  };

  const surface = (i, out) => {
    const x = HX[i], y = HY[i], slope = carry(i, out, breaker),
      base = at(TOE, x), v = (base - y) / (base - at(CREST, x)),
      curl = at(CURL, x),
      // (lit where the back turns up to the sky, dark under the throwing lip)
      light = clamp(-slope * 34, -20, 24) * Math.min(1, gain) -
        30 * curl * smooth(0.4, 0.62, v) * (1 - smooth(0.66, 0.8, v)),
      patch = smooth(-0.15, 0.55,
        Math.sin(x * 0.047 + 1.7 * Math.sin(y * 0.038)) + 0.5 * Math.sin(y * 0.083 - x * 0.019)),
      foam = at(FROTH, x) * patch * (1 - smooth(0.22, 0.55, v)) * (1 - smooth(20, 230, y - base));
    out.r += light * 0.75;
    out.g += light;
    out.b += light * 0.9;
    tint(out, 236, 243, 232, clamp(0.82 * foam + 0.4 * curl * smooth(0.78, 0.95, v), 0, 0.9));
    out.size = SZ[i] * (1 + 0.22 * foam);
  };

  const spray = (i, out) => {
    const x = HX[i], u = phase(time, x), h = hash(i, 41), k = hash(i, 43), start = 0.54 + 0.15 * h;
    if (u < start || !gain) {
      surface(i, out);
      // (gone into the foam at the last wave's end, it comes back with the new lip)
      out.opacity = AL[i] * (gain ? smooth(0, 0.16, u) : 1);
      return;
    }
    // (thrown from where the lip was at that moment)
    const fall = fallen(start), curl = curled(start) * amp * at(REACH, x),
      base = at(TOE, x), v = clamp((base - HY[i]) / (base - at(CREST, x)), 0, 1),
      x0 = x + 32 * curl * smooth(0.6, 1, v),
      y0 = HY[i] + fall * fullDrop(x, amp) * v ** 1.6 +
        11 * curl * smooth(0.6, 1, v) ** 2 * Math.sin(x * 0.068 + 1.4 * Math.sin(x * 0.019)),
      force = Math.min(1.25, amp * at(REACH, x)),
      wind = drawnAt ? Number(drawnAt(x0, y0)) || 0 : 0,
      vx = (40 + (k - 0.5) * 210 + 30 * wind) * force,
      vy = -(45 + 225 * hash(i, 47) * hash(i, 53)) * force,
      floor = Math.max(y0 + 12, base - 28 + 72 * hash(i, 59)),
      land = (-vy + Math.sqrt(vy * vy + 2 * GRAVITY * (floor - y0))) / GRAVITY,
      // (eased off the lip: time of flight gathers from rest)
      s = (u - start) * period, eased = s < 0.32 ? s * s / 0.64 : s - 0.16,
      flying = Math.min(eased, land), after = Math.max(0, eased - land),
      apex = Math.exp(-(((flying + vy / GRAVITY) / 0.2) ** 2)),
      // (on landing it keeps a little way, which soon dies)
      slide = (1 - Math.exp(-3 * after)) / 3;
    out.x = x0 + vx * flying + vx * 0.45 * slide;
    out.y = y0 + vy * flying + 0.5 * GRAVITY * flying * flying + 36 * (h - 0.3) * slide;
    const wx = vx * (after ? 0.45 * Math.exp(-3 * after) + 0.1 : 1),
      wy = after ? 0 : vy + GRAVITY * flying,
      speed = Math.hypot(wx, wy) || 1,
      long = after ? 3 + 7 * smooth(0, 0.8, after) : 2 + Math.min(7, speed * 0.018);
    out.dx = (wx / speed) * long;
    out.dy = (wy / speed) * long;
    tint(out, 244, 232, 207, 0.82 * smooth(0, 0.35, s));
    out.size = mix(SZ[i], 0.55 + 0.83 * k * k, smooth(0, 0.3, s)) * (1 + 0.2 * smooth(0, 0.7, after));
    out.opacity = AL[i] * (1 - 0.18 * apex) * (1 - 0.3 * smooth(0, 0.8, after)) * (1 - smooth(0.9, 0.995, u));
  };

  const pose = (i, out) => {
    const what = role[i];
    if (!what) return;
    out.x = HX[i];
    out.y = HY[i];
    out.r = CR[i];
    out.g = CG[i];
    out.b = CB[i];
    out.size = SZ[i];
    out.opacity = AL[i];
    out.dx = TX[i] * LN[i];
    out.dy = TY[i] * LN[i];
    out.bend = 0;
    out.calm = 0.1;
    if (what === ROCK) return;
    if (what === HALO) {
      const [, , r, g, b] = BX.get(i);
      out.r = r;
      out.g = g;
      out.b = b;
      return;
    }
    if (what === BACK_SKY || what === BACK_SEA) {
      const [x, y, r, g, b] = BX.get(i), k = hash(i, 61), ocean = what === BACK_SEA;
      out.x = x;
      out.y = y;
      out.r = r;
      out.g = g;
      out.b = b;
      out.size = (ocean ? 3.2 : 3.5) + 0.9 * k;
      out.opacity = 1;
      out.dx = 15 + 6 * k;
      out.dy = ocean ? 0 : (k - 0.5) * 4;
      out.calm = 0.05;
      const live = clamp(gain, 0.25, 1.6);
      if (!ocean) {
        out.x += 1.4 * Math.sin(time * 0.35 + y * 0.045 + x * 0.008);
      } else if (y > horizon + 5 && hash(i, 67) < 0.09) {
        // (a small pale wavelet, travelling and catching the light)
        const beat = time * 1.3 + k * TAU;
        tint(out, 205, 222, 208, 0.5 + 0.2 * Math.sin(beat));
        out.x += 5 * live * Math.sin(beat * 0.7);
        out.y += 0.8 * live * Math.sin(beat);
        out.dx = 4 + 5 * k;
        out.size = 1.3 + 0.7 * k;
      } else out.x += 2.5 * live * Math.sin(time * 0.9 - y * 0.09 + x * 0.015);
      return;
    }
    if (what === SPRAY) {
      out.calm = 0;
      spray(i, out);
      return;
    }
    if (what === SWELL) {
      const x = HX[i], y = HY[i], slope = carry(i, out, swell),
        patch = smooth(0.05, 0.8, Math.sin(x * 0.031 + y * 0.017 + 2.1 * Math.sin(x * 0.0107 - y * 0.029))),
        foam = smooth(0, 0.04, age) * Math.exp(-4.5 * age) * patch * smooth(0, 34, y - top) * Math.min(1, amp),
        light = clamp(-slope * 80, -22, 26);
      out.r += light * 0.75;
      out.g += light;
      out.b += light * 0.9;
      tint(out, 232, 241, 234, 0.85 * foam);
      out.size = SZ[i] * (1 + 0.25 * foam);
    } else surface(i, out);
    if (boat?.swell && (what === SWELL || what === SHORE)) out.y += boat.swell(HX[i], HY[i]) || 0;
  };

  begin(0);
  return { bound, depth, begin, pose };
}
