/* A small far-off murmuration, painted with a few borrowed sky dabs: two wing strokes and a body each.
   The steering is stepped once, at the making, over one loop, so any time can be asked for. Pure. */
const SKY = 1, SKYBED = 14, UNDER = 13000, PARTS = 3, PERIOD = 48, DT = 1 / 20, BLEND = 6, APART = 24;
const TAU = Math.PI * 2;
// (bodies as drawn are eased at least this far apart, in so many passes)
const ROOM = 2.6, PASSES = 8;
const DEFAULTS = { count: 22, center: [480, 221], span: 118, speed: 30 };

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v),
  fract = v => v - Math.floor(v),
  hash = (i, s) => fract(Math.sin(i * 12.9898 + s * 78.233) * 43758.5453);

// (cohesion, separation and alignment about a shared moving middle; recorded as x, y, vx, vy)
const steer = (birds, span) => {
  const lead = Math.round(BLEND / DT), loop = Math.round(PERIOD / DT), warm = loop - lead,
    state = new Float64Array(birds * 4), next = new Float64Array(birds * 4),
    track = new Float32Array((lead + loop) * birds * 4), rx = span / 2, ry = span * 0.23;
  for (let b = 0; b < birds; b++) {
    const r = Math.sqrt((b + 0.5) / birds), a = b * 2.39996;
    state[b * 4] = r * rx * Math.cos(a);
    state[b * 4 + 1] = r * ry * Math.sin(a);
  }
  for (let step = -warm - lead; step < loop; step++) {
    const t = step * DT;
    let mx = 0, my = 0, mvx = 0, mvy = 0;
    for (let b = 0; b < birds * 4; b += 4) {
      mx += state[b] / birds; my += state[b + 1] / birds;
      mvx += state[b + 2] / birds; mvy += state[b + 3] / birds;
    }
    for (let b = 0; b < birds; b++) {
      const o = b * 4, x = state[o], y = state[o + 1], vx = state[o + 2], vy = state[o + 3],
        // (each wanders its own way, a whole number of times a loop)
        wa = (TAU * t * (3 + (b % 5))) / PERIOD + hash(b, 3) * TAU,
        wb = (TAU * t * (4 + (b % 7))) / PERIOD + hash(b, 5) * TAU;
      let ax = (mx - x) * 0.12 - mx * 0.5 + (mvx - vx) * 0.7 - vx * 0.25 + 7 * Math.sin(wa),
        ay = (my - y) * 0.2 - my * 0.5 + (mvy - vy) * 0.7 - vy * 0.25 + 4 * Math.sin(wb);
      // (soft walls of the flock's own shape)
      const out = Math.hypot(x / rx, y / ry) - 1;
      if (out > 0) {
        ax -= x * out * 1.5;
        ay -= y * out * 1.5;
      }
      for (let k = 0; k < birds; k++) {
        if (k === b) continue;
        const dx = x - state[k * 4], dy = y - state[k * 4 + 1], d = Math.hypot(dx, dy) || 0.01;
        if (d < 18) {
          const push = (45 * (1 - d / 18) ** 2) / d;
          ax += dx * push;
          ay += dy * push;
        }
      }
      const a = Math.hypot(ax, ay), cap = a > 40 ? 40 / a : 1;
      let ux = vx + ax * cap * DT, uy = vy + ay * cap * DT;
      const v = Math.hypot(ux, uy);
      if (v > 16) {
        ux *= 16 / v;
        uy *= 16 / v;
      }
      next[o] = x + ux * DT; next[o + 1] = y + uy * DT; next[o + 2] = ux; next[o + 3] = uy;
    }
    state.set(next);
    if (step >= -lead) track.set(state, (step + lead) * birds * 4);
  }
  return { track, lead, loop };
};

