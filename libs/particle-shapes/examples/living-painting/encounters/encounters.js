// Three things to do to a living painting: skip a stone, part a murmuration, shake down leaves.
// Pure. Each wraps a picture field's frame and rewrites it in place before it is painted: no overlay,
// one row per particle, and the same result for the same gestures and time.
//
//   const study = encounter('lake' | 'birds' | 'leaves', field, spec);
//   study.trigger([x0, y0, x1, y1], t);   // a tap or drag, in the painting's 960 x 720
//   painter.paint(study.frame(t, dotsOnly));
import { packetSurface } from '../pond.js';

const WATER = 5, CROWN = 4, TREE = 10, UNDER = 13000;
const EVENTS = 6;

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
export const smooth = (a, b, v) => {
  const u = clamp((v - a) / (b - a), 0, 1);
  return u * u * (3 - 2 * u);
};
const mix = (a, b, u) => a + (b - a) * u;
const hash = (i, s) => {
  const v = Math.sin(i * 12.9898 + s * 78.233) * 43758.5453;
  return v - Math.floor(v);
};

// ---- the frame, read and written in painting px --------------------------------------------------
const midX = (f, i) => f.path[i * 6 + 2] * 400 + 480;
const midY = (f, i) => f.path[i * 6 + 3] * 400 + 360;
const move = (f, i, dx, dy) => {
  const x = dx / 400, y = dy / 400, o = i * 6;
  for (let k = 0; k < 6; k += 2) {
    f.path[o + k] += x;
    f.path[o + k + 1] += y;
  }
  f.now.x[i] += x;
  f.now.y[i] += y;
};
// (a stroke by its middle and whole chord; standing, when asked for dots)
const place = (f, i, x, y, dx, dy, dots) => {
  const hx = dots ? 0 : dx / 2, hy = dots ? 0 : dy / 2, o = i * 6;
  f.path[o] = (x - hx - 480) / 400;
  f.path[o + 1] = (y - hy - 360) / 400;
  f.path[o + 2] = (x - 480) / 400;
  f.path[o + 3] = (y - 360) / 400;
  f.path[o + 4] = (x + hx - 480) / 400;
  f.path[o + 5] = (y + hy - 360) / 400;
  f.now.x[i] = f.path[o + 4];
  f.now.y[i] = f.path[o + 5];
  f.long[i] = dots ? 0 : Math.hypot(dx, dy) / 400;
};
const NOW = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here', 'id'];
const swapIn = (a, i, j) => {
  const v = a[i];
  a[i] = a[j];
  a[j] = v;
};
const swap = (f, i, j) => {
  for (let k = 0; k < 6; k++) swapIn(f.path, i * 6 + k, j * 6 + k);
  swapIn(f.keys, i, j);
  swapIn(f.long, i, j);
  for (const name of NOW) swapIn(f.now[name], i, j);
};

// Marks that leave their place are painted last, over everything: a fixed exchange with the tail
// rows, so every particle keeps one row of its own.
const onTop = (lifted, n) => {
  const set = new Set(lifted), pairs = [], row = new Map();
  let tail = n - 1;
  for (const i of lifted) {
    if (i >= n - set.size) continue;
    while (set.has(tail)) tail--;
    pairs.push(i, tail);
    row.set(i, tail);
    row.set(tail, i);
    tail--;
  }
  return {
    apply(f) {
      for (let k = 0; k < pairs.length; k += 2) swap(f, pairs[k], pairs[k + 1]);
    },
    row: (i) => row.get(i) ?? i,
  };
};

const remember = (events, event) => {
  events.push(event);
  if (events.length > EVENTS) events.shift();
};

// ---- 1. a skipping stone -------------------------------------------------------------------------
const HOPS = [{ along: 0, at: 0, power: 1 }, { along: 0.6, at: 0.45, power: 0.68 }, { along: 1, at: 0.8, power: 0.45 }];
const SQUASH = 0.47, RING_SPEED = 62, RING_LIFE = 5;

const inPolygon = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};

