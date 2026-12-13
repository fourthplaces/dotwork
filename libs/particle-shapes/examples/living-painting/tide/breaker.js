// Main curling swell and the small counter-breaker. Pure function of t, 12 s seamless loop.
// Material coords: u runs along the crest, v climbs the face (0 toe, 1 lip).
// Each element has a local "age" (seconds from full height); every age window
// is faded to zero at both ends, so wrapping never pops.

const W = 960;
const LOOP = 12;
const TAU = Math.PI * 2;
const DEFAULTS = { height: 1, peel: 1, foam: 1 };

// 45,000 total.
const COUNT = {
  under: 4300, face: 14000, lip: 7600, curtain: 3000, spray: 2500, suds: 4400,
  smallFace: 5400, smallFoam: 3800,
};

const clamp = (v, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
const smooth = (a, b, v) => {
  const q = clamp((v - a) / (b - a));
  return q * q * (3 - 2 * q);
};
const mix = (a, b, q) => a + (b - a) * q;
const fract = (v) => v - Math.floor(v);
const gauss = (x, c, w) => Math.exp(-(((x - c) / w) ** 2));
const wrapAge = (t, start) => ((((t - start) % LOOP) + LOOP) % LOOP) + start;

function hash(i, salt) {
  let h = Math.imul(i + 1, 0x9e3779b1) ^ Math.imul(salt + 7, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 16), 0x7feb352d);
  h = Math.imul(h ^ (h >>> 15), 0x846ca68b);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

// Smooth 1D value noise.
function noise(x, salt) {
  const i = Math.floor(x);
  return mix(hash(i, salt), hash(i + 1, salt), smooth(0, 1, x - i));
}

// Multi-scale noise along the crest, contrast-stretched back to 0..1.
function ragged(u, salt) {
  const n = 0.6 * noise(u / 67, salt) + 0.28 * noise(u / 29, salt + 100)
    + 0.12 * noise(u / 11, salt + 200);
  return clamp(0.5 + (n - 0.5) * 1.7);
}

function ramp(stops, q) {
  const p = clamp(q) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(p));
  const f = p - i;
  return [0, 1, 2].map((c) => mix(stops[i][c], stops[i + 1][c], f));
}

const WATER = [
  [18, 61, 74], [21, 72, 84], [33, 100, 105], [51, 118, 123], [88, 142, 118], [164, 180, 104],
];
const FOAM = [[119, 157, 157], [195, 199, 186], [255, 233, 200], [255, 249, 220]];
const SILVER = [208, 218, 214];

// ---- hero swell ----------------------------------------------------------

const heroDelay = (x) => 1.5 * (x / W - 0.5) + 0.22 * Math.sin(x * 0.011 + 0.8);

function heroProfile(x) {
  return 262
    - 184 * gauss(x, 383, 208)
    - 50 * gauss(x, 520, 125)
    - 40 * gauss(x, 607, 48)
    - 17 * gauss(x, 190, 66)
    + 9 * Math.sin(x * 0.029 + 1.1) + 5 * Math.sin(x * 0.071);
}

const heroToe = (x) => 414 - 58 * smooth(130, 480, x) + 30 * gauss(x, 720, 170)
  + 11 * Math.sin(x * 0.019 + 2) + 6 * Math.sin(x * 0.047);

// Frame of one crest column at a given local age.
function heroColumn(x, age, c) {
  const rise = smooth(-8, -0.1, age) ** 1.25;
  const fall = smooth(0.15, 3.5, age);
  const ground = 238 + 62 * smooth(-8, 0.5, age) + 45 * fall;
  const full = 300 - (300 - heroProfile(x)) * c.height;
  const top = mix(ground, full, rise * (1 - 0.9 * fall));
  const toe = mix(ground + 34, heroToe(x), smooth(-7.5, -1.5, age)) + 30 * smooth(0, 3.8, age);
  const curl = smooth(-2.8, 1.7, age) * c.peel * (0.55 + 0.75 * gauss(x, 405, 270));
  return { top, toe, curl, rise };
}