export function flock(config, rows, count) {
  const { count: wanted, center: [cx, cy], span, speed } = { ...DEFAULTS, ...config },
    { HX, HY, CL, KEY } = rows,
    bound = new Uint8Array(count), depth = new Float32Array(count).fill(-1),
    // (which bird and which of its parts a row paints: 0 left wing, 1 right wing, 2 body)
    BIRD = new Int16Array(count), PART = new Uint8Array(count);

  // (borrow dabs far from one another, so none leaves a hole: the bed first, else the finer sky)
  const need = wanted * PARTS, picked = [];
  for (const [role, from] of [[SKYBED, 0], [SKY, UNDER]]) {
    if (picked.length >= need) break;
    const pool = [];
    for (let i = from; i < count; i++) if (CL[i] === role) pool.push(i);
    pool.sort((a, b) => hash(a, 301) - hash(b, 301) || a - b);
    for (const i of pool) {
      if (picked.length >= need) break;
      if (picked.every(j => Math.hypot(HX[i] - HX[j], HY[i] - HY[j]) >= APART)) picked.push(i);
    }
  }
  const birds = Math.floor(picked.length / PARTS);
  for (let n = 0; n < birds * PARTS; n++) {
    const i = picked[n];
    bound[i] = 1;
    depth[i] = 0.32;
    BIRD[i] = (n / PARTS) | 0;
    PART[i] = n % PARTS;
  }

  const { track, lead, loop } = steer(birds, span),
    // (this moment's birds: written over at each begin)
    X = new Float32Array(birds), Y = new Float32Array(birds), BANK = new Float32Array(birds),
    FLAP = new Float32Array(birds),
    swing = (speed * PERIOD) / TAU;

  // (a bird's x, y, vx or vy at a place in the loop, between two recorded steps)
  const read = (at, b, c) => {
    const step = Math.floor(at), u = at - step, o = (s, k = (s + lead) * birds * 4) => track[k + b * 4 + c];
    return o(step) * (1 - u) + o(Math.min(loop - 1, step + 1)) * u;
  };

  function begin(t, env = {}) {
    const gain = env.gain ?? 1, s = fract(t / PERIOD) * PERIOD, at = Math.min(loop - 1, s / DT),
      // (the last seconds of the loop ease into the lead-in that came before its start)
      m = clamp((s - (PERIOD - BLEND)) / BLEND, 0, 1), mix = m * m * (3 - 2 * m),
      back = Math.max(-lead, (s - PERIOD) / DT),
      a = (TAU * s) / PERIOD,
      px = cx + swing * Math.sin(a), py = cy + 17 * Math.sin(2 * a + 1),
      turning = -Math.sin(a);
    for (let b = 0; b < birds; b++) {
      let x = read(at, b, 0), y = read(at, b, 1), vx = read(at, b, 2), vy = read(at, b, 3);
      if (mix > 0) {
        x += (read(back, b, 0) - x) * mix;
        y += (read(back, b, 1) - y) * mix;
        vx += (read(back, b, 2) - vx) * mix;
        vy += (read(back, b, 3) - vy) * mix;
      }
      X[b] = px + x;
      // (the whole flock tips as it comes about)
      Y[b] = py + y + x * 0.14 * turning;
      BANK[b] = clamp(vy * 0.03 + vx * 0.012 + 0.22 * turning, -0.5, 0.5);
      // (beats with short glides between)
      const beat = 0.55 + 0.45 * Math.sin(t * 0.9 + hash(b, 307) * TAU);
      FLAP[b] = 0.12 + 0.7 * beat * clamp(gain, 0.6, 1.2) *
        Math.sin(t * (10 + 2.5 * hash(b, 309)) + hash(b, 311) * TAU);
    }
    part();
  }

  // (on the drawn points, after the wrap and the tip, either of which can bring two together;
  // it depends on this moment alone, and a push fades to nothing at ROOM, so motion stays smooth)
  function part() {
    for (let pass = 0; pass < PASSES; pass++) {
      let moved = false;
      for (let b = 1; b < birds; b++) {
        for (let k = 0; k < b; k++) {
          const dx = X[b] - X[k], dy = Y[b] - Y[k], d = Math.hypot(dx, dy);
          if (d >= ROOM) continue;
          const half = (ROOM - d) / 2, ux = d > 1e-4 ? dx / d : 1, uy = d > 1e-4 ? dy / d : 0;
          X[b] += ux * half; Y[b] += uy * half;
          X[k] -= ux * half; Y[k] -= uy * half;
          moved = true;
        }
      }
      if (!moved) break;
    }
  }

  function pose(i, out) {
    if (!bound[i]) return;
    const b = BIRD[i], part = PART[i], size = 0.78 + 0.36 * hash(b, 313), bank = BANK[b],
      tone = (KEY[i] - 0.5) * 8;
    out.r = 34 + tone; out.g = 39 + tone; out.b = 55 + tone;
    out.opacity = 0.9;
    out.calm = 0.02;
    if (part === 2) {
      out.x = X[b]; out.y = Y[b];
      out.size = 1.15 * size;
      out.dx = Math.cos(bank) * 2 * size; out.dy = Math.sin(bank) * 2 * size;
      out.bend = 0;
      return;
    }
    const side = part ? 1 : -1, a = bank - side * FLAP[b], len = 6 * size,
      dx = side * Math.cos(a) * len, dy = side * Math.sin(a) * len;
    out.x = X[b] + dx * 0.5;
    out.y = Y[b] + dy * 0.5;
    out.dx = dx;
    out.dy = dy;
    out.size = 0.8 * size;
    // (bowed upward at the middle, whichever way the stroke runs)
    out.bend = -side * 1.1 * size;
  }

  // (each whole bird's rows: left wing, right wing, body)
  const groups = Array.from({ length: birds }, (_, b) => picked.slice(b * PARTS, (b + 1) * PARTS));

  begin(0);
  return { bound, depth, groups, begin, pose };
}