function lake(field, spec) {
  const water = [];
  for (let i = 0; i < field.roles.length; i++) if (field.roles[i] === WATER) water.push(i);
  const { x: HX, y: HY } = field.homes;
  const shore = spec.lake?.length > 2 ? spec.lake : null;

  // (the place itself if it is water, else the nearest water close by, else nowhere)
  const wet = (x, y) => {
    if (shore && inPolygon(shore, x, y)) return [x, y];
    let best = 90 * 90, at = -1;
    for (const i of water) {
      const d = (HX[i] - x) ** 2 + (HY[i] - y) ** 2;
      if (d < best) {
        best = d;
        at = i;
      }
    }
    if (at < 0) return null;
    return best < 36 && !shore ? [x, y] : [HX[at], HY[at]];
  };

  const size = EVENTS * HOPS.length;
  const waves = {
    su: new Float64Array(size), sv: new Float64Array(size),
    front: new Float64Array(size), amp: new Float64Array(size),
  };
  const splashes = [];
  const surface = { h: 0, gu: 0, gv: 0 };

  return {
    lifted: [],
    trigger([x0, y0, x1, y1], t, events) {
      if (!wet(x0, y0)) return false;
      const drag = Math.hypot(x1 - x0, y1 - y0) > 24;
      const dx = drag ? x1 - x0 : 255, dy = drag ? y1 - y0 : -94;
      const hops = [];
      for (const hop of HOPS) {
        const at = wet(x0 + dx * hop.along, y0 + dy * hop.along);
        if (at) hops.push({ x: at[0], y: at[1], t: t + hop.at, power: hop.power });
      }
      remember(events, { t, hops });
      return true;
    },
    apply(f, t, events) {
      waves.front.fill(-1e9);
      splashes.length = 0;
      let s = 0;
      for (const { hops } of events)
        for (const hop of hops) {
          const age = t - hop.t;
          if (age <= 0 || age >= RING_LIFE) continue;
          waves.su[s] = hop.x;
          waves.sv[s] = hop.y / SQUASH;
          waves.front[s] = 6 + RING_SPEED * age;
          waves.amp[s] = (11 * hop.power * smooth(0, 0.25, age) * (1 - smooth(1.5, RING_LIFE, age)));
          s++;
          if (age < 0.5) splashes.push({ hop, lift: 16 * hop.power * Math.sin((Math.PI * age) / 0.5) });
        }
      if (!s) return;
      for (const i of water) {
        const x = midX(f, i), y = midY(f, i), v = y / SQUASH;
        packetSurface(waves, x, v, surface);
        let up = 0;
        for (const { hop, lift } of splashes) {
          const d = Math.hypot(x - hop.x, (y - hop.y) / SQUASH);
          if (d < 30) up += lift * (1 - d / 30) * (0.3 + 0.7 * f.keys[i]);
        }
        const { h, gu, gv } = surface;
        if (!h && !gu && !gv && !up) continue;
        let dx = -3.4 * gu, dy = -3.4 * gv * SQUASH - 0.7 * h - up;
        // (water never climbs the bank)
        if (shore && !inPolygon(shore, x + dx, y + dy)) dx = dy = 0;
        move(f, i, dx, dy);
        // (uneven from fleck to fleck: the moonlight breaks up, with no drawn ring)
        const light = clamp(h / 9, -1, 1) * (0.5 + f.keys[i]) * 62 + up * 3;
        f.now.r[i] = clamp(f.now.r[i] + light, 0, 255);
        f.now.g[i] = clamp(f.now.g[i] + light * 0.94, 0, 255);
        f.now.b[i] = clamp(f.now.b[i] + light * 0.78, 0, 255);
      }
    },
    example: [635, 546, 843, 468],
  };
}

// ---- 2. a murmuration ------------------------------------------------------------------------------
const SCATTER_LIFE = 4.6, ALARM = 240, WAKE = 58;

// (kept inside lo..hi, easing into each edge over k px with no corner)
const within = (v, lo, hi, k) =>
  v < lo + k ? lo + k * Math.exp((v - lo - k) / k) : v > hi - k ? hi - k * Math.exp((hi - k - v) / k) : v;

