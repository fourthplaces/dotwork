// River wind: a pure, deterministic, real-time model for the interactive
// Brushwork river landscape. No DOM, no randomness.
//
// Coordinates are CSS design px (960x720, y down). Strokes arrive normalized
// ({ points: [[0..1, 0..1], ...], loop }) and become eased wind forces. One
// shared breeze (`sample`) drives regions, branches, the sail, the river and
// the maple's 36 leaf agents.

const W = 960;
const H = 720;
const DT = 1 / 60;

const BANK_RADIUS = 115; // soft bank radius of a drawn current
const CURRENT_SPEED = 75; // px/s along a stroke
const GUST_SPEED = 12; // px/s global gust along an open stroke
const COHESION_SPEED = 45; // px/s pull toward a loop's ring
const EASE_SECONDS = 1;
const MAX_ACTIVE = 16;
const MAX_FORCES = 32;

const LEAF_COUNT = 36;
const BRANCHES = [
  [106, 211],
  [246, 146],
  [372, 224],
];
const NATURAL_GAP = 4.5; // seconds between natural releases
const NATURAL_CYCLE = LEAF_COUNT * NATURAL_GAP;
const MIN_HELD_NATURAL = 26;
const MIN_HELD_WIND = 21;
const GRAVITY = 60;
const DRAG = 1.5;
const AIR_LIFETIME = 26;
const WATER_LIFETIME = 80;
const LAND_MIN = 525;
const LAND_MAX = 565;
const EXIT_X = 975;
const MAX_RINGS = 90;

const RING_MAX = [58, 80, 100];
const RING_SPEED = [20, 28, 36];
const RING_PEAK = [0.5, 0.4, 0.3];

function hash(n) {
  const s = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return s - Math.floor(s);
}

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function strokeKey(stroke) {
  if (!stroke || !Array.isArray(stroke.points)) return null;
  let key = stroke.loop ? 'L' : 'O';
  for (const p of stroke.points) {
    if (!p) continue;
    key += `${Math.round(p[0] * 1e4)},${Math.round(p[1] * 1e4)};`;
  }
  return key;
}

function buildForce(stroke, key) {
  const loop = !!stroke.loop;
  const raw = [];
  for (const p of stroke.points) {
    if (!p) continue;
    const x = p[0] * W;
    const y = p[1] * H;
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    const last = raw[raw.length - 1];
    if (last && Math.abs(last[0] - x) < 1e-6 && Math.abs(last[1] - y) < 1e-6) continue;
    raw.push([x, y]);
  }
  if (raw.length < (loop ? 3 : 2)) return null;

  // Cumulative arc length (closing segment included for loops).
  const path = loop ? raw.concat([raw[0]]) : raw;
  const cum = [0];
  for (let i = 1; i < path.length; i++) {
    cum.push(cum[i - 1] + Math.hypot(path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]));
  }
  const length = cum[cum.length - 1];
  if (length < 6) return null;

  // Even resample.
  const segs = clamp(Math.round(length / 16), 6, 48);
  const m = loop ? segs : segs + 1;
  let px = new Float64Array(m);
  let py = new Float64Array(m);
  let j = 1;
  for (let i = 0; i < m; i++) {
    const s = (length * i) / segs;
    while (j < cum.length - 1 && cum[j] < s) j++;
    const span = cum[j] - cum[j - 1];
    const u = span > 0 ? clamp((s - cum[j - 1]) / span, 0, 1) : 0;
    px[i] = path[j - 1][0] + (path[j][0] - path[j - 1][0]) * u;
    py[i] = path[j - 1][1] + (path[j][1] - path[j - 1][1]) * u;
  }

  // Smooth the hand jitter out of the path.
  for (let pass = 0; pass < 2; pass++) {
    const nx = new Float64Array(m);
    const ny = new Float64Array(m);
    for (let i = 0; i < m; i++) {
      if (!loop && (i === 0 || i === m - 1)) {
        nx[i] = px[i];
        ny[i] = py[i];
        continue;
      }
      const a = (i - 1 + m) % m;
      const b = (i + 1) % m;
      nx[i] = (px[a] + 2 * px[i] + px[b]) / 4;
      ny[i] = (py[a] + 2 * py[i] + py[b]) / 4;
    }
    px = nx;
    py = ny;
  }

  // Tangents follow the drawn order, so loops keep their actual winding.
  const tx = new Float64Array(m);
  const ty = new Float64Array(m);
  let sumX = 0;
  let sumY = 0;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < m; i++) {
    const a = loop ? (i - 1 + m) % m : Math.max(0, i - 1);
    const b = loop ? (i + 1) % m : Math.min(m - 1, i + 1);
    const dx = px[b] - px[a];
    const dy = py[b] - py[a];
    const d = Math.hypot(dx, dy) || 1;
    tx[i] = dx / d;
    ty[i] = dy / d;
    sumX += tx[i];
    sumY += ty[i];
    if (px[i] < minX) minX = px[i];
    if (px[i] > maxX) maxX = px[i];
    if (py[i] < minY) minY = py[i];
    if (py[i] > maxY) maxY = py[i];
  }

  let dirX = 0;
  let dirY = 0;
  if (!loop) {
    dirX = px[m - 1] - px[0];
    dirY = py[m - 1] - py[0];
    if (Math.hypot(dirX, dirY) < 1) {
      dirX = sumX;
      dirY = sumY;
    }
    const d = Math.hypot(dirX, dirY);
    if (d > 1e-6) {
      dirX /= d;
      dirY /= d;
    } else {
      dirX = 0;
      dirY = 0;
    }
  }

  return {
    key,
    startKey: `${Math.round(raw[0][0])},${Math.round(raw[0][1])}`,
    loop,
    m,
    segs: loop ? m : m - 1,
    px,
    py,
    tx,
    ty,
    dirX,
    dirY,
    minX: minX - BANK_RADIUS,
    minY: minY - BANK_RADIUS,
    maxX: maxX + BANK_RADIUS,
    maxY: maxY + BANK_RADIUS,
    raw: 0, // linear ease position 0..1
    w: 0, // smoothstepped weight
    target: 1,
    index: -1,
    matched: false,
    dead: false,
  };
}

