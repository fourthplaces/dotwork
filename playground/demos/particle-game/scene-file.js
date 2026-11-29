'use strict';
/* ============================================================
   A SCENE AS A FILE

   Turns a scene written as plain data into shapes for the game.
   This is the join between whatever makes scenes (an author, an
   AI, the picture pipeline) and the engine. It is not rules.

   A file:

     { "particles": {
         "water": { "label": "water", "color": "#6FB7FF" },
         "fur":   { "label": "fur", "of": { "snow": 2, "earth": 1, "water": 1 }, "color": "#C09B7E" }
       },
       "scenes": {
         "riverbank": { "label": "By the river", "shapes": [ {
             "id":        "river",
             "label":     "the river",
             "density":   0.6,                      (1 if left out)
             "particles": ["water"],                which particles its dots may be for, by id
             "dots":      [[x, y, z, which], ...],  where it is. "which" picks from particles (0 if left out)
             "arrow":     { "path": [[x, y, z], ...], "speed": 0.25 }      (only if things run along it)
         } ] }
       } }

   IDS AND LABELS (Craig). Everything that is referred to has an id:
   a particle, a scene, a shape. An id is like a variable name. It
   is chosen once, never shown to a reader, and never changed, and
   every reference is by id: a shape names its particles by id. A label is what a person sees
   and may be edited at any time; nothing refers to it. So a
   particle can be renamed without touching a single scene.

   In place of "dots" a shape may name a simple form ("form": "blob", "shell",
   "mound", "ground", "blades", "column" or "band") and say where and
   how big. The dots are then made here. See FORMS below.

   The dots say where a shape is, not how many particles it has:
   the game works that out, and takes as many as it needs.

   With an arrow, each dot is carried along the path, keeping its
   place beside it. A dot's place is measured once, here: how far
   along the path it lies, and how far to each side of it, in a
   frame that turns with the path.
   ============================================================ */