// Concave face that rolls over toward the lower right at the lip.
function facePoint(u, v, col, out) {
  const over = smooth(0.76, 1, v);
  const h = col.toe - col.top;
  out.x = u - 105 * (1 - v) ** 2 + 30 * v * v
    + over * over * 62 * col.curl
    + 14 * Math.sin(v * 4.6 + u * 0.017);
  out.y = col.toe - h * v ** 1.3 + over ** 3 * Math.min(h * 0.36, 58) * col.curl;
  return out;
}

export function heroCrest(x, t, controls = DEFAULTS) {
  const c = { ...DEFAULTS, ...controls };
  const age = wrapAge(t - heroDelay(x), -8);
  const col = heroColumn(x, age, c);
  const p = facePoint(x, 1, col, {});
  return { x: p.x, y: p.y, top: col.top, toe: col.toe, curl: col.curl, age };
}

// ---- small counter-breaker (travels right to left) -------------------------

const smallDelay = (x) => 1.8 + 1.7 * ((480 - x) / W);

function smallColumn(x, age, c) {
  const rise = smooth(-6.5, -0.4, age);
  const fall = smooth(0.2, 3.2, age);
  const ridge = 363 + 96 * smooth(0, 1, (480 - x) / 430) + 34 * smooth(560, 960, x)
    + 0.05 * (480 - x)
    + 26 * (noise(x / 53, 96) - 0.5) + 11 * (noise(x / 19, 97) - 0.5);
  const advance = 66 * smooth(-1.8, 4.5, age) - 28 * (1 - smooth(-6.5, -1.8, age));
  // Separate heaps with low gaps between them.
  const heap = 0.3 + 0.95 * smooth(0.25, 0.72, noise(x / 112, 98));
  const lift = (30 + 27 * gauss(x, 450, 260)) * heap * c.height;
  const toe = ridge + advance + 36;
  const top = toe - 14 - lift * rise * (1 - 0.85 * fall);
  const curl = smooth(-1.8, 1.4, age) * c.peel;
  return { top, toe, curl, rise };
}

function smallPoint(u, v, col, out) {
  const over = smooth(0.68, 1, v);
  const h = col.toe - col.top;
  out.x = u + 75 * (1 - v) ** 2 - 40 * over * over * col.curl + 7 * Math.sin(v * 5 + u * 0.03);
  out.y = col.toe - h * v ** 1.25 + over ** 3 * h * 0.4 * col.curl;
  return out;
}

export function breakerCrest(x, t, controls = DEFAULTS) {
  const c = { ...DEFAULTS, ...controls };
  const age = wrapAge(t - smallDelay(x), -6.5);
  const col = smallColumn(x, age, c);
  const p = smallPoint(x, 1, col, {});
  return { x: p.x, y: p.y, top: col.top, toe: col.toe, curl: col.curl, age };
}

// ---- drawing ----------------------------------------------------------------

function seeds(n, salt) {
  return Array.from({ length: n }, (_, i) => ({
    // Stratified along the crest, spilling past both edges.
    u: -70 + 1100 * ((i + hash(i, salt)) / n),
    a: hash(i, salt + 1),
    b: hash(i, salt + 2),
    c: hash(i, salt + 3),
    d: hash(i, salt + 4),
    key: hash(i, salt + 5),
    gate: hash(i, salt + 6),
  }));
}

// Irregular froth heads riding the hero lip; some throw jagged spikes upward.
const KNOTS = Array.from({ length: 40 }, (_, k) => {
  const u = 225 + 300 * ((k + 0.9 * hash(k, 120)) / 40);
  const weight = smooth(0.3, 0.68, ragged(u, 121)) * (0.35 + 0.65 * gauss(u, 365, 115));
  return {
    u,
    weight,
    up: -8 + 36 * hash(k, 122) ** 1.6 * (0.4 + weight),
    radius: 6 + 15 * hash(k, 123) * (0.5 + weight),
    spike: 14 + 46 * hash(k, 124) ** 2,
    lean: 0.15 + 0.9 * hash(k, 125),
  };
});

