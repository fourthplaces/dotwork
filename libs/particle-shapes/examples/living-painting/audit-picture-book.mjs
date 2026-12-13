#!/usr/bin/env node
// First-render QA for a built Field Book. Opt-in; needs ffmpeg for the CLI only.
// Usage: node libs/particle-shapes/examples/living-painting/audit-picture-book.mjs path/to/Field-Book.html
// Prints [{ title, marks, checks: [{ rule, pass, value }], review: [] }]. Exit 1: a check failed; 2: unreadable.
// The checks are mechanical (what moves, what holds): they say nothing about how a picture looks.
// Guides are read in 960 x 720 page px (clouds.ridge as picture-clouds.js has it, in 320 x 240).
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { pictureField } from './picture-field.js';
import { layeredPicture } from './picture-depth.js';
import { CLOUD, PERIOD } from './picture-clouds.js';
import { GUIDED } from './picture-river.js';
import { BODY, WING } from './gull.js';
import { CLOAK } from './mantle.js';

const WATER = 5, LEAF = 8, ANCHOR = 24, SEEN = 0.15, BROAD = 13000;
// (camera still; the close pairs give short-step velocities)
const TIMES = [0, 0.25, 0.5, 1, 2, 4, 6];

const median = a => (a.length ? a.slice().sort((x, y) => x - y)[a.length >> 1] : 0);
const round = v => Math.round(v * 1000) / 1000;
const inPoly = (poly, x, y) => {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
};
const nearEdge = (poly, x, y, d) => poly.some(([x1, y1], i) => {
  const [x0, y0] = poly[(i || poly.length) - 1], dx = x1 - x0, dy = y1 - y0,
    u = Math.max(0, Math.min(1, ((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(x - x0 - u * dx, y - y0 - u * dy) <= d;
});
// (spec.disc as night-motion.js reads it: { center, tilt, squash, spin, outer }, same defaults)
const discOf = ({ center: [cx, cy], tilt = -0.52, squash = 0.48, spin = -0.067, outer = 590 }) =>
  ({ cx, cy, squash, outer, way: Math.sign(spin), c: Math.cos(tilt), s: Math.sin(tilt) });

export function auditPicture(rgb, spec) {
  const scene = pictureField(rgb, spec), layered = layeredPicture(scene, spec),
    { roles, homes } = scene, checks = [], review = [];
  const check = (rule, pass, value) => checks.push({ rule, pass: !!pass, value });

  // (the frame is written over at every asking, so each sample is copied)
  let n = 0, bad = 0, stable = true, keys = null;
  const samples = [], depths = new Map();
  for (const t of TIMES) {
    const f = scene.frame(t, false);
    if (!keys) { n = f.n; keys = f.keys.slice(0, n); }
    else if (f.n !== n || keys.some((k, i) => f.keys[i] !== k)) stable = false;
    const x = new Float64Array(f.n), y = new Float64Array(f.n), a = f.now.seen.slice(0, f.n);
    for (let i = 0; i < f.n; i++) {
      for (let q = i * 6; q < i * 6 + 6; q++) if (!Number.isFinite(f.path[q])) bad++;
      if (!Number.isFinite(f.now.r[i] + f.now.g[i] + f.now.b[i] + f.now.size[i] + a[i])) bad++;
      x[i] = f.path[i * 6 + 2] * 400 + 480;
      y[i] = f.path[i * 6 + 3] * 400 + 360;
    }
    samples.push({ t, x, y, a });
    if (spec.lanterns) {
      const g = layered.frame(t, false, 'still');
      for (let i = 0; i < g.n; i++) {
        const z = g.now.z[i], e = depths.get(g.keys[i]);
        if (!e) depths.set(g.keys[i], [z, z]);
        else { e[0] = Math.min(e[0], z); e[1] = Math.max(e[1], z); }
      }
    }
  }
  const visible = samples[0].a.reduce((c, a) => c + (a > SEEN), 0);
  check('finite', n > 0 && bad === 0, bad);
  check('paint', visible > n * 0.25, visible);
  check('stableKeys', stable && new Set(keys).size === n, n);
  if (spec.planes?.length) {
    const z = layered.depths ?? [], kinds = new Set(z);
    check('depth', kinds.size > 1 && z.every(Number.isFinite), kinds.size);
  }

  // (marks of one kind, matched by row identity, visible at both ends of each short step)
  const steps = (pick, take) => {
    for (const [p, q] of [[0, 1], [2, 3], [3, 4]]) {
      const from = samples[p], to = samples[q], dt = to.t - from.t;
      for (let i = 0; i < n; i++)
        if (pick(i) && from.a[i] > SEEN && to.a[i] > SEEN) take(i, from, to, dt);
    }
  };
  const rowsOf = role => {
    const out = [];
    for (let i = 0; i < n; i++) if (roles[i] === role) out.push(i);
    return out;
  };
  const speeds = role => {
    const v = [];
    steps(i => roles[i] === role, (i, a, b, dt) => v.push(Math.hypot(b.x[i] - a.x[i], b.y[i] - a.y[i]) / dt));
    return median(v);
  };

  if (spec.clouds) {
    const dx = [];
    steps(i => roles[i] === CLOUD, (i, a, b, dt) => {
      if (a.x[i] < 0 || a.x[i] >= 960 || b.x[i] < -40 || b.x[i] >= 1000) return;
      let d = b.x[i] - a.x[i];
      if (d > PERIOD / 2) d -= PERIOD;
      else if (d < -PERIOD / 2) d += PERIOD;
      dx.push(d / dt);
    });
    const v = median(dx), way = Math.sign(spec.clouds.speed ?? 8) || 1;
    check('cloudTravel', dx.length > 0 && v * way > 0.1, round(v));
  }
  if (spec.anchors?.length) {
    const rows = rowsOf(ANCHOR);
    const empty = spec.anchors.filter(p => !rows.some(i => inPoly(p, homes.x[i], homes.y[i]))).length;
    check('anchorOccupancy', rows.length > 0 && empty === 0, rows.length);
    let drift = 0;
    for (const s of samples)
      for (const i of rows)
        drift = Math.max(drift, Math.hypot(s.x[i] - samples[0].x[i], s.y[i] - samples[0].y[i]));
    check('anchorDrift', rows.length > 0 && drift < 0.5, round(drift));
  }
  if (spec.lake) {
    const poly = spec.lake.poly ?? spec.lake, rows = rowsOf(WATER);
    // (2 px of grace: roles are read on a 2 px grid)
    const out = rows.filter(i => !inPoly(poly, homes.x[i], homes.y[i]) && !nearEdge(poly, homes.x[i], homes.y[i], 2)).length;
    check('lakeContained', rows.length > 0 && out === 0, out);
    const v = speeds(WATER);
    check('lakeMoves', v > 1, round(v));
  }
  const centred = spec.disc?.center?.every(Number.isFinite);
  if (spec.disc && !centred) review.push('disc has no center (auto core): turn not tested');
  if (centred) {
    const d = discOf(spec.disc);
    const local = (x, y) => {
      const px = x - d.cx, py = y - d.cy;
      return [px * d.c + py * d.s, (py * d.c - px * d.s) / d.squash];
    };
    // (above and below the centre apart, so a frozen half cannot hide behind the other)
    const seen = [0, 0], turned = [0, 0];
    let moving = 0, inward = 0;
    steps(i => {
      const r = Math.hypot(...local(homes.x[i], homes.y[i])) / d.outer;
      return r > 0.1 && r <= 0.85;
    }, (i, a, b) => {
      const half = homes.y[i] < d.cy ? 0 : 1;
      seen[half]++;
      // (the tiny idle ellipse of every dab is not a turn)
      if (Math.hypot(b.x[i] - a.x[i], b.y[i] - a.y[i]) < 0.8) return;
      const [ux, uy] = local(a.x[i], a.y[i]), [vx, vy] = local(b.x[i], b.y[i]);
      // (y runs down the page: a negative spin, counterclockwise to the eye, is a negative turn)
      if (Math.sign(Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)) === d.way) turned[half]++;
      moving++;
      if (Math.hypot(vx, vy) < Math.hypot(ux, uy)) inward++;
    });
    const share = Math.min(...seen.map((c, k) => (c ? turned[k] / c : 0)));
    check('discTurn', d.way !== 0 && Math.min(...seen) >= 50 && share > 0.6, round(share));
    // (night-motion.js takes the pitch's size, and has one of its own when none is given)
    if (spec.disc.pitch !== 0)
      check('discInward', moving >= 50 && inward / moving > 0.6, round(moving ? inward / moving : 0));
  }
  if (spec.kind === 'river' && spec.banks?.length > 1) {
    const rows = rowsOf(GUIDED.RIVER), dy = [];
    check('riverGuide', rows.length >= 100, rows.length);
    steps(i => roles[i] === GUIDED.RIVER, (i, a, b, dt) => dy.push((b.y[i] - a.y[i]) / dt));
    const v = median(dy);
    check('riverDownstream', dy.length > 0 && v > 0.5, round(v));
  }
  if (spec.lanterns) {
    let moved = 0;
    for (const [lo, hi] of depths.values()) if (hi - lo > 0.002) moved++;
    check('lanternDepth', moved > 0, moved);
  }

  // THE GUIDED ACTORS, watched longer: two halves of 10 s, so one brief stir is not enough.
  if (spec.gull || spec.mantle || spec.pond || spec.rainbow) {
    const long = [];
    for (let k = 0; k <= 40; k++) {
      const f = scene.frame(k / 2, false), x = new Float32Array(n), y = new Float32Array(n);
      for (let i = 0; i < n; i++) {
        x[i] = f.path[i * 6 + 2] * 400 + 480;
        y[i] = f.path[i * 6 + 3] * 400 + 360;
      }
      long.push({ x, y, a: f.now.seen.slice(0, n), rgb: ['r', 'g', 'b'].map(c => f.now[c].slice(0, n)) });
    }
    const halves = [long.slice(0, 21), long.slice(20)];
    const shown = role => rowsOf(role).filter(i => long[0].a[i] > SEEN);
    // (how far a mark gets from where it began its half)
    const excursion = (i, half) =>
      half.reduce((d, s) => Math.max(d, Math.hypot(s.x[i] - half[0].x[i], s.y[i] - half[0].y[i])), 0);
    const recolour = (i, half) =>
      half.reduce((d, s) => Math.max(d, ...s.rgb.map((c, k) => Math.abs(c[i] - half[0].rgb[k][i]))), 0);

    if (spec.gull) {
      const body = shown(BODY), wing = shown(WING), owned = body.length >= 20 && wing.length >= 20;
      check('gullPresence', owned, Math.min(body.length, wing.length));
      // (the wing's middle as seen from the body's: the whole bird's travel cancels out)
      const apart = s => ['x', 'y'].map(axis =>
        wing.reduce((v, i) => v + s[axis][i], 0) / wing.length - body.reduce((v, i) => v + s[axis][i], 0) / body.length);
      const swing = owned ? Math.min(...halves.map(half => {
        const [x0, y0] = apart(half[0]);
        return Math.max(...half.map(s => {
          const [x, y] = apart(s);
          return Math.hypot(x - x0, y - y0);
        }));
      })) : 0;
      check('gullArticulates', swing > 10, round(swing));
    }
    if (spec.mantle) {
      const { pin: [px, py], hem } = spec.mantle,
        length = hem.reduce((v, [x, y]) => v + Math.hypot(x - px, y - py) / hem.length, 0),
        cloak = shown(CLOAK),
        far = i => Math.hypot(homes.x[i] - px, homes.y[i] - py) / length,
        neck = cloak.filter(i => far(i) < 0.3), edge = cloak.filter(i => far(i) > 0.7);
      const owned = neck.length > 0 && edge.length > 0;
      check('mantlePresence', owned, cloak.length);
      const moves = halves.map(half => median(edge.map(i => excursion(i, half)))),
        holds = halves.map(half => median(neck.map(i => excursion(i, half))));
      check('mantleHemMoves', owned && Math.min(...moves) > 2, round(Math.min(...moves)));
      check('mantlePinHolds', owned && holds.every((d, k) => d < moves[k] * 0.4), round(Math.max(...holds)));
    }
    if (spec.pond) {
      const leaf = shown(LEAF), water = shown(WATER);
      check('pondLeaf', leaf.length > 0, leaf.length);
      const share = water.length ? Math.min(...halves.map(half => water.filter(i =>
        excursion(i, half) > 1.5 || recolour(i, half) > 6).length / water.length)) : 0;
      check('pondWaterChanges', share > 0.2, round(share));
    }
    if (spec.rainbow) {
      const { arc, width = 105 } = spec.rainbow,
        // (the arc as a band: an open line, so no closing edge)
        onArc = i => arc.slice(1).some((p, k) => nearEdge([arc[k], p], homes.x[i], homes.y[i], width / 2));
      const near = [];
      for (let i = 0; i < n; i++) if (long[0].a[i] > SEEN && onArc(i)) near.push(i);
      const drops = Math.min(...halves.map(half => near.filter(i => recolour(i, half) > 8).length));
      if (drops >= 50) check('rainbowPigment', true, drops);
      else review.push('rainbow: no pigmented droplets');
    }
  }

  // THE BEHAVIOURS, watched with no camera. (scene.owner: one past the place among those configured,
  // in the order picture-field.js registers them)
  const registered = ['flock', 'beacon', 'surf', 'atmosphere'].filter(name => spec[name]);
  const ownedBy = name => {
    const out = [], id = registered.indexOf(name) + 1;
    for (let i = 0; i < n; i++) if (id && scene.owner?.[i] === id) out.push(i);
    return out;
  };
  const watch = (span, count) => Array.from({ length: count + 1 }, (_, k) => {
    const f = scene.frame((k * span) / count, false), x = new Float32Array(n), y = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      x[i] = f.path[i * 6 + 2] * 400 + 480;
      y[i] = f.path[i * 6 + 3] * 400 + 360;
    }
    return { x, y, a: f.now.seen.slice(0, n) };
  });
  const reached = (i, run) =>
    run.reduce((d, s) => Math.max(d, Math.hypot(s.x[i] - run[0].x[i], s.y[i] - run[0].y[i])), 0);

  if (spec.surf?.water?.length > 2) {
    const { water, crest, toe = [[0, 390], [960, 390]], focus: [f0, f1] = [80, 800], period } = spec.surf,
      rocks = (spec.surf.rocks ?? []).filter(p => p?.length > 2),
      run = watch(period > 0 ? period : 8.8, 40),
      // (not the clouds', sails' or gull's)
      own = ownedBy('surf').filter(i => (roles[i] < 13 || roles[i] > 19) && run[0].a[i] > SEEN),
      onRock = i => rocks.some(p => inPoly(p, homes.x[i], homes.y[i]));
    const wet = own.filter(i => !onRock(i) && inPoly(water, homes.x[i], homes.y[i]));
    const share = wet.length ? wet.filter(i => reached(i, run) > 1.5).length / wet.length : 0;
    check('surfWaterMoves', share > 0.3, round(share));
    if (rocks.length) {
      const held = own.filter(onRock), drift = held.reduce((d, i) => Math.max(d, reached(i, run)), 0);
      check('surfRocksHold', held.length > 0 && drift < 1.5, round(drift));
    }
    if (crest?.length > 1) {
      const heightAt = (line, x) => {
        let j = 1;
        while (j < line.length - 1 && x > line[j][0]) j++;
        const [x0, y0] = line[j - 1], [x1, y1] = line[j];
        return y0 + (y1 - y0) * Math.max(0, Math.min(1, (x - x0) / (x1 - x0 || 1)));
      };
      // (the broad underpainting of the lip: no spray or added fine mark is among the first 13000)
      const lip = own.filter(i => {
        const x = homes.x[i], y = homes.y[i], top = heightAt(crest, x),
          base = Math.max(heightAt(toe, x), top + 40);
        return i < BROAD && x >= f0 && x <= f1 && y >= top - 10 && y <= top + 0.28 * (base - top);
      });
      // (less what the whole painting does together, so a shifted frame is no breaking wave)
      const all = [];
      for (let i = 0; i < Math.min(n, BROAD); i++) if (run[0].a[i] > SEEN) all.push(i);
      const shift = run.map(s => ['x', 'y'].map(k => median(all.map(i => s[k][i] - run[0][k][i]))));
      const travel = median(lip.map(i => run.reduce((d, s, t) => Math.max(d,
        Math.hypot(s.x[i] - run[0].x[i] - shift[t][0], s.y[i] - run[0].y[i] - shift[t][1])), 0)));
      check('surfCrestBreaks', lip.length >= 30 && travel > 20, round(travel));
    }
  }
  if (spec.beacon) {
    // (of the beacon's rows, those at the beam's own depth: beacon.js)
    const beam = ownedBy('beacon').filter(i => Math.abs(scene.depth[i] - 0.38) < 0.001),
      middles = watch(spec.beacon.period ?? 16, 24).map(s => {
        let x = 0, y = 0, w = 0;
        for (const i of beam) {
          x += s.x[i] * s.a[i];
          y += s.y[i] * s.a[i];
          w += s.a[i];
        }
        return w > 0 ? [x / w, y / w] : null;
      }).filter(Boolean);
    const turn = middles.reduce((d, [x, y]) => Math.max(d, Math.hypot(x - middles[0][0], y - middles[0][1])), 0);
    check('beaconTurns', beam.length >= 50 && turn > 30, round(turn));
  }
  if (spec.flock) {
    const birds = ownedBy('flock'), run = watch(12, 24);
    // (dabs of one small creature lie together; the creatures lie within one flock)
    let together = 1, spread = 0;
    const middles = run.map(s => {
      const cx = birds.reduce((v, i) => v + s.x[i] / birds.length, 0),
        cy = birds.reduce((v, i) => v + s.y[i] / birds.length, 0);
      const near = birds.filter(i => birds.some(k => k !== i && Math.hypot(s.x[i] - s.x[k], s.y[i] - s.y[k]) < 10));
      together = Math.min(together, near.length / (birds.length || 1));
      spread = Math.max(spread, median(birds.map(i => Math.hypot(s.x[i] - cx, s.y[i] - cy))));
      return [cx, cy];
    });
    const travel = middles.reduce((d, [x, y]) => Math.max(d, Math.hypot(x - middles[0][0], y - middles[0][1])), 0);
    check('flockCoherent', birds.length >= 9 && birds.length <= 240 && together > 0.9 &&
      spread < (spec.flock.span ?? 118), round(together));
    check('flockTravels', birds.length > 0 && travel > 10, round(travel));
  }

  if (/sea|sail|beacon/.test(spec.kind) && !spec.lake && !spec.gull?.sea && !spec.surf?.water)
    review.push('water found by colour only: no explicit water guide');
  // (a night sky may be left clear on purpose)
  if (!spec.clouds?.ridge && !spec.atmosphere?.night) {
    if (spec.atmosphere) review.push('atmosphere only: the sky has no passing clouds');
    else if (roles.includes(1)) review.push('no travelling cloud bank');
  }
  const masks = ['anchors', 'sailboat', 'gull', 'mantle', 'boughs', 'pond', 'crowns', 'stems', 'lake', 'disc', 'lanterns',
    'surf', 'beacon', 'flock'];
  if (!masks.some(k => spec[k])) review.push('no named actor masks');
  for (const [word, key] of [['gull', 'gull'], ['sail', 'sailboat']])
    if (spec.kind?.includes(word) && !spec[key]) review.push(`kind "${spec.kind}" has no ${key} mask`);
  const tested = spec.clouds || spec.anchors?.length || spec.lake || centred || spec.lanterns ||
    (spec.kind === 'river' && spec.banks?.length > 1) || spec.gull || spec.mantle || spec.pond || spec.rainbow ||
    spec.surf?.water?.length > 2 || spec.beacon || spec.flock;
  if (!tested) review.push('no semantic guide tested: basic render checks only');

  return { title: spec.title ?? '', marks: n, checks, review };
}

function decode(art) {
  const jpeg = Buffer.from(String(art).slice(String(art).indexOf(',') + 1), 'base64');
  const rgb = execFileSync('ffmpeg', ['-loglevel', 'error', '-i', 'pipe:0', '-vf', 'scale=480:360',
    '-frames:v', '1', '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1'], { input: jpeg, maxBuffer: 16 * 1024 * 1024 });
  if (rgb.length !== 480 * 360 * 3) throw new Error(`ffmpeg gave ${rgb.length} bytes`);
  return new Uint8Array(rgb.buffer, rgb.byteOffset, rgb.length);
}

function main(file) {
  let scenes;
  try {
    if (!file) throw new Error('usage: node audit-picture-book.mjs Field-Book.html');
    const found = /window\.__FIELD = ([\s\S]*?);<\/script>/.exec(fs.readFileSync(file, 'utf8'));
    if (!found) throw new Error('no window.__FIELD payload');
    ({ scenes } = JSON.parse(found[1]));
    if (!scenes?.length) throw new Error('no scenes');
  } catch (e) {
    console.error(e.message);
    process.exitCode = 2;
    return;
  }
  const report = scenes.map(spec => {
    try {
      return auditPicture(decode(spec.art), spec);
    } catch (e) {
      return { title: spec.title ?? '', marks: 0, checks: [{ rule: 'run', pass: false, value: e.message }], review: [] };
    }
  });
  console.log(JSON.stringify(report));
  if (report.some(r => r.checks.some(c => !c.pass))) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) main(process.argv[2]);