const sceneFile = (() => {
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const unit = a => { const l = Math.hypot(a[0], a[1], a[2]) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

  // A drawn line of a few points, made into a smooth one of many (a curve through every point).
  function smooth(path, steps = Math.max(240, 60 * (path.length - 1))) {      // sixty steps between each drawn point and the next, so no corner shows
    if (path.length < 3) { const [a, b] = [path[0], path[path.length - 1]]; return Array.from({ length: steps + 1 }, (_, i) => a.map((v, c) => v + (b[c] - v) * i / steps)); }
    const out = [], n = path.length, P = i => path[Math.max(0, Math.min(n - 1, i))], each = Math.ceil(steps / (n - 1));
    for (let i = 0; i < n - 1; i++) for (let k = 0; k < each + (i === n - 2 ? 1 : 0); k++) {
      const t = k / each, a = P(i - 1), b = P(i), c = P(i + 1), d = P(i + 2);
      out.push([0, 1, 2].map(x => 0.5 * (2 * b[x] + (c[x] - a[x]) * t + (2 * a[x] - 5 * b[x] + 4 * c[x] - d[x]) * t * t + (3 * b[x] - a[x] - 3 * c[x] + d[x]) * t * t * t)));
    }
    return out;
  }

  // The path measured: how far along each of its points is, and at each a frame (along, and two ways across) that
  // turns as little as it can from one point to the next, so a dot beside the path does not twist round it.
  function measured(path) {
    const pts = smooth(path), n = pts.length, far = new Float32Array(n), along = [], side = [], up = [];
    for (let i = 1; i < n; i++) far[i] = far[i - 1] + Math.hypot(...sub(pts[i], pts[i - 1]));
    for (let i = 0; i < n; i++) along.push(unit(sub(pts[Math.min(n - 1, i + 1)], pts[Math.max(0, i - 1)])));
    let s = unit(cross(along[0], Math.abs(along[0][1]) < 0.9 ? [0, 1, 0] : [1, 0, 0]));
    for (let i = 0; i < n; i++) {
      s = unit(sub(s, along[i].map(v => v * dot(s, along[i]))));      // kept square to the path, carried forward
      side.push(s); up.push(cross(along[i], s));
    }
    const total = far[n - 1] || 1;
    const at = u => {                                                 // the place, and the frame, a share u of the way along
      const want = Math.max(0, Math.min(1, u)) * total; let lo = 0, hi = n - 1;
      while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (far[mid] <= want) lo = mid; else hi = mid; }
      const f = (want - far[lo]) / ((far[hi] - far[lo]) || 1);
      return { p: pts[lo].map((v, c) => v + (pts[hi][c] - v) * f), i: f < 0.5 ? lo : hi };
    };
    // Where a dot lies against the path: the share of the way along at its nearest point, and how far off it is each way.
    const beside = d => {
      let best = 0, least = Infinity;
      for (let i = 0; i < n; i++) { const e = (pts[i][0] - d[0]) ** 2 + (pts[i][1] - d[1]) ** 2 + (pts[i][2] - d[2]) ** 2; if (e < least) { least = e; best = i; } }
      const off = sub(d, pts[best]);
      return [far[best] / total, dot(off, along[best]), dot(off, side[best]), dot(off, up[best])];
    };
    const beside2 = (u, s, v) => { const { p, i } = at(u), S = side[i], U = up[i]; return [p[0] + S[0] * s + U[0] * v, p[1] + S[1] * s + U[1] * v, p[2] + S[2] * s + U[2] * v]; };      // the place a share u along, and so far to each side
    return { at, beside, beside2, along, side, up };
  }

  // FORMS. A shape need not bring its own dots. It may instead name a simple form and say where and how big, and the
  // points are made here. This is for whoever cannot write thousands of dots but can say "a blob about here": an AI
  // looking at a picture, or an author's stroke. x is to the right, y is downward, z is away.
  //   blob     { at, size }                       a filled round lump; size is [across, tall, deep], or one number
  //   shell    { at, size }                       the same lump, hollow: only its surface
  //   mound    { at, size, peaks }                ground rising to peaks: at is the middle of its foot, size [across, tall, deep];
  //                                               peaks (optional) is a list of [where across (-1 to 1), how tall (0 to 1), how wide (0 to 1)]
  //   ground   { at, size }                       a flat patch; at is its middle, size [across, deep]
  //   blades   { at, size, count }                thin upright blades standing on a patch; size [across, tall, deep]
  //   column   { from, to, width }                a straight stem from one place to another
  //   band     { path, width, thickness }         a ribbon along a drawn line
  // "top" (optional, on any form) names a second particle (by its place in "particles") for the upper part: snow on a mountain.
  // A form is asked for one point at a time, by whoever needs one, so it is never made into a fixed set of dots.
  // What comes back is [x, y, z, which particle]; a band adds how far along its line the point is, and how far to each side.
  function pointsOf(form) {
    const three = (v, d) => Array.isArray(v) ? [v[0], v[1] ?? v[0], v[2] ?? v[0]] : [v ?? d, v ?? d, v ?? d];
    const at = form.at || [0, 0, 0], size = three(form.size, 0.3), top = form.top, line = form.path ? measured(form.path) : null;
    const which = high => top && high > top.above ? top.particle : 0;
    const ball = R => { let x, y, z; do { x = R() * 2 - 1; y = R() * 2 - 1; z = R() * 2 - 1; } while (x * x + y * y + z * z > 1); return [x, y, z]; };
    const kinds = {
      shell: R => { const b = ball(R), l = Math.hypot(b[0], b[1], b[2]) || 1; return [at[0] + b[0] / l * size[0] / 2, at[1] + b[1] / l * size[1] / 2, at[2] + b[2] / l * size[2] / 2, which(0.5 - b[1] / l / 2)]; },
      blob: R => { const b = ball(R); return [at[0] + b[0] * size[0] / 2, at[1] + b[1] * size[1] / 2, at[2] + b[2] * size[2] / 2, which(0.5 - b[1] / 2)]; },
      mound: R => { for (;;) { const u = R() * 2 - 1, v = R() * 2 - 1, peaks = form.peaks || [[0, 1, 1]]; let h = 0;
        for (const [where, tall, wide] of peaks) h = Math.max(h, tall * Math.max(0, 1 - Math.abs(u - where) / (wide || 1)) ** 1.3);
        h *= Math.max(0, 1 - v * v) * (0.92 + 0.1 * Math.sin(u * 9 + v * 4)); if (h < 0.03) continue;
        return [at[0] + u * size[0] / 2, at[1] - h * size[1], at[2] + v * size[2] / 2, which(h)]; } },
      ground: R => { const u = R() * 2 - 1, v = R() * 2 - 1; return [at[0] + u * size[0] / 2, at[1] + 0.02 * Math.sin(u * 5 + v * 3), at[2] + v * (form.size[1] ?? size[0]) / 2, which(0)]; },
      blades: R => { const n = form.count || 60, b = Math.floor(R() * n), t = R(), bx = Math.sin(b * 12.9898) * 43758.5453 % 1, bz = Math.sin(b * 78.233) * 12543.21 % 1, lean = Math.sin(b * 3.7) * 0.12;
        return [at[0] + bx * size[0] / 2 + lean * t * t * size[1], at[1] - t * size[1] * (0.6 + 0.4 * Math.abs(Math.sin(b * 1.3))), at[2] + bz * size[2] / 2, which(t)]; },
      column: R => { const t = R(), w = (form.width ?? 0.03) / 2, a = form.from, b = form.to; return [a[0] + (b[0] - a[0]) * t + (R() - 0.5) * w * 2, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t + (R() - 0.5) * w * 2, which(t)]; },
      band: R => { const u = R(), w = (R() - 0.5) * (form.width ?? 0.2), th = (R() - 0.5) * (form.thickness ?? 0.03), [x, y, z] = line.beside2(u, w, th); return [x, y, z, which(u), u, w, th]; },      // for a band, "top" means the far end of its line
    };
    if (!kinds[form.form]) throw new Error('There is no form called ' + form.form);
    return { point: kinds[form.form], line };
  }

  // What every shape says of itself, however it is written.
  const common = def => ({ id: def.id, name: def.label || def.id, density: def.density ?? 1, tight: !!def.tight });
  // A place beside a line: so far along it (a), to one side (s), and to the other (v), in the frame the line has just there.
  const besideAt = (line, u, a, s, v) => {
    const { p, i } = line.at(Math.max(0, Math.min(1, u))), A = line.along[i], S = line.side[i], U = line.up[i];
    return [p[0] + A[0] * a + S[0] * s + U[0] * v, p[1] + A[1] * a + S[1] * s + U[1] * v, p[2] + A[2] * a + S[2] * s + U[2] * v];
  };
  const forks = node => !!(node.then && node.then.length);

  // ----------------------------------------------------------------------------------------------------------------
  // A STREAM ALONG A FORKING ARROW.
  // "arrow": { "tree": node, "speed": s }, where a node is { "path": [[x,y,z],...], "particle": which of the shape's
  // particles, "then": [nodes] }. A node's path starts after its parent's last point. The tree may be any shape.
  //
  // A point runs along one line of the tree at a time. As it comes onto a line it picks, by chance, which line it will
  // take after that one, so that its way bends smoothly toward it. At a tip it starts again at the root.
  //
  // A spot is [how far along its line, to one side, to the other, which line of its way it is on, ...its picks so far].
  // ----------------------------------------------------------------------------------------------------------------
  function forked(def) {
    const ids = def.particles, tree = def.arrow.tree, width = def.width ?? 0.004, ways = new Map();

    // One whole way through, root to tip, as one smooth line, with where along it each of its lines ends.
    const way = picks => {
      const key = picks.join(); let got = ways.get(key); if (got) return got;
      const nodes = [tree]; for (const k of picks) nodes.push(nodes[nodes.length - 1].then[k]);
      const points = [], joints = [];
      for (const n of nodes) { points.push(...n.path); joints.push(n.path[n.path.length - 1]); }
      const path = measured(points), ends = [0, ...joints.map(j => path.beside(j)[0])]; ends[nodes.length] = 1;
      got = { path, ends }; ways.set(key, got); return got;
    };
    // The way a point is on. What it has not yet picked is filled in with the first line each time, only so that there
    // is a whole line for it to bend along.
    const wayOf = spot => {
      const picks = spot.slice(4); let node = tree;
      for (const k of picks) node = node.then[k];
      while (forks(node)) { picks.push(0); node = node.then[0]; }
      return way(picks);
    };
    // The line of the tree a point is on.
    const lineOf = spot => { let node = tree; for (let j = 0; j < spot[3]; j++) node = node.then[spot[4 + j]]; return node; };
    // A point knows the line it is on and the one after: pick whatever of that is not yet picked.
    const pickAhead = (spot, random) => {
      let node = tree, j = 0;
      for (; j < spot.length - 4; j++) node = node.then[spot[4 + j]];
      for (; j <= spot[3] && forks(node); j++) { const k = Math.floor(random() * node.then.length); spot.push(k); node = node.then[k]; }
    };
    const startAgain = (spot, random) => { spot.length = 4; spot[3] = 0; pickAhead(spot, random); };

    return { ...common(def),
      arrow: { speed: def.arrow.speed,
        // The point has come to the end of its line. It passes on to the next, or, at a tip, starts again.
        pass(spot, random) {
          if (!forks(lineOf(spot))) { startAgain(spot, random); return false; }
          spot[3]++; pickAhead(spot, random); return true;
        } },
      of: spot => ids[lineOf(spot).particle ?? 0],
      // To begin with, points are spread along every way through, as they will be once it is running.
      spot(R) {
        const spot = [0, (R() - 0.5) * width, (R() - 0.5) * width, 0];
        startAgain(spot, R);
        while (forks(lineOf(spot))) { spot[3]++; pickAhead(spot, R); }            // walk one whole way, by chance
        const lines = spot[3] + 1, somewhere = R() * lines;                       // then stand somewhere along it
        spot[3] = Math.min(lines - 1, Math.floor(somewhere)); spot[0] = somewhere - spot[3];
        spot.length = Math.min(spot.length, 4 + spot[3] + 1);                     // and forget the picks beyond the next line
        return spot;
      },
      at(spot) {
        const { path, ends } = wayOf(spot), line = spot[3], t = Math.min(1, Math.max(0, spot[0]));
        return path.beside2(ends[line] + (ends[line + 1] - ends[line]) * t, spot[1], spot[2]);
      } };
  }

  // ----------------------------------------------------------------------------------------------------------------
  // A SHAPE GIVEN AS A FORM. Each point is asked of the form afresh, so a long line is as fine as a short one.
  // ----------------------------------------------------------------------------------------------------------------
  function formed(def) {
    const ids = def.particles, { point, line } = pointsOf(def), arrow = def.arrow;
    // Still: a spot is [0, x, y, z, which particle].
    if (!arrow) return { ...common(def),
      of: spot => ids[spot[4] || 0],
      spot(R) { const [x, y, z, which] = point(R); return [0, x, y, z, which]; },
      at: ([, x, y, z]) => [x, y, z] };
    // A band with an arrow runs along its own line: a spot is [how far along, to one side, to the other, which particle].
    if (def.form === 'band' && !arrow.path) return { ...common(def),
      arrow: { speed: arrow.speed },
      of: spot => ids[spot[3] || 0],
      spot(R) { const [, , , which, u, w, th] = point(R); return [u, w, th, which]; },
      at: ([u, w, th]) => line.beside2(u, w, th) };
    // Any form may travel whole along a line of its own: a spot is [how far along, its place beside the line (3), which particle].
    const path = measured(arrow.path);
    return { ...common(def),
      arrow: { speed: arrow.speed, line: ([u]) => path.at(u).p },
      of: spot => ids[spot[4] || 0],
      spot(R) { const d = point(R), [u, a, s, v] = path.beside(d); return [u, a, s, v, d[3]]; },
      at: ([u, a, s, v]) => besideAt(path, u, a, s, v) };
  }

  // ----------------------------------------------------------------------------------------------------------------
  // A SHAPE GIVEN AS DOTS. "dots": [[x, y, z, which particle, which part], ...]. It may swing, and it may travel.
  // ----------------------------------------------------------------------------------------------------------------
  function dotted(def) {
    const ids = def.particles, dots = def.dots, of = ([, i]) => ids[dots[i][3] || 0];

    // SWING. "swing": [{ part, hinge: [[x,y,z],[x,y,z]], angle, pace, phase, lag }, ...]. A dot says which part it belongs
    // to with a fifth number. The dots of a part turn about its hinge, to and fro by the angle, pace times a second.
    // "lag": the farther a dot is from the hinge, the later it follows, so a wing bends like a wave and is not a board.
    const swings = def.swing || [], swing = swings.length > 0, TAU = Math.PI * 2;
    const byPart = new Map(swings.map(sw => [sw.part, sw])), swingOf = i => swing && dots[i][4] ? byPart.get(dots[i][4]) : null;
    const turned = (p, a, b, angle) => {                        // p, turned by the angle about the line from a to b
      const k = unit(sub(b, a)), v = sub(p, a), c = Math.cos(angle), s = Math.sin(angle), kv = dot(k, v), x = cross(k, v);
      return [0, 1, 2].map(n => a[n] + v[n] * c + x[n] * s + k[n] * kv * (1 - c));
    };
    const fromHinge = dots.map((d, i) => {                      // how far each dot is from its hinge
      const sw = swingOf(i); if (!sw) return 0;
      const [a, b] = sw.hinge, k = unit(sub(b, a)), v = sub(d, a), kv = dot(k, v);
      return Math.hypot(v[0] - k[0] * kv, v[1] - k[1] * kv, v[2] - k[2] * kv);
    });
    const angleNow = (sw, time, i) => sw.angle * Math.sin(TAU * (sw.pace * time + (sw.phase || 0) - (sw.lag || 0) * fromHinge[i]));

    // Still: a point is one of the dots, nudged a hair so that two taken from the same dot do not sit on each other.
    // A spot is [0, which dot, three small nudges].
    if (!def.arrow) return { ...common(def), of, swing,
      spot: R => [0, Math.floor(R() * dots.length), (R() - 0.5) * 0.016, (R() - 0.5) * 0.016, (R() - 0.5) * 0.016],
      at([, i, a, b, c], time = 0) {
        const rest = [dots[i][0] + a, dots[i][1] + b, dots[i][2] + c], sw = swingOf(i);
        return sw ? turned(rest, sw.hinge[0], sw.hinge[1], angleNow(sw, time, i)) : rest;
      } };

    // TRAVELLING: the whole shape goes along a line, each dot keeping its place beside it.
    // If the arrow forks, the shape takes ONE way through, all of it together, and picks afresh, by chance at each fork,
    // every time it starts again. (The points of a stream each pick for themselves: see forked, above.)
    // A spot is [how far along, which dot, which of its goes this is].
    const tree = def.arrow.tree, ways = [], wayByPicks = new Map();
    if (tree) {
      const walk = (node, points, picks) => {
        points = [...points, ...node.path];
        if (forks(node)) node.then.forEach((next, k) => walk(next, points, picks + k));
        else { wayByPicks.set(picks, ways.length); ways.push(measured(points)); }
      };
      walk(tree, [], '');
    } else ways.push(measured(def.arrow.path));
    const pickAWay = random => {
      let node = tree, picks = '';
      while (forks(node)) { const k = Math.floor(random() * node.then.length); picks += k; node = node.then[k]; }
      return wayByPicks.get(picks);
    };
    const wayOnGo = [(def.arrow.first ?? 0) % ways.length];     // which way it takes on each of its goes ("first": on the first)
    const begin = def.arrow.start || 0;                         // "start": how far along it begins
    const wayOf = spot => ways[wayOnGo[spot[2] || 0] ?? 0];
    const places = dots.map(ways[0].beside);                    // each dot's place beside the line, measured once
    const hinges = new Map(swings.map(sw => [sw, sw.hinge.map(ways[0].beside)]));
    const carried = (way, u, [, a, s, v]) => besideAt(way, u, a, s, v);

    const arrow = { speed: def.arrow.speed, line: spot => wayOf(spot).at(Math.max(0, Math.min(1, spot[0]))).p };
    if (tree) arrow.pass = (spot, random) => {                  // it has reached the tip: its next go may take another way
      const go = spot[2] = (spot[2] || 0) + 1;
      if (wayOnGo[go] === undefined) wayOnGo[go] = pickAWay(random);
      return false;
    };
    return { ...common(def), of, swing, arrow,
      spot(R) { const i = Math.floor(R() * dots.length); return [Math.min(0.999, places[i][0] + begin), i, 0]; },
      at(spot, time = 0) {
        const [u, i] = spot, way = wayOf(spot), rest = carried(way, u, places[i]), sw = swingOf(i);
        if (!sw) return rest;
        const [h0, h1] = hinges.get(sw), gone = u - places[i][0];      // the hinge is carried along with the dot
        return turned(rest, carried(way, h0[0] + gone, h0), carried(way, h1[0] + gone, h1), angleNow(sw, time, i));
      } };
  }

  // A shape is written in one of three ways.
  function shape(def) {
    if (def.arrow && def.arrow.tree && !def.dots) return forked(def);
    if (def.form) return formed(def);
    return dotted(def);
  }

  // The game's universe is keyed by id. Labels ride along for whoever shows them; the game never reads them.
  const universe = file => file.particles;
  // Everything a file refers to must be there. Better to say so here than to fail later.
  function check(file) {
    const wrong = [], has = id => Object.prototype.hasOwnProperty.call(file.particles, id);
    for (const [id, p] of Object.entries(file.particles)) if (!p.color) wrong.push('particle ' + id + ' has no colour');
    for (const [sid, scene] of Object.entries(file.scenes)) { const seen = new Set();
      for (const sh of scene.shapes) { if (seen.has(sh.id)) wrong.push('scene ' + sid + ' has two shapes with the id ' + sh.id); seen.add(sh.id);
        for (const pid of sh.particles) if (!has(pid)) wrong.push('shape ' + sh.id + ' in scene ' + sid + ' is for ' + pid + ', which is not a particle'); } }
    return wrong;
  }
  return { shapes: scene => (scene.shapes || []).map(shape), universe, check, measured };
})();
if (typeof module !== 'undefined') module.exports = sceneFile;