// homes (optional): 36 [x, y] pairs, where the leaf agents hang instead of about the three branches.
export function riverWind(homes) {
  const given = Array.isArray(homes) && homes.length >= LEAF_COUNT ? homes : null;
  let forces = [];
  let stepIndex = 0;
  const leaves = [];
  const priv = [];
  const rings = [];
  const scratch = { vx: 0, vy: 0, strength: 0 };

  for (let i = 0; i < LEAF_COUNT; i++) {
    const branch = i % 3;
    const k = (i - branch) / 3;
    const a = k * 2.39996 + branch * 1.1;
    const r = 14 + Math.sqrt((k + 0.5) / 12) * 52;
    const homeX = given ? +given[i][0] : BRANCHES[branch][0] + Math.cos(a) * r * 1.25;
    const homeY = given ? +given[i][1] : BRANCHES[branch][1] + Math.sin(a) * r * 0.8;
    leaves.push({ id: i, homeX, homeY, x: homeX, y: homeY, angle: 0, alpha: 1, state: 'held' });
    priv.push({
      order: (i * 7) % LEAF_COUNT,
      phase: hash(i + 11) * Math.PI * 2,
      baseAngle: (hash(i + 23) - 0.5) * 1.4,
      landY: LAND_MIN + 3 + hash(i + 37) * (LAND_MAX - LAND_MIN - 6),
      threshold: 0.35 + hash(i + 50),
      vx: 0,
      vy: 0,
      age: 0,
      stress: 0,
      grace: 0,
      releaseAt: 0,
      fading: false,
    });
  }

  function resetLeaves() {
    for (let i = 0; i < LEAF_COUNT; i++) {
      const leaf = leaves[i];
      const p = priv[i];
      leaf.x = leaf.homeX;
      leaf.y = leaf.homeY;
      leaf.angle = p.baseAngle;
      leaf.alpha = 1;
      leaf.state = 'held';
      p.vx = 0;
      p.vy = 0;
      p.age = 0;
      p.stress = 0;
      p.grace = 0;
      p.fading = false;
      p.releaseAt = 3 + p.order * NATURAL_GAP;
      if (p.order >= LEAF_COUNT - 4) {
        // A few leaves are already mid-fall when the scene opens.
        const f = [0.15, 0.4, 0.62, 0.85][p.order - (LEAF_COUNT - 4)];
        leaf.state = 'air';
        leaf.x = leaf.homeX + f * 120;
        leaf.y = leaf.homeY + f * (p.landY - leaf.homeY);
        leaf.angle = p.baseAngle + f * 2;
        p.vx = 15;
        p.vy = 40;
        p.age = f * 8;
      }
    }
  }

  function sampleInto(x, y, t, out) {
    // Calm rightward breeze, 13..22 px/s, with slow travelling gusts.
    const bx =
      17.5 +
      3 * Math.sin(0.42 * t - 0.0065 * x + 0.002 * y) +
      1.5 * Math.sin(0.17 * t - 0.003 * x + 1.3);
    const by = 2.2 * Math.sin(0.31 * t - 0.005 * x + 0.004 * y + 0.7);

    let vx = 0;
    let vy = 0;
    let keep = 1;
    for (let n = 0; n < forces.length; n++) {
      const f = forces[n];
      const w = f.w;
      if (w <= 0) continue;
      let fall = 0;
      if (x >= f.minX && x <= f.maxX && y >= f.minY && y <= f.maxY) {
        const { px, py, m } = f;
        let best = Infinity;
        let bs = 0;
        let bu = 0;
        let qx = 0;
        let qy = 0;
        for (let s = 0; s < f.segs; s++) {
          const b = s + 1 === m ? 0 : s + 1;
          const ax = px[s];
          const ay = py[s];
          const ex = px[b] - ax;
          const ey = py[b] - ay;
          const ll = ex * ex + ey * ey;
          let u = ll > 0 ? ((x - ax) * ex + (y - ay) * ey) / ll : 0;
          u = u < 0 ? 0 : u > 1 ? 1 : u;
          const cx = ax + ex * u;
          const cy = ay + ey * u;
          const d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
          if (d2 < best) {
            best = d2;
            bs = s;
            bu = u;
            qx = cx;
            qy = cy;
          }
        }
        const d = Math.sqrt(best);
        if (d < BANK_RADIUS) {
          const q = d / BANK_RADIUS;
          const soft = 1 - q * q;
          fall = soft * soft;
          const b = bs + 1 === m ? 0 : bs + 1;
          let tx = f.tx[bs] + (f.tx[b] - f.tx[bs]) * bu;
          let ty = f.ty[bs] + (f.ty[b] - f.ty[bs]) * bu;
          const tl = Math.hypot(tx, ty) || 1;
          tx /= tl;
          ty /= tl;
          vx += tx * CURRENT_SPEED * fall * w;
          vy += ty * CURRENT_SPEED * fall * w;
          if (f.loop && d > 1e-3) {
            const c = COHESION_SPEED * Math.min(1, d / 35) * soft * w;
            vx += ((qx - x) / d) * c;
            vy += ((qy - y) / d) * c;
          }
          keep *= 1 - fall * w;
        }
      }
      if (!f.loop) {
        const g = GUST_SPEED * w * (1 - fall);
        vx += f.dirX * g;
        vy += f.dirY * g;
      }
    }

    const strength = clamp(1 - keep, 0, 1);
    const calm = 1 - 0.6 * strength;
    out.vx = bx * calm + vx;
    out.vy = by * calm + vy;
    out.strength = strength;
    return out;
  }

  function rejoin(leaf, p, time) {
    leaf.state = 'held';
    leaf.x = leaf.homeX;
    leaf.y = leaf.homeY;
    leaf.angle = p.baseAngle;
    leaf.alpha = 0;
    p.vx = 0;
    p.vy = 0;
    p.age = 0;
    p.stress = 0;
    p.fading = false;
    p.grace = time + 6;
  }

  function splash(x, y) {
    for (let k = 0; k < 3; k++) {
      if (rings.length >= MAX_RINGS) rings.shift();
      rings.push({
        x: x + (k - 1) * 3,
        y,
        radius: 3 + k * 5,
        alpha: 0,
        age: 0,
        speed: RING_SPEED[k],
        maxRadius: RING_MAX[k],
        peak: RING_PEAK[k],
      });
    }
  }

  function advance() {
    const time = stepIndex * DT;

    // Ease forces in and out.
    let dropped = false;
    for (const f of forces) {
      const delta = DT / EASE_SECONDS;
      f.raw = f.target > f.raw ? Math.min(f.target, f.raw + delta) : Math.max(f.target, f.raw - delta);
      f.w = f.raw * f.raw * (3 - 2 * f.raw);
      if (f.target === 0 && f.raw <= 0) dropped = true;
    }
    if (dropped) forces = forces.filter((f) => f.target !== 0 || f.raw > 0);

    let held = 0;
    for (let i = 0; i < LEAF_COUNT; i++) if (leaves[i].state === 'held') held++;

    for (let i = 0; i < LEAF_COUNT; i++) {
      const leaf = leaves[i];
      const p = priv[i];
      const wind = sampleInto(leaf.x, leaf.y, time, scratch);

      if (leaf.state === 'held') {
        if (leaf.alpha < 1) leaf.alpha = Math.min(1, leaf.alpha + DT / 2);
        const ready = leaf.alpha >= 1 && time >= p.grace;
        let release = false;
        let kick = 0;

        const windy = wind.strength > 0.25 && ready;
        // Stress never banks beyond the threshold, so a thinned canopy cannot
        // store up a late burst once the wind has gone.
        if (windy) p.stress = Math.min(p.threshold + DT, p.stress + DT * wind.strength);
        else p.stress = Math.max(0, p.stress - DT * 3);
        if (windy && p.stress > p.threshold && held > MIN_HELD_WIND) {
          release = true;
          kick = 0.3;
        }
        if (time >= p.releaseAt) {
          if (!release && ready && held > MIN_HELD_NATURAL) {
            release = true;
            p.releaseAt += NATURAL_CYCLE;
          } else if (!release) {
            p.releaseAt += NATURAL_GAP * 2;
          }
        }

        if (release) {
          leaf.state = 'air';
          p.vx = wind.vx * kick;
          p.vy = wind.vy * kick;
          p.age = 0;
          p.stress = 0;
          held--;
        } else {
          const tx = leaf.homeX + clamp(wind.vx * 0.05, -6, 6) + Math.sin(time * 1.3 + p.phase) * 1.2;
          const ty = leaf.homeY + clamp(wind.vy * 0.05, -6, 6) + Math.cos(time * 1.1 + p.phase) * 0.8;
          const ta = p.baseAngle + clamp(wind.vx * 0.004, -0.5, 0.5) + Math.sin(time * 1.7 + p.phase) * 0.08;
          const e = Math.min(1, DT * 6);
          leaf.x += (tx - leaf.x) * e;
          leaf.y += (ty - leaf.y) * e;
          leaf.angle += (ta - leaf.angle) * e;
        }
      } else if (leaf.state === 'air') {
        p.age += DT;
        const flutter = Math.sin(p.age * 2.1 + p.phase);
        const gravity = GRAVITY * (1 - 0.75 * wind.strength);
        p.vx += (DRAG * (wind.vx - p.vx) + flutter * 22) * DT;
        p.vy += (gravity + DRAG * (wind.vy - p.vy) + Math.cos(p.age * 4.2 + p.phase) * 10) * DT;
        leaf.x += p.vx * DT;
        leaf.y += p.vy * DT;
        leaf.angle += (Math.cos(p.age * 1.7 + p.phase) * 1.0 + p.vx * 0.003) * DT;

        if (!p.fading && (p.age > AIR_LIFETIME || leaf.x < -60 || leaf.x > W + 60 || leaf.y < -80)) {
          p.fading = true;
        }
        if (p.fading) {
          leaf.alpha -= DT / 0.8;
          if (leaf.alpha <= 0) rejoin(leaf, p, time);
        } else if (leaf.y >= p.landY && p.vy > 0) {
          leaf.state = 'water';
          leaf.y = p.landY;
          p.age = 0;
          p.vy = 0;
          splash(leaf.x, leaf.y);
        }
      } else {
        // Afloat: steady drift downstream with the same wind, held in its lane
        // so it never wanders onto the bank or the island.
        p.age += DT;
        const targetVx = Math.max(14, 24 + wind.vx * 0.6);
        p.vx += (targetVx - p.vx) * Math.min(1, DT * 1.5);
        leaf.x += p.vx * DT;
        const lane = p.landY + Math.sin(p.age * 0.9 + p.phase) * 2 + clamp(wind.vy * 0.05, -4, 4);
        leaf.y = clamp(leaf.y + (lane - leaf.y) * DT * 2, LAND_MIN, LAND_MAX);
        leaf.angle += Math.sin(p.age * 0.7 + p.phase) * 0.25 * DT;

        if (!p.fading && p.age > WATER_LIFETIME) p.fading = true;
        if (p.fading) leaf.alpha -= DT / 0.8;
        else leaf.alpha = Math.min(leaf.alpha, clamp((EXIT_X - leaf.x) / 75, 0, 1));
        if (leaf.alpha <= 0) rejoin(leaf, p, time);
      }
    }

    // Ripples widen and decay.
    let kept = 0;
    for (let i = 0; i < rings.length; i++) {
      const ring = rings[i];
      ring.age += DT;
      const q = ring.radius / ring.maxRadius;
      ring.radius += ring.speed * (1 - 0.5 * q) * DT;
      if (ring.radius >= ring.maxRadius) continue;
      const rest = 1 - ring.radius / ring.maxRadius;
      ring.alpha = ring.peak * Math.min(1, ring.age / 0.2) * rest * Math.sqrt(rest);
      rings[kept++] = ring;
    }
    rings.length = kept;

    stepIndex++;
  }

  function reset() {
    stepIndex = 0;
    rings.length = 0;
    forces = forces.filter((f) => f.target === 1);
    for (const f of forces) {
      f.raw = 0;
      f.w = 0;
    }
    resetLeaves();
  }

  function setStrokes(list) {
    const strokes = Array.isArray(list) ? list.slice(-MAX_ACTIVE) : [];
    for (const f of forces) f.matched = false;

    // Unchanged strokes keep their force (and its eased weight).
    const pending = [];
    for (let i = 0; i < strokes.length; i++) {
      const key = strokeKey(strokes[i]);
      if (key === null) continue;
      const same = forces.find((f) => !f.matched && f.key === key);
      if (same) {
        same.matched = true;
        same.target = 1;
        same.index = i;
      } else {
        pending.push([i, key]);
      }
    }

    for (const [i, key] of pending) {
      const next = buildForce(strokes[i], key);
      if (!next) continue;
      // A stroke still being drawn grows in place: inherit its weight.
      const prior = forces.find(
        (f) =>
          !f.matched &&
          !f.dead &&
          f.target === 1 &&
          f.index === i &&
          f.loop === next.loop &&
          f.startKey === next.startKey,
      );
      if (prior) {
        next.raw = prior.raw;
        next.w = prior.w;
        prior.dead = true;
      }
      next.index = i;
      next.matched = true;
      forces.push(next);
    }

    forces = forces.filter((f) => !f.dead);
    for (const f of forces) {
      if (!f.matched) {
        f.target = 0;
        f.index = -1;
      }
    }

    // Bounded history: drop the most faded leftovers first.
    while (forces.length > MAX_FORCES) {
      let worst = -1;
      for (let i = 0; i < forces.length; i++) {
        if (forces[i].target === 0 && (worst < 0 || forces[i].raw < forces[worst].raw)) worst = i;
      }
      if (worst < 0) break;
      forces.splice(worst, 1);
    }
  }

  function sample(x, y, t, out) {
    const target = out || {};
    const time = Number.isFinite(t) ? t : stepIndex * DT;
    return sampleInto(Number.isFinite(x) ? x : 0, Number.isFinite(y) ? y : 0, time, target);
  }

  function step(t) {
    if (!Number.isFinite(t)) return;
    const goal = Math.max(0, Math.floor(t / DT + 1e-6));
    if (goal < stepIndex) reset();
    while (stepIndex < goal) advance();
  }

  resetLeaves();

  return {
    setStrokes,
    sample,
    step,
    leaves,
    rings,
    get time() {
      return stepIndex * DT;
    },
    reset,
  };
}