function birds(field, spec) {
  // (each bird's rows, its body last; without them every flock mark flies alone)
  let groups = field.flockGroups;
  if (!groups) {
    groups = [];
    // (the flock is the first behaviour of the field)
    for (let i = 0; i < field.roles.length; i++) if (field.owner?.[i] === 1) groups.push([i]);
  }
  const floor = (spec.line ?? 0.65) * 720;
  const middle = (f) => {
    let x = 0, y = 0;
    for (const g of groups) {
      x += midX(f, g[g.length - 1]) / groups.length;
      y += midY(f, g[g.length - 1]) / groups.length;
    }
    return [x, y];
  };

  return {
    lifted: groups.flat(),
    birds: groups.length,
    // (a short sweep through wherever the flock is now)
    demo(f) {
      if (!groups.length) return this.example;
      const [x, y] = middle(f), cx = clamp(x, 60, 900), cy = clamp(y, 30, floor - 30);
      return [cx - 40, cy + 4, cx + 40, cy - 4];
    },
    trigger([x0, y0, x1, y1], t, events) {
      if (y0 > floor) return false;
      const drag = Math.hypot(x1 - x0, y1 - y0) > 24;
      const way = drag && x1 < x0 ? -1 : 1;
      const hits = (drag ? [0, 0.5, 1] : [0]).map((u) => ({
        x: mix(x0, x1, u), y: mix(y0, y1, u), t: t + u * 0.24, power: drag ? 0.45 : 1, way,
      }));
      remember(events, { t, hits });
      return true;
    },
    // Each bird is moved by where its body is, and its wings by exactly as much.
    apply(f, t, events) {
      if (!groups.length) return;
      const [cx, cy] = middle(f);
      for (const group of groups) {
        const body = group[group.length - 1];
        const x = midX(f, body), y = midY(f, body), rx = x - cx, ry = y - cy;
        // (a broad ribbon, shearing and rolling as it flies)
        const bx = cx + 2.45 * rx + 0.55 * ry * Math.sin(t * 0.41 + rx * 0.012);
        const by = cy + ry * (1.1 + 0.22 * Math.sin(rx * 0.021 - t * 0.6)) +
          20 * Math.sin(rx * 0.028 - t * 1.1) + 9 * Math.sin(rx * 0.053 + t * 0.7);
        // (a gesture passes through like a bow: birds part above and below it, then close again)
        let dx = 0, dy = 0;
        for (const { hits } of events)
          for (const hit of hits) {
            const along = bx - hit.x, across = by - hit.y, age = t - hit.t - Math.abs(along) / ALARM;
            if (age <= 0 || age >= SCATTER_LIFE) continue;
            const force = hit.power * Math.exp(-((along / 190) ** 2) - (across / 110) ** 2) *
              smooth(0, 0.6, age) * (1 - smooth(1.4, SCATTER_LIFE, age));
            dx += hit.way * 34 * force;
            dy += WAKE * Math.tanh(across / 22) * force;
          }
        const far = Math.hypot(dx, dy), ease = far > 60 ? 60 / far : 1;
        const sx = within(bx + dx * ease, 16, 944, 40) - x;
        const sy = within(by + dy * ease, 18, floor - 18, 48) - y;
        // (nearer birds are larger and darker, in slow drifting bands)
        const near = 0.5 + 0.5 * Math.sin(rx * 0.04 + ry * 0.05 - t * 0.8);
        for (const i of group) {
          move(f, i, sx, sy);
          f.now.size[i] *= 1 + 0.4 * near;
          f.now.seen[i] = 0.74 + 0.22 * near;
        }
      }
    },
    example: [392, 172, 472, 164],
  };
}

// ---- 3. last leaves --------------------------------------------------------------------------------
const LEAF_MARKS = 9, CANDIDATES = 48, PER_GUST = 7, LEAF_LIFE = 11.5;