export function breakers(art) {
  void art; // Original procedural water: the reference pixels are never warped.
  const under = seeds(COUNT.under, 10);
  const face = seeds(COUNT.face, 20);
  const lip = seeds(COUNT.lip, 30);
  const curtain = seeds(COUNT.curtain, 40);
  const spray = seeds(COUNT.spray, 50);
  const smallFace = seeds(COUNT.smallFace, 60);
  const smallFoam = seeds(COUNT.smallFoam, 70);
  const suds = seeds(COUNT.suds, 130);

  return function draw(t, controls, put) {
    const c = { ...DEFAULTS, ...controls };
    const time = ((t % LOOP) + LOOP) % LOOP;
    const p = { x: 0, y: 0 };
    const q = { x: 0, y: 0 };
    // Foam control: share of particles alive, their size and their strength.
    const density = c.foam < 1
      ? mix(0.1, 0.86, clamp((c.foam - 0.3) / 0.7))
      : mix(0.86, 1, clamp((c.foam - 1) / 0.4));
    const body_ = 0.7 + 0.3 * c.foam;
    const strength = clamp(0.5 + 0.45 * c.foam);

    const stroke = (x, y, tx, ty, len, size, rgb, opacity, key) => {
      if (opacity < 0.015) return;
      const n = Math.hypot(tx, ty) || 1;
      put(x, y, (tx / n) * len, (ty / n) * len, size, rgb[0], rgb[1], rgb[2], Math.min(1, opacity), key);
    };

    // Water body: strokes climb along curved face paths.
    const body = (list, small, broad, cycles) => {
      for (const s of list) {
        const age = wrapAge(time - (small ? smallDelay(s.u) : heroDelay(s.u)), small ? -6.5 : -8);
        const life = small
          ? smooth(-6.5, -4.6, age) * (1 - smooth(2.6, 5.5, age))
          : smooth(-8, -5.8, age) * (1 - smooth(1.5, 4, age));
        if (life < 0.015) continue;
        const col = (small ? smallColumn : heroColumn)(s.u, age, c);
        const point = small ? smallPoint : facePoint;
        const v = fract(s.a + (cycles * time) / LOOP);
        const u = s.u + (s.b - 0.5) * (broad ? 18 : 6);
        point(u, v, col, p);
        point(u, v + 0.025, col, q);
        const tx = q.x - p.x;
        const ty = q.y - p.y;
        // Striations twist with height; clumps of darker and lighter paint.
        const band = noise((u + 70 * v * v) / 15, 3) - 0.5;
        const wide = noise((u - 120 * v) / 74, 4) - 0.5;
        let tone = 0.2 + 0.16 * v + band * 0.55 + wide * 0.42 + (s.c - 0.5) * 0.18;
        tone -= 0.3 * gauss(v, 0.69, 0.13) * col.curl; // undercut shadow
        tone += 0.62 * smooth(0.8, 0.98, v) * (0.55 + 0.45 * noise(u / 38, 5))
          * (small ? 0.2 + 0.8 * ragged(u, 99) : 1);
        let rgb = ramp(WATER, tone);
        const glint = !broad && s.d > 0.965 && band > 0.1;
        if (glint) rgb = ramp(FOAM, 0.25 + s.c * 0.7);
        // Twinkling flecks of thrown water down the dark face.
        const sparkle = !broad && !small && s.key > 0.972 && v > 0.2 && v < 0.85;
        const twinkle = sparkle ? Math.max(0, Math.sin((TAU * 7 * time) / LOOP + s.b * TAU)) ** 3 : 0;
        // Feather the toe and both wrap ends into the ocean below.
        const rim = small ? 0.76 + 0.19 * noise(u / 23, 100) : 0.94;
        const edge = smooth(0, 0.2, v) * (1 - smooth(rim, 1, v));
        const wobble = (s.d - 0.5) * (broad ? 7 : 3);
        stroke(
          p.x + wobble, p.y + (s.b - 0.5) * 5, tx, ty,
          sparkle ? 3 : glint ? 5 : broad ? 16 : 7 + 8 * s.c,
          broad ? 2.45 : sparkle ? 0.7 : glint ? 1.1 : 1.6,
          sparkle ? ramp(FOAM, 0.7 + 0.3 * s.c) : rgb,
          life * edge * (sparkle ? twinkle * strength : broad ? 0.82 : 0.9), s.key,
        );
      }
    };

    body(under, false, true, 1);
    body(face, false, false, 2);

    // Lip foam: rides the crest, pitches off ballistically, then rolls in as a bank.
    // Everything that varies along the crest is smooth in u, so sheets stay joined.
    const G = 118;
    const foamPass = (list, hanging) => {
      for (const s of list) {
        if (s.gate > density) continue;
        const u = s.u + (s.b - 0.5) * 16;
        const age = wrapAge(time - heroDelay(u), -4);
        const life = smooth(-4, -2.2, age) * (1 - smooth(4.4 + 2.4 * s.d, 8, age));
        if (life < 0.015) continue;
        const launch = (hanging ? 0.5 : 0.05) + 0.85 * ragged(u, 81) + 0.45 * s.c;
        const col = heroColumn(u, Math.min(age, launch), c);
        // Ragged thickness, heavier on the arch sweeping down to the left.
        const amount = smooth(0.15, 0.8, ragged(u, 95));
        const thick = (0.055 + 0.17 * noise(u / 57, 82) ** 2 + 0.08 * gauss(u, 275, 150))
          * (0.45 + 0.9 * amount);
        const finger = noise(u / 19, 83) ** 4;
        let v = 1.005 - thick * s.a * s.a;
        if (hanging) v = 0.99 - s.a ** 1.5 * (0.12 + 0.55 * finger) * (0.35 + 0.65 * col.curl);
        facePoint(u, v, col, p);
        facePoint(u, v - 0.035, col, q);
        let x = p.x + (s.c - 0.5) * 9;
        let y = p.y + (s.d - 0.5) * 9 - (hanging ? 0 : 7 * noise(u / 12, 84) * s.b)
          + (noise(u / 7 + s.a * 3, 93) - 0.5) * 10;
        const twist = (noise(u / 11 + s.a * 2, 94) - 0.5) * 1.7;
        let tx = p.x - q.x;
        let ty = p.y - q.y;
        [tx, ty] = [tx * Math.cos(twist) - ty * Math.sin(twist), tx * Math.sin(twist) + ty * Math.cos(twist)];
        let spread = 0;
        let falling = 0;
        const tau = age - launch;
        if (tau > 0) {
          const vx = (24 + 52 * ragged(u, 85) + 54 * (s.c - 0.5)) * c.peel;
          const vy = 12 + 44 * ragged(u, 86) * s.b + 22 * (s.d - 0.5);
          const floor = Math.max(y + 20, col.toe - 8 + 46 * s.a * s.a + 22 * (ragged(u, 87) - 0.5));
          const hit = (vy + Math.sqrt(vy * vy + 2 * G * (floor - y))) / G;
          const air = Math.min(tau, hit);
          const ground = Math.max(0, tau - hit);
          const settle = 1 - Math.exp(-ground / 1.5);
          const hop = Math.sin(Math.min(Math.PI, ground * (2.1 + s.b))) * Math.exp(-ground * 0.7);
          spread = smooth(0, 1.4, ground);
          // Cloud opens up in flight so the sheet never reads as columns.
          const open = smooth(0, 1.1, tau);
          falling = smooth(0, 0.8, tau) * (1 - spread);
          x += vx * air + settle * ((s.c - 0.5) * 115 + 30 * (ragged(u, 88) - 0.4))
            + open * (s.key - 0.5) * 46;
          y += -vy * air + 0.5 * G * air * air + open * (s.gate / density - 0.5) * 30
            + settle * (30 + 62 * s.d) - hop * (12 + 40 * s.a * ragged(u, 89));
          // Churn that starts from zero at launch.
          const churn = 13 * smooth(0, 1.2, tau);
          x += churn * Math.sin(tau * (2.3 + 2 * s.d) + s.key * TAU);
          y += churn * 0.6 * Math.cos(tau * (2.9 + s.b) + s.a * TAU);
          // Strokes follow the tumbling froth more than the straight drop.
          const turn = smooth(0, 0.7, tau);
          const flyX = vx + 34 + 50 * Math.cos(s.key * TAU + tau * 2);
          const flyY = 0.3 * (-vy + G * air) + 34 * Math.sin(s.key * TAU + tau * 2);
          tx = mix(mix(tx * 8, flyX, turn), Math.cos(s.key * TAU) + 1.4, spread);
          ty = mix(mix(ty * 8, flyY, turn), 0.6 * Math.sin(s.key * TAU), spread);
        }
        const shade = 0.82 - 0.8 * s.a * s.a + 0.45 * (noise(u / 14 + v * 9, 90) - 0.5)
          + (s.c - 0.5) * 0.3 - 0.12 * spread * s.b - 0.24 * (1 - amount);
        const fleck = s.d > 0.8;
        const slab = !fleck && s.b > 0.84;
        stroke(
          x, y, tx, ty,
          (fleck ? 4 : slab ? 9 + 6 * s.c : 6 + 8 * s.b) * (1 - 0.35 * falling),
          (fleck ? 0.85 : slab ? 2.45 : 1.6) * body_,
          ramp(FOAM, shade),
          life * strength * (hanging ? 0.85 : 0.95) * (0.65 + 0.35 * amount) * (1 - 0.3 * spread * s.c),
          s.key,
        );
      }
    };

    foamPass(curtain, true);
    foamPass(lip, false);

    // Suds heaped above the lip, ragged spikes and backlit spray torn off them.
    const knotFrames = KNOTS.map((k) => {
      const age = wrapAge(time - heroDelay(k.u), -6);
      const force = smooth(-3, -0.7, age) * (1 - smooth(0.7, 2.8, age)) * k.weight;
      const edge = facePoint(k.u, 1, heroColumn(k.u, age, c), {});
      return { x: edge.x, y: edge.y + 46 * smooth(0, 2.6, age) ** 1.5, force };
    });
    for (let i = 0; i < suds.length; i++) {
      const s = suds[i];
      if (s.gate > density) continue;
      const index = i % KNOTS.length;
      const k = KNOTS[index];
      const f = knotFrames[index];
      if (f.force < 0.015) continue;
      const kind = fract(s.key * 13.7);
      const bright = ramp(FOAM, 0.68 + 0.32 * s.c);
      const rgb = s.d > 0.72 ? SILVER : bright;
      const bob = Math.sin((TAU * 5 * time) / LOOP + index * 2.4);
      if (kind < 0.56) {
        const angle = s.a * TAU;
        const r = k.radius * Math.sqrt(s.b) * (0.7 + 0.6 * noise(s.a * 9 + index * 3, 126));
        stroke(
          f.x + Math.cos(angle) * r * 1.35 + 1.5 * bob,
          f.y - k.up + Math.sin(angle) * r * 0.75,
          -Math.sin(angle) + 0.6, Math.cos(angle) * 0.6 - 0.2,
          3 + 7 * s.c,
          (s.d > 0.9 ? 2.45 : s.b > 0.75 ? 0.85 : 1.6) * body_,
          r > k.radius * 0.7 ? rgb : bright,
          clamp(f.force * 1.8) * strength, s.key,
        );
      } else if (kind < 0.73) {
        // Tapered, kinked spike reaching up and to the right.
        const h = s.b * s.b;
        const reach = k.spike * (0.85 + 0.15 * bob);
        const kink = (noise(h * 4 + index * 5, 127) - 0.5) * 13;
        stroke(
          f.x + reach * k.lean * h + kink + (s.a - 0.5) * 9 * (1 - h),
          f.y - k.up - reach * h + (s.c - 0.5) * 4,
          k.lean + kink * 0.04, -1,
          3 + 6 * (1 - h),
          (h > 0.6 ? 0.7 : 1.6) * body_,
          rgb, clamp(f.force * 1.6) * (1 - 0.55 * h) * strength, s.key,
        );
      } else {
        const life = fract(s.b + (5 * time) / LOOP);
        const vx = 28 + 105 * s.c * s.c;
        const vy = 34 + 66 * s.d;
        stroke(
          f.x + (s.a - 0.5) * 16 + vx * life,
          f.y - k.up - vy * life + 42 * life * life,
          vx, -vy + 84 * life,
          2 + 6 * (1 - life),
          0.7 * body_,
          ramp(FOAM, 0.72 + 0.28 * s.a),
          clamp(f.force * 1.5) * Math.sin(Math.PI * life) * (1 - 0.4 * s.c) * strength, s.key,
        );
      }
    }

    // Wind-torn spindrift, backlit toward the upper right. Three lives per loop.
    for (const s of spray) {
      if (s.gate > density) continue;
      const u = 110 + 690 * fract(s.u / 1100 + 0.37 * s.a);
      const age = wrapAge(time - heroDelay(u), -6);
      const force = smooth(-3, -0.6, age) * (1 - smooth(0.8, 3.2, age));
      if (force < 0.015) continue;
      const life = fract(s.b + (4 * time) / LOOP);
      facePoint(u, 0.98, heroColumn(u, age, c), p);
      const vx = 30 + 140 * s.c * s.c;
      const vy = 28 + 96 * s.d * s.d;
      stroke(
        p.x + vx * life + 7 * Math.sin(life * 9 + s.key * TAU),
        p.y - vy * life + 56 * life * life,
        vx, -vy + 112 * life,
        3 + 6 * (1 - life),
        0.7 * body_,
        ramp(FOAM, 0.6 + 0.4 * s.a),
        force * Math.sin(Math.PI * life) * (1 - 0.5 * s.c) * strength * 0.8,
        s.key,
      );
    }

    body(smallFace, true, false, 2);

    for (const s of smallFoam) {
      if (s.gate > density) continue;
      const u = s.u + (s.b - 0.5) * 14;
      const age = wrapAge(time - smallDelay(u), -5);
      const life = smooth(-3.6, -1.8, age) * (1 - smooth(3.6 + 2 * s.d, 7, age));
      const patch = smooth(0.34, 0.68, ragged(u, 91));
      if (life * patch < 0.015) continue;
      const col = smallColumn(u, Math.min(age, 0.5), c);
      // Each froth group spills diagonally down its own flank.
      const spill = noise(u / 43, 101);
      const v = 1.01 - s.a * s.a * (0.12 + 0.62 * noise(u / 21, 92) ** 2) - 0.2 * spill * s.c;
      smallPoint(u, v, col, p);
      smallPoint(u, v - 0.05, col, q);
      const tau = Math.max(0, age - 0.5 * s.c);
      const run = 1 - Math.exp(-tau / 1.7);
      const hop = Math.sin(Math.min(Math.PI, tau * 2.4)) * Math.exp(-tau * 0.6);
      const spread = smooth(0, 1.5, tau);
      const x = p.x + (s.c - 0.5) * 14 + run * (-34 * c.peel + (s.c - 0.5) * 90);
      const y = p.y + (s.d - 0.5) * 10 + run * (38 + 42 * s.a) - hop * 19 * s.b
        - 11 * noise(u / 9 + s.a * 2, 102) * s.b * patch;
      stroke(
        x, y,
        mix(p.x - q.x, -1.5, spread), mix(p.y - q.y, Math.sin(s.key * TAU) * 0.7, spread),
        3 + 8 * s.b,
        (s.d > 0.78 ? 0.85 : s.d < 0.08 ? 2.45 : 1.6) * body_,
        ramp(FOAM, 0.82 - 0.7 * s.a + (s.c - 0.5) * 0.35),
        life * patch * strength * 0.92,
        s.key,
      );
    }
  };
}
