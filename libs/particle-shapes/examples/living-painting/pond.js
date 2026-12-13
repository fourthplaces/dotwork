// Pond water for The Little Voyager. Game layer: pure, deterministic in t, no painting overlay.
//
// Waves live on the water plane (u = x - cx, v = (y - cy) / squash), where ripples are circles.
// Damped packets are born under the bobbing leaf, remember where they were born, and their
// heights add. Some gold pigment also rides rays outward and resets while invisible.
//
// out.bend is the midpoint sagitta along (-dy, dx) / |(dx, dy)|.
// out.light is in the same units as CR/CG/CB (0..1 or 0..255, detected at setup).

const TAU = Math.PI * 2;
const LEAF_ROLE = 8;
const LEAF_RADIUS = 170; // equivalent disk radius the contacts were authored for, px
const MIN_LEAF_SAMPLE = 8; // fewer marks than this say nothing about size
const PERIOD = TAU / 0.8 / 3; // three contacts per leaf bob
const BIRTH_RADIUS = 140;
const REACH = 900; // farthest plane radius a packet travels to
const HALF_WIDTH = 58; // finite front: a packet is exactly flat beyond this
const WAVENUMBER = TAU / 72;
const HEIGHT = 7;
const CONTACT_X = [-42, 54, 6];
const CONTACT_Y = [4, -3, 9];

const clamp = (x, lo, hi) => (x < lo ? lo : x > hi ? hi : x);
const smooth = (x) => {
  const t = clamp(x, 0, 1);
  return t * t * (3 - 2 * t);
};
const fract = (x) => x - Math.floor(x);
const hash = (a, b) => fract(Math.sin(a * 12.9898 + b * 78.233) * 43758.5453);
const positive = (x, fallback) => (Number.isFinite(x) && x > 0 ? x : fallback);

// Where the leaf marks sit, and how large they are compared with the authored leaf.
// The radius is that of the uniform disk with the same RMS spread: sqrt(2 * mean d²).
function findLeaf({ CL, HX, HY }, count, x, y) {
  let n = 0;
  let sx = 0;
  let sy = 0;
  let sq = 0;
  for (let i = 0; CL && i < count; i++) {
    if (CL[i] !== LEAF_ROLE) continue;
    n++;
    sx += HX[i];
    sy += HY[i];
    sq += HX[i] * HX[i] + HY[i] * HY[i];
  }
  if (!n) return { x, y, scale: 1 };
  const mx = sx / n;
  const my = sy / n;
  const spread = Math.max(sq / n - mx * mx - my * my, 0);
  const scale = n < MIN_LEAF_SAMPLE ? 1 : clamp(Math.sqrt(2 * spread) / LEAF_RADIUS, 0.4, 2.5);
  return { x: mx, y: my, scale };
}

// Summed height and plane-space gradient of damped wave packets at plane point (u, v). Each packet i
// was born at (su[i], sv[i]), has travelled out to radius front[i] and stands amp[i] high.
export function packetSurface({ su, sv, front, amp }, u, v, out) {
  let h = 0;
  let gu = 0;
  let gv = 0;
  for (let s = 0; s < su.length; s++) {
    const du = u - su[s];
    const dv = v - sv[s];
    const d = Math.sqrt(du * du + dv * dv);
    const x = d - front[s];
    if (x <= -HALF_WIDTH || x >= HALF_WIDTH || d < 1e-6) continue;
    const q = 1 - (x / HALF_WIDTH) ** 2;
    const env = q * q * q;
    const cos = Math.cos(WAVENUMBER * x);
    const slope =
      amp[s] * (((-6 * x) / HALF_WIDTH ** 2) * q * q * cos - env * WAVENUMBER * Math.sin(WAVENUMBER * x));
    h += amp[s] * env * cos;
    gu += (slope * du) / d;
    gv += (slope * dv) / d;
  }
  out.h = h;
  out.gu = gu;
  out.gv = gv;
  return out;
}