function leaves(field) {
  const { x: HX, y: HY } = field.homes;
  const first = field.frame(0, false);
  const warm = [];
  for (let i = 0; i < field.roles.length; i++) {
    const role = field.roles[i], r = first.now.r[i];
    if ((role === CROWN || role === TREE) && HY[i] < 520 && r > 105 && r > first.now.g[i] * 1.15 &&
      r > first.now.b[i] * 1.3) warm.push(i);
  }

  // (the leaves that can come away, chosen once: little clusters of neighbouring warm dabs)
  const groups = [], taken = new Set();
  const fine = warm.filter((i) => i >= UNDER);
  const seeds = (fine.length >= LEAF_MARKS ? fine : warm).slice().sort((a, b) => hash(a, 41) - hash(b, 41) || a - b);
  for (const seed of seeds) {
    if (groups.length >= CANDIDATES) break;
    if (taken.has(seed) || groups.some((g) => Math.hypot(g.x - HX[seed], g.y - HY[seed]) < 24)) continue;
    const near = [];
    for (const i of seeds) {
      const d = Math.hypot(HX[i] - HX[seed], HY[i] - HY[seed]);
      if (d < 18 && !taken.has(i)) near.push([d, i]);
    }
    if (near.length < 6) continue;
    const marks = near.sort((a, b) => a[0] - b[0] || a[1] - b[1]).slice(0, LEAF_MARKS).map((m) => m[1]);
    for (const i of marks) taken.add(i);
    groups.push({ id: groups.length, x: HX[seed], y: HY[seed], marks });
  }

  const middle = warm.reduce((s, i) => [s[0] + HX[i] / warm.length, s[1] + HY[i] / warm.length], [0, 0]);
  const centre = warm.length ? middle : [480, 240];

  const fall = (f, t, gust, leaf, dots) => {
    const { group, delay } = leaf, { marks, id } = group;
    const since = t - gust.t, age = since - delay;
    if (age <= 0) return;
    // (gone softly at the end, then softly back on the bough)
    if (since >= LEAF_LIFE) {
      const back = smooth(LEAF_LIFE, LEAF_LIFE + 1, since);
      for (const i of marks) f.now.seen[i] *= back;
      return;
    }
    const fade = 1 - smooth(LEAF_LIFE - 1.4, LEAF_LIFE, since);
    let cx = 0, cy = 0;
    for (const i of marks) {
      cx += midX(f, i) / marks.length;
      cy += midY(f, i) / marks.length;
    }
    const h = hash(id, 3), h2 = hash(id, 5), long = 6 + 2.2 * h, ground = 625 + 60 * h2;
    const u = clamp(age / long, 0, 1), landed = Math.max(0, age - long);
    const slide = 1 - Math.exp(-landed * 1.7);
    // (out along the wind on a swinging arc, then down; a short skitter and rest)
    // (once down, each still stirs a little of its own)
    const rest = smooth(0, 0.8, landed), stir = rest * Math.sin(landed * (1.3 + h) + h2 * 6.28);
    const x = group.x + gust.way * ((50 + 150 * h2) * Math.sin((u * Math.PI) / 2) + 36 * slide) +
      30 * Math.sin(u * 11 + h * 6.28) * Math.sin(Math.PI * u) + 1.6 * stir;
    const y = mix(group.y, ground, u * u * (1.6 - 0.6 * u)) - 34 * Math.sin(Math.PI * Math.min(1, u * 2.4)) * (1 - u) -
      9 * Math.abs(Math.sin(landed * 6.5)) * Math.exp(-landed * 2.4);
    const loose = smooth(0, 1.2, age), px = mix(cx, x, loose), py = mix(cy, y, loose);
    const flat = smooth(0.78, 1, u);
    // (it lies down at whichever turn of its resting angle is nearest where the spin ends)
    const spun = h * 6.28 + gust.way * (1.1 + h) * long, lie = (h - 0.5) * 0.5,
      level = lie + Math.PI * 2 * Math.round((spun - lie) / (Math.PI * 2));
    const turn = mix(h * 6.28 + gust.way * (1.1 + h) * Math.min(age, long), level, flat) + 0.07 * stir;
    const flip = mix(Math.cos(age * (1.6 + h2) + h * 6.28), 0.55, flat);
    const co = Math.cos(turn), si = Math.sin(turn), shaped = smooth(0, 0.8, age);
    for (let j = 0; j < marks.length; j++) {
      // (dabs laid along both halves of a small pointed blade)
      const i = marks[j], s = j / (marks.length - 1) - 0.5, lx = s * 17,
        ly = (j % 2 ? 1 : -1) * 4.2 * Math.cos(Math.PI * s) * flip;
      const mx = midX(f, i), my = midY(f, i), o = i * 6,
        ox = (f.path[o + 4] - f.path[o]) * 400, oy = (f.path[o + 5] - f.path[o + 1]) * 400;
      place(f, i,
        mix(mx + px - cx, px + lx * co - ly * si, shaped),
        mix(my + py - cy, py + lx * si + ly * co, shaped),
        mix(ox, co * 7, shaped), mix(oy, si * 7, shaped), dots);
      f.now.size[i] *= 1 + 0.2 * shaped;
      f.now.seen[i] = mix(f.now.seen[i], 0.97, shaped) * fade;
    }
  };

  // (the example brushes the crown's lower right: the loose cluster nearest there on the painting)
  const off = (g) => Math.hypot(g.x - 620, g.y - 333);
  const shown = groups.reduce((best, g) => (!best || off(g) < off(best) ? g : best), null) ??
    { x: centre[0], y: centre[1] };

  return {
    lifted: groups.flatMap((g) => g.marks),
    groups,
    trigger([x0, y0, x1], t, events) {
      const reach = (g) => Math.hypot(g.x - x0, g.y - y0);
      if (!groups.some((g) => reach(g) < 130)) return false;
      const busy = new Set();
      for (const gust of events)
        if (t - gust.t < LEAF_LIFE + 1) for (const leaf of gust.leaves) busy.add(leaf.group);
      const loose = groups.filter((g) => !busy.has(g) && reach(g) < 190)
        .sort((a, b) => reach(a) - reach(b)).slice(0, PER_GUST)
        .map((group, n) => ({ group, delay: 0.15 + reach(group) / 280 + 0.13 * n }));
      // (only a finished gust makes room: leaves in the air are never snatched back)
      if (events.length >= EVENTS) {
        const spent = events.findIndex((g) => t - g.t >= (g.leaves.length ? LEAF_LIFE + 1 : 4));
        if (spent < 0) return false;
        events.splice(spent, 1);
      }
      events.push({ t, x: x0, y: y0, way: x1 < x0 - 24 ? -1 : 1, leaves: loose });
      return true;
    },
    apply(f, t, events, dots) {
      // (the crown gives to the gust as it passes)
      for (const gust of events) {
        const since = t - gust.t;
        if (since <= 0 || since >= 4) continue;
        for (const i of warm) {
          const d = Math.hypot(HX[i] - gust.x, HY[i] - gust.y), age = since - d / 260;
          if (age <= 0 || d > 260) continue;
          const sway = Math.exp(-((d / 140) ** 2) - age * 1.3) * smooth(0, 0.3, age) * (1 - smooth(3, 4, since));
          const swing = sway * (13 + 9 * Math.sin(age * 8 + HY[i] * 0.03));
          move(f, i, gust.way * swing, swing * 0.22 * Math.sin(age * 6 + HX[i] * 0.04));
        }
      }
      for (const gust of events)
        if (t - gust.t < LEAF_LIFE + 1) for (const leaf of gust.leaves) fall(f, t, gust, leaf, dots);
    },
    example: [shown.x, shown.y, shown.x + 100, shown.y],
  };
}

const KINDS = { lake, birds, leaves };

export function encounter(kind, field, spec = {}) {
  const part = KINDS[kind](field, spec);
  const top = onTop(part.lifted, field.roles.length);
  const events = [];
  return {
    example: part.example,
    // the gesture "Try" makes at time t
    demo: (t) => (part.demo ? part.demo(field.frame(t, false)) : part.example),
    birds: part.birds,
    groups: part.groups,
    events,
    row: top.row,
    reset() {
      events.length = 0;
    },
    trigger(gesture, t) {
      return part.trigger(gesture, t, events);
    },
    frame(t, dots = false) {
      const f = field.frame(t, dots);
      part.apply(f, t, events, dots);
      top.apply(f);
      return f;
    },
  };
}