export function pond(config, rows, count) {
  const [cx, cy] = config.center ?? [473, 379];
  const squash = positive(config.squash, 0.47);
  // The floor bounds the packet count, which grows as 1 / speed.
  const speed = Math.max(positive(config.speed, 40), 1);
  const { HX, HY, KEY, CR, CG, CB, LN, TX, TY } = rows;
  const leaf = findLeaf(rows, count, cx, cy);

  const life = (REACH - BIRTH_RADIUS) / speed;
  const slots = Math.ceil(life / PERIOD) + 1;
  const born = new Float64Array(slots);
  const su = new Float64Array(slots);
  const sv = new Float64Array(slots);
  const front = new Float64Array(slots);
  const amp = new Float64Array(slots);

  let scale = 1;
  for (let i = 0; i < count; i++) if (Math.max(CR[i], CG[i], CB[i]) > 1.5) scale = 255;

  const gold = new Uint8Array(count);
  const rides = new Uint8Array(count);
  const hold = new Float32Array(count); // how much the surface may move a mark
  const run = new Float32Array(count); // travel length, screen px
  const cycle = new Float32Array(count); // travel duration, s
  const phase = new Float32Array(count);

  for (let i = 0; i < count; i++) {
    const r = CR[i] / scale;
    const g = CG[i] / scale;
    const b = CB[i] / scale;
    const u = HX[i] - cx;
    const v = (HY[i] - cy) / squash;
    const rho = Math.hypot(u, v);
    const theta = Math.atan2(v, u);
    const key = hash(KEY[i], i + 1);

    gold[i] = r > 0.45 && g > r * 0.62 && g < r * 1.08 && b < g * 0.76 ? 1 : 0;
    const shadow = r > g && g > b && r < 0.5;
    const nearLeaf = smooth((Math.hypot(HX[i] - leaf.x, (HY[i] - leaf.y) / squash) - 160 * leaf.scale) / 200);
    hold[i] = gold[i] ? 1 : shadow ? 0.06 + 0.34 * nearLeaf : 0.55;
    rides[i] = gold[i] && rho > 40 && key > 0.32 ? 1 : 0;

    // Smooth in space so neighbouring flecks read as one group, varied so groups never pulse together.
    run[i] = clamp(100 + 34 * Math.sin(theta * 3 + 1.7) + 12 * (key - 0.5), 60, 140);
    cycle[i] = run[i] / (speed * (0.5 + 0.08 * Math.sin(theta * 2 + rho / 130)));
    phase[i] = fract(rho / 190 + 0.23 * Math.sin(theta * 5) + 0.11 * Math.sin(theta * 2 + 2) + 0.14 * key);
  }

  let now = 0;

  function begin(t) {
    now = t;
    const latest = Math.floor(t / PERIOD);
    for (let s = 0; s < slots; s++) {
      const k = latest - s;
      const te = k * PERIOD;
      const age = t - te;
      const contact = ((k % 3) + 3) % 3;
      const angle = 0.06 * Math.sin(0.5 * te);
      born[s] = te;
      const ox = CONTACT_X[contact] * leaf.scale;
      su[s] = leaf.x + ox * Math.cos(angle) - cx;
      sv[s] =
        (leaf.y + 2.5 * Math.sin(0.8 * te) + ox * Math.sin(angle) + CONTACT_Y[contact] * leaf.scale - cy) / squash;
      front[s] = BIRTH_RADIUS + speed * age;
      amp[s] =
        (HEIGHT * smooth(age / 1.2) * smooth((life - age) / 4)) / Math.sqrt(1 + (speed * age) / 260);
    }
  }

  const waves = { su, sv, front, amp };
  const surface = (u, v, out) => packetSurface(waves, u, v, out);

  const water = { h: 0, gu: 0, gv: 0 };

  function pose(i, out) {
    const hu = HX[i] - cx;
    const hv = (HY[i] - cy) / squash;
    const rho = Math.hypot(hu, hv);
    const ru = rho > 1e-6 ? hu / rho : 1;
    const rv = rho > 1e-6 ? hv / rho : 0;

    let u = hu;
    let v = hv;
    let opacity = 1;
    let size = 1;
    let length = 1;

    if (rides[i]) {
      const p = fract(now / cycle[i] + phase[i]);
      const onScreen = Math.hypot(ru, rv * squash); // screen px per plane px along this ray
      const q = Math.max(((p - 0.35) * run[i]) / onScreen, 20 - rho);
      u += ru * q;
      v += rv * q;
      opacity = smooth(p / 0.16) * smooth((1 - p) / 0.28);
      const breaking = smooth((p - 0.45) / 0.55);
      length = 1.12 - 0.5 * breaking;
      size = 1.08 - 0.28 * breaking;
    }

    surface(u, v, water);
    const k = hold[i];
    const radius = Math.max(Math.hypot(u, v), 1);
    const ou = u / radius;
    const ov = v / radius;
    const radialSlope = water.gu * ou + water.gv * ov;
    const tangentSlope = water.gv * ou - water.gu * ov;
    const sway = k * 0.5 * Math.sin(0.37 * now + rho / 61 + Math.atan2(hv, hu) * 3);

    // Crests lift and push outward; troughs settle back.
    const push = k * (0.9 * water.h - 3 * radialSlope) + sway;
    out.x = cx + u + ou * push;
    out.y = cy + (v + ov * push) * squash - k * 0.65 * water.h;

    // Ellipse tangent on screen, blended toward the painted direction for non-gold pigment.
    let ax = -ov;
    let ay = ou * squash;
    let norm = Math.hypot(ax, ay) || 1;
    ax /= norm;
    ay /= norm;
    const painted = Math.hypot(TX[i], TY[i]);
    if (painted > 1e-6) {
      if (ax * TX[i] + ay * TY[i] < 0) {
        ax = -ax;
        ay = -ay;
      }
      if (!gold[i]) {
        ax = 0.25 * ax + (0.75 * TX[i]) / painted;
        ay = 0.25 * ay + (0.75 * TY[i]) / painted;
        norm = Math.hypot(ax, ay) || 1;
        ax /= norm;
        ay /= norm;
      }
    }
    const tilt = clamp(tangentSlope * 0.45 * k, -0.3, 0.3);
    const cos = Math.cos(tilt);
    const sin = Math.sin(tilt);
    const dirX = ax * cos - ay * sin;
    const dirY = ax * sin + ay * cos;
    const crest = clamp(water.h / HEIGHT, -1, 1);
    const full = LN[i] * length * (1 + 0.32 * k * crest);
    out.dx = dirX * full;
    out.dy = dirY * full;

    const outward = -dirY * ou + dirX * ov * squash >= 0 ? 1 : -1;
    out.bend = outward * (Math.min(5, (full * full) / (8 * radius)) + k * 0.3 * water.h);
    out.opacity = opacity * (1 + 0.1 * k * Math.min(crest, 0));
    out.size = size * (1 + 0.14 * k * crest);
    // Light falls from the upper left: facing slopes and crests catch it.
    out.light = scale * k * clamp(0.1 * crest + 0.12 * (water.gu * 0.6 + water.gv * 0.8), -0.1, 0.18);
    return out;
  }

  // Analytic water at a screen position, for the time last given to begin().
  function sample(x, y, out = { h: 0, gu: 0, gv: 0 }) {
    return surface(x - cx, (y - cy) / squash, out);
  }

  // Live wave packets, newest first. radius is in plane px; x, y is the screen birthplace.
  function packets() {
    return Array.from(born, (t, s) => ({
      born: t,
      x: cx + su[s],
      y: cy + sv[s] * squash,
      radius: front[s],
      amplitude: amp[s],
    }));
  }

  begin(0);
  return { begin, pose, sample, packets };
}
