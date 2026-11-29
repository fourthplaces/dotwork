'use strict';
/* ============================================================
   A SCENE AS PAINTED LAYERS  (a trial, 21 November)

   Craig: "There are canvases ... that we paint to. Then we send
   back on the z-axis. The whole panels can move from left to
   right." A scene here is a list of layers, like the flats of a
   toy theatre. Each layer is one painting, set at a distance.
   The whole of it may move, and its particles may run along
   arrows drawn on it.

   What a layer says:
     id, label   as for any shape
     painting    its dots: { width, height, painted, palette, x, y, c }
                 (written by demos/layers/tools/paintings-to-dots.py)
     only        the name of one of the painting's parts: the layer is
                 that part alone. So one painting of a tree can be a
                 trunk on one layer and each cloud of its leaves on
                 another, each at its own depth.
     depth       how far back it is. 0 is the middle of the scene;
                 more is farther, less is nearer.
     lies        IT LIES BACK, like ground: { far, near }. The top of the
                 painting is at the depth "far" and the bottom at
                 "near", and it slopes evenly between. Craig, of the
                 river: "it needs to flow from a Z index." A river on
                 a layer that lies back runs from far off to the
                 front, not only down the page.
     tilted      IT IS TILTED IN SPACE: { pitch, yaw }, turned about its
                 own middle. Craig: "3D this time." A layer that lies
                 back still looks as painted from the front; a tilted
                 one does not, it is seen at its angle, like a disc.
     bulge       it is thick in the middle: { size, amount }, both
                 as shares of its width. A galaxy's heart.
     under       the id of another layer, or several. IT MAKES WAY: where
                 that layer's paint is, this one sinks to just behind
                 it. A hill parts for a river so.
     swell       its middle is nearer than its sides, by this share of
                 its width: a rounded hill, where "lies" alone is a
                 sloping board. (A trial.)
     stroke      from 0 to 1 (a trial). ITS STILL DOTS SLIDE ALONG THE
                 WAY THE BRUSH WENT, a little, to and fro. Craig: "if
                 they're going to move ... we should be having those
                 dots follow a little path instead of just kind of
                 like floating around. Otherwise, it doesn't look
                 like brush strokes." Dots near one another slide
                 together, so it passes over the paint like a breath.
                 A scene may say it for all its layers.
     size        how large it is painted on the scene: 1 fills the
                 scene's width. (1 if not given)
     at          where its middle is, [x, y]. ([0, 0] if not given)
     density     how present it is, as for any shape. (2 if not given)
     slide       the whole layer slides sideways at this speed; to
                 the right if more than 0, to the left if less. What
                 leaves one side comes in at the other.
     across      how wide the stretch is that it slides over. (Its
                 own width, or a little more than the scene's,
                 whichever is more: so the join is out of sight.)
     runs        EACH DOT RUNS A SHORT ARROW OF ITS OWN: { by: [x, y],
                 speed }. From its place it goes "by" that much, is
                 let go, and its point starts again (rule 6), each
                 at its own moment. Nothing new: but a very short run
                 makes a star come and go, and a long slow one makes
                 a speck rise.
     loose       it is not held closely. A layer is "tight" unless it
                 says this; a loose one of low density is faint, few
                 and far-wandering, as rule 7 makes it: mist.
     swing       it swings to and fro (rule 8): { about: [x, y] in the
                 painting, from 0 to 1; angle; pace; and, if wanted,
                 phase and lag as in rule 8 }. All of it turns together
                 about that place. Or A PART OF IT swings: give "part",
                 the name of one of the painting's parts, and only that
                 part turns. Several may be given, as a list: a bird's
                 two wings, each about its own shoulder. (Which dots
                 are which part is said by the doodle: see
                 paintings-to-dots.py, --parts.)
     arrows      ARROWS DRAWN ON THE PAINTING. Craig: "I want the
                 particles to move on the wave ... swirly arrows
                 with particles going in the direction." A list of
                 { path, speed, reach }. "path" is the drawn line,
                 [[x, y], ...] in the painting, from 0 to 1. The
                 layer's dots within "reach" of the line (a share
                 of the painting's width; all of them if not given)
                 run along it, each keeping its place across the
                 stream, which is as wide at each place as it was
                 painted there. A
                 dot belongs to the nearest arrow that reaches it;
                 one that no arrow reaches stays where it is.
                 "swirl": { at: [x, y], size, turns, inward } may be
                 given in place of a path: a spiral.
                 "vary", from 0 to 1 (a trial): each particle runs
                 a little faster or slower, and drifts a little, by
                 its own measure. "yoyo", a number of seconds (a
                 trial): the flow goes one way and then comes back.
                 "run", a share of the line (a trial): a dot runs
                 so far and then starts again as another dot of the
                 painting, taken by chance, where that one was
                 painted. So the painting keeps its own shape while
                 its strokes run. Without it every dot starts again
                 at the start of the line, and the start fills with
                 what was painted at the end.

     versions,   A THING WITH VERSIONS. "versions": { name: { ... }, ... },
     as          each a picture of the same thing, saying anything a
                 layer may say (its painting, what swings). "as" names
                 the one shown; left out, the first. Shown as another
                 version, it keeps its id and so its particles, which
                 go to their places in the new picture.
     faces       'left' or 'right': which way it faces. Its picture is
                 taken to face right, unless it says "painted": 'left'.
     on          the id of another layer: IT STANDS ON THAT ONE. Its depth
                 is the depth the other has where this one's foot is,
                 and a little nearer, so it is in front of the other
                 there and behind what of the other is nearer us. A
                 boat on a river that lies back. "foot": how far down
                 its own picture its foot is (0.8 if not said).
     still       true: what would swing is held at rest. (A pause,
                 without another picture.)
     through     versions of itself it passes through on its way, in turn,
                 before the one it is shown as: see "scene", below.
     paint       its paint is its own: { size, as }. "size" is THE SIZE
                 IT IS ITSELF AT, and one thing follows from it two
                 ways. Its paint is counted there, so it is the same
                 particles whatever size it is shown (and never
                 thinned to make room in a full scene). And every
                 length inside it is written for there, so shown at
                 another size it is that share of itself in every
                 way: its strokes, its lag, its dabs. If "as" names
                 one of its versions, it has that version's amount of
                 paint in all of them. For a character, who should be
                 all there, and the same, from one scene to the next.
     entity      who it is, if that is not its id. A layer's id says
                 whose paint it takes: a layer with the id of one in
                 the scene before is handed that one's paint. Given
                 the id of something else altogether, it should say
                 who it really is: then the paint is handed over from
                 the one entity to the other, and journeys there by
                 the wind. (A mountain's paint becomes a wave.)
     arc         true: when it goes from one place to another it goes
                 on a low arc, as a bird flies. (Without, level, as a
                 boat goes on water.)
     takes       how long its move to where a scene has it may take,
                 in seconds. (Without, by how far it is.)

   Nothing here is a rule of the game. A layer becomes ordinary
   shapes: its sliding, its running and each of its arrows is an
   arrow (rule 6), and its swinging is swing (rule 8). Two things are
   done for it that a shape does not do for itself:

     - A far layer is made LARGER by as much as distance makes it
       look smaller, so that seen from the front the scene is as
       it was painted. Only when the view tilts do layers part.
     - It says HOW MUCH SPACE IT TAKES UP: the paint on it, and
       not the canvas round the paint. (See "space" in game.js.)
   ============================================================ */
const layersFile = (() => {
  const EYE = 4.2;          // how far the view stands from the middle of the scene: the same number as in draw.js
  const THICK = 0.2;        // a painting has no thickness of its own; in counting its particles it is taken to be this thick
  const TAU = Math.PI * 2, STEPS = 240;

  // A colour's name. With a shared palette ("names", from share below) it is the shared colour that stands for the
  // painting's own; without one, each layer's colours are its own, named for the layer.
  const kind = (layer, c, names) => names ? names.get(layer.painting.palette[c]) : layer.id + '_' + c;
  // The universe for ONE scene by itself, every layer bringing its own colours. (For several scenes together, use share.)
  // (Every painting a layer may show: its own, or each of its versions'. A palette is made from all of them, so that a
  //  thing can be shown as any version of itself with the colours already there.)
  const paintingsOf = l => l.versions ? Object.values(l.versions).map(v => ({ ...l, ...v })) : [l];
  const universe = scene => Object.fromEntries(scene.layers.flatMap(paintingsOf).flatMap(l => l.painting.palette.map((color, c) => [kind(l, c), { color, label: (l.label || l.id) + ' ' + (c + 1) }])));

  // ONE PALETTE FOR EVERY SCENE. "The universe is a palette" (part 1). Left to itself each painting brings ten colours of
  // its own, and four scenes came to 314 colours; the engine was made for a few dozen. This reduces all of them to "many"
  // colours that every layer shares. It returns two things: the universe to give the game, and "names", which says for
  // each painting's colour which shared colour stands for it. Give "names" to shapes, below.
  function share(scenes, many = 40) {
    const hexes = [...new Set(scenes.flatMap(sc => sc.layers.flatMap(paintingsOf).flatMap(l => l.painting.palette)))], rgb = h => [1, 3, 5].map(n => parseInt(h.slice(n, n + 2), 16));
    const pts = hexes.map(rgb), far = (a, b) => 2 * (a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2 + 3 * (a[2] - b[2]) ** 2;      // green counts most to the eye
    let centres = [pts[0]];                                      // begin with colours as far from one another as can be found
    while (centres.length < Math.min(many, pts.length)) { let best = pts[0], most = -1; for (const p of pts) { const d = Math.min(...centres.map(c => far(p, c))); if (d > most) { most = d; best = p; } } centres.push(best); }
    const nearest = p => { let n = 0, least = Infinity; centres.forEach((c, i) => { const d = far(p, c); if (d < least) { least = d; n = i; } }); return n; };
    for (let round = 0; round < 8; round++) {                    // then each shared colour settles to the middle of those it stands for
      const sums = centres.map(() => [0, 0, 0, 0]); for (const p of pts) { const s = sums[nearest(p)]; s[0] += p[0]; s[1] += p[1]; s[2] += p[2]; s[3]++; }
      centres = centres.map((c, i) => sums[i][3] ? sums[i].slice(0, 3).map(v => v / sums[i][3]) : c); }
    return { names: new Map(hexes.map((h, i) => [h, 'colour_' + (nearest(pts[i]) + 1)])),
      universe: Object.fromEntries(centres.map((c, i) => ['colour_' + (i + 1), { color: '#' + c.map(v => Math.round(v).toString(16).padStart(2, '0')).join(''), label: 'colour ' + (i + 1) }])) };
  }

  // A drawn line, smoothed and measured: where it is at any share of its length, and which way it is going there.
  function line(points) {
    const at = t => { const n = points.length - 1, f = Math.max(0, Math.min(n - 1e-9, t * n)), i = Math.floor(f), u = f - i;      // a curve through every point (Catmull-Rom)
      const p0 = points[Math.max(0, i - 1)], p1 = points[i], p2 = points[i + 1], p3 = points[Math.min(n, i + 2)];
      return [0, 1].map(k => 0.5 * (2 * p1[k] + (p2[k] - p0[k]) * u + (2 * p0[k] - 5 * p1[k] + 4 * p2[k] - p3[k]) * u * u + (3 * p1[k] - p0[k] - 3 * p2[k] + p3[k]) * u * u * u)); };
    const pts = Array.from({ length: STEPS + 1 }, (_, i) => at(i / STEPS)), far = [0];
    for (let i = 1; i <= STEPS; i++) far.push(far[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
    const length = far[STEPS] || 1;
    // WHICH WAY IS "TO ONE SIDE" TURNS SMOOTHLY ALONG THE LINE. The line is kept as many short straight pieces. Which way is
    // sideways used to be each piece's own, so it turned all at once where two pieces met; and a dot riding beside the
    // line was swung round that corner in one step: a kick every five or six steps, half as fast again, for every dot on
    // every arrow that was not dead on its line. A particle chasing its place with a pull blurred the kicks; they came
    // out as "glitching" on 21 November, when a stroke began to be drawn from the pull on its particle. Now the way
    // sideways is worked out at each joint (from the pieces either side) and turns evenly between one joint and the next.
    const sides = pts.map((_, i) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(STEPS, i + 1)], dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1; return [-dy / d, dx / d]; });
    // (Which piece that is on, is found by halving: the pieces' ends are in order. It was looked for from the first piece
    //  on, every time: a hundred and twenty looks, on the average, for each place on a line at each step.)
    const where = u => { const want = Math.max(0, Math.min(1, u)) * length; let i = 1, top = STEPS; while (i < top) { const mid = (i + top) >> 1; if (far[mid] < want) i = mid + 1; else top = mid; }
      const a = pts[i - 1], b = pts[i], f = (want - far[i - 1]) / ((far[i] - far[i - 1]) || 1), sa = sides[i - 1], sb = sides[i];
      const sx = sa[0] + (sb[0] - sa[0]) * f, sy = sa[1] + (sb[1] - sa[1]) * f, d = Math.hypot(sx, sy) || 1;
      return { p: [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], side: [sx / d, sy / d] }; };
    // The place on the line nearest a point: how far along (0 to 1), and how far to one side.
    const nearest = (x, y) => { let best = 0, least = Infinity; for (let i = 0; i <= STEPS; i++) { const d = (pts[i][0] - x) ** 2 + (pts[i][1] - y) ** 2; if (d < least) { least = d; best = i; } }
      const u = far[best] / length, w = where(u), a = pts[best === 0 ? 0 : STEPS - 1], b = pts[best === 0 ? 1 : STEPS], e = pts[best === 0 ? 0 : STEPS];
      // ("beyond": the point lies past one end of the line, not beside it. It is nearest the line's last point only because the line stops there.)
      const along = (x - e[0]) * (b[0] - a[0]) + (y - e[1]) * (b[1] - a[1]), beyond = best === 0 ? along < 0 : best === STEPS ? along > 0 : false;
      return { u, beside: (x - w.p[0]) * w.side[0] + (y - w.p[1]) * w.side[1], away: Math.sqrt(least), beyond }; };
    return { where, nearest, length };
  }
  const spiral = ({ at, size, turns = 1.75, inward = true }, shape) => { const pts = [], n = 40;
    for (let i = 0; i <= n; i++) { const f = i / n, r = size * (inward ? 1 - 0.85 * f : 0.15 + 0.85 * f), a = TAU * turns * f; pts.push([at[0] + r * Math.cos(a), at[1] - r * Math.sin(a) * shape]); }
    return pts; };

  // WHERE A LAYER'S PAINT IS, as it stands on the canvas, and how far back it is there: a function of a place that gives
  // the depth, or nothing where there is no paint. (Only for an upright layer or one that lies back; kept once worked out.)
  const PAINT = new WeakMap(), CELL = 0.03;
  function paintOf(layer, scene) {
    if (!layer || !layer.painting) return null; if (PAINT.has(layer)) return PAINT.get(layer);
    const p = layer.painting, wide = (scene.wide ?? 2.4) * (layer.size ?? 1), tall = wide * p.height / p.width, [ox, oy] = layer.at || [0, 0], lies = layer.lies, cells = new Map();
    for (let i = 0; i < p.x.length; i++) { const x = (p.x[i] / p.width - 0.5) * wide + ox, y = (p.y[i] / p.height - 0.5) * tall + oy;
      const d = lies ? lies.far + (lies.near - lies.far) * Math.max(0, Math.min(1, (y - oy) / tall + 0.5)) : layer.depth || 0, cx = Math.floor(x / CELL), cy = Math.floor(y / CELL);
      for (let a = -1; a <= 1; a++) for (let b = -1; b <= 1; b++) { const key = (cx + a) * 4096 + cy + b, was = cells.get(key); if (was === undefined || d > was) cells.set(key, d); } }      // (a little wider than the paint, so no edge shows)
    const at = (x, y) => cells.get(Math.floor(x / CELL) * 4096 + Math.floor(y / CELL)); PAINT.set(layer, at); return at;
  }

  // EACH DOT IN TURN. A shape's points are taken from its painting's dots. They used to be taken by chance, any dot any
  // number of times: of the mountain's 7,700 points a quarter fell on a dot another point already had, and a fifth of
  // its dots had none, so paint lay in piles with gaps between. Now the dots are gone through in a mixed order, each
  // once before any twice. WHICH DOT A POINT HAS depends only on which point it is (the first of its shape, the second ...):
  // so a shape shown again has the same dot at every point, and a thing that stays keeps its points.
  //   (It was said to be so before it was. This kept count for itself of how many it had given out, and went on from
  //    there each time the shape was shown: shown twice, every point of the galaxy had another dot. Astra, reviewing,
  //    21 November: a counter hidden in a function, outside the state.)
  const inTurn = (count, name) => { const order = Array.from({ length: count }, (_, i) => i); let seed = 7; for (const ch of String(name)) seed = (seed * 31 + ch.charCodeAt(0)) >>> 0;
    for (let i = count - 1; i > 0; i--) { seed = (seed * 1664525 + 1013904223) >>> 0; const j = seed % (i + 1), was = order[i]; order[i] = order[j]; order[j] = was; }
    return nth => order[nth % (count || 1)]; };

  // How many times its own size a layer is shown at: 1 for one that says no size of its own. (See "own", below.)
  const ownSizes = layer => (layer.size ?? 1) / ((layer.paint && layer.paint.size) || (layer.size ?? 1));
  // (See "WHICH LINE EACH DOT IS ON", in shapesOf. Kept by the painting, then by its lines, then by which part of it.)
  const GIVEN = new WeakMap(), NO_LINES = [];
  // (LINES ONCE GIVEN ARE NOT CHANGED: what is kept here is true only while they are as they were. So they are FIXED when
  //  first given: a page that then moves a line, or adds one, is told at once, and does not get an old answer.
  //  Astra, reviewing, 22 November: a line moved after it was first used still had the dots of where it had been.)
  //  (All the way down, whatever of it was fixed already: an array fixed by the page may still have lines in it that are not.)
  const fixed = (thing, seen = new Set()) => { if (thing && typeof thing === 'object' && !ArrayBuffer.isView(thing) && !seen.has(thing)) { seen.add(thing); Object.freeze(thing); for (const k in thing) fixed(thing[k], seen); } return thing; };
  function givenTo(p, lines = NO_LINES, part) {
    let byLines = GIVEN.get(p); if (!byLines) GIVEN.set(p, byLines = new Map()); let byPart = byLines.get(lines); if (!byPart) { byLines.set(lines, byPart = new Map()); fixed(lines); }
    if (byPart.has(part)) return byPart.get(part);
    const tall = p.height / p.width, drawnOf = a => { const drawn = a.swirl ? spiral(a.swirl, p.width / p.height) : a.path; return a.speed < 0 ? [...drawn].reverse() : drawn; };
    const ways = lines.map(a => ({ line: line(drawnOf(a).map(([fx, fy]) => [fx - 0.5, (fy - 0.5) * tall])), reach: a.reach ?? 9 })), on = lines.map(() => []), rest = []; let mine = 0;
    for (let i = 0; i < p.x.length; i++) { if (part >= 0 && p.p[i] !== part) continue; mine++; let best = -1, least = Infinity, at = null; const x = p.x[i] / p.width - 0.5, y = (p.y[i] / p.height - 0.5) * tall;
      // (PAINT PAST THE END OF A LINE IS NOT ON IT, and stays where it was painted. It used to be put at the line's last
      //  point; and a dot at the very end was then counted as at the very start, since "how far along" was taken round
      //  from 1 to 0. So the paint beyond a line's end appeared in a row across its START. On the galaxy, whose arms run
      //  in to the heart, that was the heart's brightest paint in a bar at each arm's tip: 391 places at one point,
      //  where an even share would be 115. Found 21 November, looking for why the start of the spiral was fat.)
      for (let k = 0; k < ways.length; k++) { const n = ways[k].line.nearest(x, y); if (!n.beyond && n.away <= ways[k].reach && n.away < least) { least = n.away; best = k; at = n; } }
      if (best >= 0) on[best].push([i, at.u, at.beside]); else rest.push(i); }
    const out = { on, rest, mine }; byPart.set(part, out); return out;
  }
  function shapesOf(layer, scene, names) {
    const p = layer.painting, wide = (scene.wide ?? 2.4) * (layer.size ?? 1), tall = wide * p.height / p.width, [ox, oy] = layer.at || [0, 0];
    const depth = layer.depth || 0, lies = layer.lies;
    // LENGTHS INSIDE AN ENTITY ARE THE ENTITY'S OWN. An entity that says the size it is itself at ("paint": { size }) has
    // every length inside it written for that size: how far a dab is nudged, how far a stroke slides, how much a wing's
    // tip lags, how fast its water runs. Shown at another size, each is the same share of it ("own": how many times its
    // own size it is shown at). So it is the same thing inside at any size, and told to grow it does not change inside.
    //   (They were all the page's. A bird shown small had the same lag across a wing a quarter the size; and since her
    //    shapes are made at the size she is going to, told to grow she changed inside at once. Astra, reviewing, 22 November.)
    // The game is told the same share ("scale", in "scene" below), and does the same with how far its paint settles and
    // roams, and a drawing with how big its dabs are: so it is that share in every way, as if that much farther off.
    // A layer that says no size of its own is part of the scene, and is measured as it stands in it.
    const own = ownSizes(layer);
    // How far back a place on the layer is: one depth for an upright layer; for one that lies back, by how far down the painting it is.
    // And if it swells, its middle is nearer than its sides: a hill, not a board.
    // And it may make way for another layer ("under"): where that one's paint is, this one sinks to just behind it. A hill
    // parts for a river so: it has a valley where the water runs. Craig, of solid paint: "it looks like the water is
    // actually being covered by the hills"; and asked how they should be arranged: "Hills part for river".
    const over = [].concat(layer.under || []).map(id => paintOf((scene.layers || []).find(l => l.id === id), scene)).filter(Boolean);
    const swell = (layer.swell || 0) * wide, deep = (y, x) => (lies ? lies.far + (lies.near - lies.far) * Math.max(0, Math.min(1, (y - oy) / tall + 0.5)) : depth)
      - (swell ? swell * Math.max(0, 1 - ((x - ox) / (wide / 2)) ** 2) : 0);
    // (Whether a dab is where the other's paint is, is asked of where the dab BELONGS ("hx, hy"), not of where it is just
    //  then in its stroke. A dab at the river's edge slid to and fro along its stroke, in and out of the river's paint;
    //  so its place leapt back behind the river and out again, a long way in depth, for ever, and the particle on it
    //  never stopped chasing. Craig, 22 November: "some crazy particles that are kind of moving across the screen randomly.")
    // WHAT IS PAINTED BEHIND WHAT IS SAID BY ITSELF ("behind": how much farther back a dab is PAINTED than it is). Where
    // the other layer's paint is, a dab of this one is painted just behind it; and it is not moved, nor made smaller or
    // darker, to say so.
    //   (It was said by moving the dab back, to just behind the other. How deep a dab is, is also how big and how dark
    //    it is drawn: so a hill's dab that came to the river's edge leapt back most of a unit, and shrank and dimmed on
    //    the way. Craig, 22 November: "Literally same hill. Same dot.")
    const behind = over.length ? (d, hy, hx) => { let back = 0; for (const o of over) { const there = o(hx, hy); if (there !== undefined && there + 0.08 - d > back) back = there + 0.08 - d; } return back; } : () => 0;
    const runs = !layer.slide && layer.runs, slide = layer.slide || 0, across = layer.across ?? Math.max(wide, (scene.wide ?? 2.4) * 1.3);
    // What swings: each swing with the place it turns about, and for each dot, which swing (if any) carries it.
    const swings = [].concat(layer.swing || []).map((sw, k) => ({ ...sw, k, pivot: [(sw.about[0] - 0.5) * wide + ox, (sw.about[1] - 0.5) * tall + oy], which: sw.part === undefined ? -1 : (p.parts || []).indexOf(sw.part) }));
    const paces = swings.map(sw => sw.pace);
    // (Which swing carries each dot is worked out once, and kept.)
    const carrier = new Int8Array(p.x.length).fill(-2), swingOf = i => { let k = carrier[i]; if (k === -2) { k = swings.findIndex(sw => sw.which < 0 || (p.p && p.p[i] === sw.which)); carrier[i] = k; } return k < 0 ? undefined : swings[k]; }, turn = swings.length > 0;
    const x0 = i => (p.x[i] / p.width - 0.5) * wide + ox, y0 = i => (p.y[i] / p.height - 0.5) * tall + oy;
    const tilted = layer.tilted, bulge = layer.bulge, tp = tilted ? [Math.cos(tilted.pitch || 0), Math.sin(tilted.pitch || 0), Math.cos(tilted.yaw || 0), Math.sin(tilted.yaw || 0)] : null;
    // ("stands": where the layer's entity is at this moment, if the game says: its middle, in the layer's own plane, and
    //  how many times the size it is. A layer that makes way for another asks where each dab is NOW, not where it will
    //  be when its entity has arrived. Craig, 22 November, of hills sliding by: "Literally same hill. Same dot." Asked
    //  of where the hill was going, hundreds of its places leapt in depth at the tap, and their dots after them.)
    const placed = (x, y, i, hx = x, hy = y, stands) => { const jitter = (i * 7919) % 1000 / 1000 - 0.5;
      if (stands) { hx = stands.x + (hx - ox) * stands.k; hy = stands.y + (hy - oy) * stands.k; }
      if (tilted) {                                                // turned about its own middle: first tipped back, then swung round
        const lx = x - ox, ly = y - oy, grow = (EYE + depth) / EYE;
        const lz = jitter * 0.03 * own + (bulge ? ((i * 104729) % 1000 / 1000 - 0.5) * 2 * bulge.amount * wide * Math.exp(-(lx * lx + ly * ly) / (bulge.size * wide) ** 2) : 0);
        const y1 = ly * tp[0] - lz * tp[1], z1 = ly * tp[1] + lz * tp[0], x2 = lx * tp[2] + z1 * tp[3], z2 = -lx * tp[3] + z1 * tp[2];
        return [(ox + x2) * grow, (oy + y1) * grow, depth + z2 * grow]; }
      // (It is spread by the depth it is really at, its small nudge in depth and all: so it is SEEN exactly where its
      //  painting has it. The nudge is a share of the thing, whatever depth the thing is at.)
      const d = deep(y, x), z = d + jitter * 0.03 * own, grow = (EYE + z) / EYE; return [x * grow, y * grow, z, behind(d, hy, hx)]; };
    // The way the brush went under a dot, if the painting says (see paintings-to-dots.py): as an angle, or not a number where the paint is flat.
    const lieOf = i => p.a && p.a[i] !== 255 ? p.a[i] * Math.PI / 180 : NaN;
    // THE BRUSH AT EACH POINT, for a drawing that asks ("brush"). The painting has it for every dot, worked out from the
    // illustration by tools/brush-for-dots.py; here it is only put into the scene's own measure:
    //   way     which way a stroke lies there (an angle)
    //   across  how far the paint stays this colour to either side of the stroke: a mark wider than twice this lies over what is beside it
    //   along   the same along the stroke: how long a stroke may be
    //   bend    how much the way turns for each unit along the stroke
    // Nothing if the painting has no brush, or cannot tell the way at that dot.
    const brushes = p.w ? new Array(p.x.length) : null, measure = wide / p.width;
    const brushAt = i => !brushes || p.w[i] === 255 ? null : brushes[i] || (brushes[i] = { way: p.w[i] * Math.PI / 180, across: p.ra[i] * measure, along: p.rl[i] * measure, bend: p.b[i] * Math.PI / 180 / (12 * measure) });
    // ("thing" and "form": what thing this shape is part of, and which picture of it this is. The game uses them only to
    //  tell a thing that has moved from a thing that has become another picture: see game.js, "reformed".)
    // ("entity" and "form": what entity this shape is part of, and which picture of it this is. "paces": the pace of each
    //  of its swings, for the game, which holds how far each has swung.)
    // ("paint": an entity may say that its paint is its own. Then it is never thinned to make room; it is counted at the
    //  size it says ("size"), so it is the same particles whatever size it is shown; and as the version it says ("as"),
    //  so it has the same paint in every version of it. Without that a boat had 9,175 particles from one side and 16,679
    //  from another, and at every turn a third of her left or arrived. Craig, 22 November: "the sailboat is still like
    //  really explosive as it moves through the scene.")
    const itsOwn = layer.paint, countedAs = itsOwn && layer.paintOf ? layer.paintOf : p, sized = itsOwn && itsOwn.size ? (itsOwn.size / (layer.size ?? 1)) ** 2 : 1;
    const common = (tag, share) => ({ id: layer.id + tag, name: layer.label || layer.id, density: layer.density ?? 2, tight: !layer.loose, whole: !!itsOwn,
      entity: layer.entity ?? layer.id, form: (p.picture || '') + '|' + (layer.as || '') + '|' + (layer.faces || '') + '|' + (layer.only ?? ''), ...(swings.length ? { paces } : {}),
      space: countedAs.painted * wide * wide * countedAs.height / countedAs.width * sized * THICK * share() });      // the paint, not the canvas, and this part's share of it

    // ARROWS DRAWN ON THE PAINTING. Each dot goes to the nearest arrow that reaches it, and remembers its place on that line.
    const arrows = (layer.arrows || []).map(a => { const drawn = a.swirl ? spiral(a.swirl, p.width / p.height) : a.path, way = a.speed < 0 ? [...drawn].reverse() : drawn;
      return { ...a, line: line(way.map(([fx, fy]) => [(fx - 0.5) * wide + ox, (fy - 0.5) * tall + oy])), reach: (a.reach ?? 9) * wide, dots: [] }; });
    // WHICH LINE EACH DOT IS ON, AND WHERE ON IT, IS THE PAINTING'S AND ITS LINES' ALONE: it does not depend on where the
    // layer is put, nor how big. So it is worked out once for a painting and its lines, in the painting's own measure (as
    // wide as one), and kept ("given"); a layer only puts it into the scene's measure.
    //   (It was worked out afresh every time a scene was made: for every dot, every line, 241 places along each. That
    //    was most of the 80 thousandths of a second a scene took to make, in which the picture stood still at a tap.)
    const part = layer.only === undefined ? -1 : (p.parts || []).indexOf(layer.only);      // ("only": the layer is one part of its painting)
    const given = givenTo(p, layer.arrows, part), rest = given.rest, mine = given.mine;
    arrows.forEach((a, k) => { a.dots = given.on[k].map(([i, u, beside]) => [i, u, beside * wide]); });
    // HOW WIDE THE STREAM IS at each place along its arrow, read from the painting itself: a river painted narrow far off
    // and wide near to keeps that as it runs. A dot remembers its place ACROSS the stream as a share of the width there,
    // so in the narrows it is drawn in and in the wide water it spreads out. (Without this, every dot kept its first
    // distance from the line, and the river ran at one width from end to end.)
    const BINS = 24;
    for (const a of arrows) { const bins = Array.from({ length: BINS }, () => []);
      for (const [, u, beside] of a.dots) bins[Math.min(BINS - 1, Math.floor(u * BINS))].push(Math.abs(beside));
      let width = bins.map(b => b.length > 4 ? b.sort((x, y) => x - y)[Math.floor(b.length * 0.9)] : 0), most = Math.max(...width, 1e-6);
      width = width.map((w, n) => { if (w) return w; for (let k = 1; k < BINS; k++) { const near = width[n - k] || width[n + k]; if (near) return near; } return most; });      // an empty stretch takes its neighbour's
      width = width.map((w, n) => (width[Math.max(0, n - 1)] + 2 * w + width[Math.min(BINS - 1, n + 1)]) / 4);
      a.wide = u => { const f = Math.max(0, Math.min(BINS - 1, u * BINS - 0.5)), n = Math.floor(f), m = Math.min(BINS - 1, n + 1); return Math.max(1e-6, width[n] + (width[m] - width[n]) * (f - n)); };
      for (const d of a.dots) d[2] = Math.max(-1.25, Math.min(1.25, d[2] / a.wide(d[1]))); }

    // TWO THINGS AN ARROW ON A LAYER MAY SAY (trials, 21 November), or a scene for all its arrows:
    //
    //   vary    from 0 to 1. EACH PARTICLE IS A LITTLE ITS OWN AS IT RUNS. Craig: "make particles following a path to be
    //           a bit variable as it moves." Some run a little faster and some a little slower (five speeds, given out
    //           by chance, up to a quarter either way), and each drifts a little to one side and back along the way, by
    //           its own measure. The stream as a whole is held as closely as before.
    //           (First tried as "wind": the stream faster in its middle, weaving and gusting all together. Craig: "I
    //           think what we had before was better. Closer.")
    //
    //   strung  a share of the arrow's length. A THING THAT TRAVELS WHOLE IS DRAWN OUT ALONG ITS PATH. Craig, of a falling
    //           leaf: "They should be following a path ... It's kind of coming out like a blob." See below.
    //
    //   yoyo    a number of seconds. THE FLOW GOES ONE WAY AND THEN COMES BACK. Craig: "would be good to be able to
    //           reverse flow. Maybe something like a yoyo effect." Every dot is carried along the arrow and back again,
    //           all together, once in that many seconds, as fast at its fastest as the arrow's speed. Nothing is let go
    //           and nothing starts again: this is not an arrow of rule 6 but a point moving to and fro of itself, which
    //           is rule 8. A dot that comes to an end of the line turns back there.
    const out = [], SPEEDS = 5, fold = u => { u = ((u % 2) + 2) % 2; return u > 1 ? 2 - u : u; };      // back and forth between 0 and 1
    arrows.forEach((a, k) => { if (!a.dots.length) return;
      const vary = Math.max(0, Math.min(1, a.vary ?? scene.vary ?? 0)), yoyo = a.yoyo ?? scene.yoyo ?? 0, long = a.line.length / own, strung = a.strung || 0;      // ("long": how long the line is, at the entity's own size)
      const ownOf = i => ((i * 2654435761) >>> 0) / 4294967296;                    // a number from 0 to 1 that is each dot's own
      const drift = (u, i) => vary ? vary * 0.12 * Math.sin(TAU * (u * long / (0.3 + 0.5 * ownOf(i)) + ownOf(i + 7))) : 0;      // to one side and back, each by its own measure
      // ("home": how far along the line the dab belongs, if it only goes to and fro about that: see "behind".)
      // (Where a dab belongs never changes, so it is worked out once for each, and kept: "homes".)
      const homes = new Map(), homeOf = (home, i, across) => { let at = homes.get(i); if (!at) { const h = a.line.where(home), by = (across + drift(home, i)) * a.wide(home); homes.set(i, at = [h.p[0] + h.side[0] * by, h.p[1] + h.side[1] * by]); } return at; };
      const there = (u, i, across, home, stands) => { const w = a.line.where(u), beside = (across + drift(u, i)) * a.wide(u), x = w.p[0] + w.side[0] * beside, y = w.p[1] + w.side[1] * beside;
        if (home === undefined || !over.length) return placed(x, y, i, x, y, stands); const h = homeOf(home, i, across); return placed(x, y, i, h[0], h[1], stands); };
      if (yoyo) {      // to and fro, all together: one shape, with no arrow
        const reach = Math.abs(a.speed) * yoyo / (TAU * long);
        out.push({ ...common('~' + (k + 1), () => a.dots.length / p.x.length), swing: true,
          of: ([, n]) => kind(layer, p.c[a.dots[n][0]], names), brush: ([, n]) => brushAt(a.dots[n][0]),
          spot: (take => (R, nth = 0) => { const n = take(nth); return [a.dots[n][1], n]; })(inTurn(a.dots.length, layer.id + '/arrow')),
          at([u, n], time = 0, turns, stands) { const [i, , across] = a.dots[n]; return there(fold(u + reach * Math.sin(TAU * time / yoyo)), i, across, u, stands); } });
        return; }
      // The speeds of the stream. With no variation: one speed, and one shape.
      // STRUNG OUT: a thing that travels whole along an arrow may be drawn out along it, so that it follows its path as a
      // short line and not as a lump. Each dot sets out a little behind its place, by its own measure, up to "strung" of
      // the arrow's length. Such a thing must hold together, so its dots all keep one speed; "vary" then only lets each drift.
      const behind = i => strung ? ownOf(i + 11) * strung : 0;
      const groups = vary && !strung ? Array.from({ length: SPEEDS }, (_, g) => ({ faster: 1 + vary * 0.25 * (g / (SPEEDS - 1) * 2 - 1), dots: a.dots.filter(d => Math.floor(ownOf(d[0] + 3) * SPEEDS) === g), tag: '.' + (g + 1) })) : [{ faster: 1, dots: a.dots, tag: '' }];
      for (const group of groups) { if (!group.dots.length) continue;
        // A spot is [how far along the arrow, which of this group's dots]. The dot keeps its place across the stream all the way.
        out.push({ ...common('~' + (k + 1) + group.tag, () => group.dots.length / p.x.length), arrow: { speed: Math.abs(a.speed) * group.faster * own,      // (as fast as it says, at its own size)
            // ("run": a dot runs so far and starts again as another dot of the painting, taken by chance. Its run is set about
            //  where that dot was painted: it starts half a run before it and ends half a run after. Started AT its painted
            //  place, every dot ran on from there, and the paint as a whole drifted toward the end of the line.)
            ...(a.run > 0 && !strung ? { run: a.run, again(spot, random) { const n = Math.floor(random() * group.dots.length); spot[0] = Math.max(0, group.dots[n][1] - a.run / 2); spot[1] = n; } } : {}) },
          of: ([, n]) => kind(layer, p.c[group.dots[n][0]], names), brush: ([, n]) => brushAt(group.dots[n][0]),
          spot: (take => (R, nth = 0) => { const n = take(nth); return [(Math.min(0.99999, group.dots[n][1]) - behind(group.dots[n][0]) + 1) % 1, n]; })(inTurn(group.dots.length, layer.id + '/run' + group.tag)),
          at([u, n], time, turns, stands) { const [i, , across] = group.dots[n]; return there(u, i, across, undefined, stands); } }); } });

    // STROKE: how far a still dot slides along the way the brush went there, and when. (A point moving of itself, to and fro: rule 8.)
    const stroke = Math.max(0, Math.min(1, layer.stroke ?? scene.stroke ?? 0)), reachOf = 0.022 * (scene.wide ?? 2.4) * stroke * own;
    const slid = (i, x, y, time) => { const lie = lieOf(i); if (!stroke || lie !== lie) return 0; return reachOf * Math.sin(TAU * (0.09 * time + (x - ox) / own * 0.55 + (y - oy) / own * 0.4 + ((i * 2654435761) >>> 0) / 4294967296 * 0.25)); };
    if (rest.length) {      // What no arrow reaches: the layer as a whole, still, or sliding, or swinging.
      const whole = { ...common('', () => rest.length / p.x.length),
        of: ([, n]) => kind(layer, p.c[rest[n]], names), brush: ([, n]) => brushAt(rest[n]),
        // A spot is [how far along its slide, which dot, two small nudges]. A layer that does not slide stays at 0.
        spot: (take => (R, nth = 0) => { const n = take(nth), i = rest[n], u = runs ? R() : ((x0(i) - ox) / across + 0.5) % 1; return [slide < 0 ? 1 - u : u, n, (R() - 0.5) * 0.01, (R() - 0.5) * 0.01]; })(inTurn(rest.length, layer.id + '/rest')),      // a dot that runs begins anywhere along its run
        at([u, n, a, b], time = 0, turns, stands) { const i = rest[n];
          let x = x0(i) + a * own, y = y0(i) + b * own, shift = 0;
          if (slide) { const f = slide < 0 ? 1 - u : u; shift = (f - 0.5) * across + ox - x0(i); }       // how far the slide has carried this dot
          if (runs) { x += runs.by[0] * own * u; y += runs.by[1] * own * u; }                                      // how far along its own short arrow it is
          const hx = x + shift, hy = y;                                                                // where it belongs, before its stroke carries it
          if (stroke) { const by = slid(i, x, y, time), lie = lieOf(i); if (by) { x += Math.cos(lie) * by; y += Math.sin(lie) * by; } }      // along the brush's way
          const sw = turn && swingOf(i);
          if (sw) {                                                // swing: it turns about its place, to and fro; the farther from that place, the later, if it says "lag"
            const dx = x - sw.pivot[0], dy = y - sw.pivot[1], angle = layer.still ? 0 : sw.angle * Math.sin(TAU * ((turns && turns[sw.k] !== undefined ? turns[sw.k] : sw.pace * time) + (sw.phase || 0) - (sw.lag ? sw.lag * Math.hypot(dx, dy) / own : 0)));      // ("still": what would swing is held at rest)
            const c = Math.cos(angle), s = Math.sin(angle); x = sw.pivot[0] + dx * c - dy * s; y = sw.pivot[1] + dx * s + dy * c;
          }
          return placed(x + shift, y, i, hx, hy, stands); } };
      if (slide) whole.arrow = { speed: Math.abs(slide) };
      if (runs) whole.arrow = { speed: runs.speed * own };
      if (turn || stroke || over.length) whole.swing = true;      // (one that makes way for another is asked where its points are at every step: that depends on where it stands)
      out.unshift(whole);
    }
    return out;
  }

  // Far layers first, so the list reads from the back of the stage to the front.
  const back = l => l.lies ? (l.lies.far + l.lies.near) / 2 : (l.depth || 0);
  // Two things a SCENE may say about all its layers at once:
  //   apart   every depth is multiplied by this: 1 is as written, more sets the layers further from one another.
  //   vary    from 0 to 1, and yoyo, a number of seconds: for every arrow drawn on a layer, unless the arrow says its own.
  //           See where arrows are made into shapes, above. (Trials.)
  //   stroke  from 0 to 1: every layer's still dots slide along the brush's way, unless the layer says its own. (A trial.)
  //   haze    from 0 to 1: the farther back a layer is, the less dense it is made (part 7), so that distance shows as
  //           faintness and looseness. 0, or not given, leaves every layer as dense as it says.
  // A THING WITH VERSIONS. A layer may be several pictures of one thing ("versions", each with a name), of which one is
  // shown ("as"). A version is whatever a layer is: its painting, what moves in it, and so on; what the layer says for
  // itself (its id, where it is, how large) holds for every version. Craig, 21 November: "I may have a bird. I define
  // the first version of the bird, and ... within that first version ... it flaps its wings, and then I create a second
  // version ... that doesn't flap its wings ... a side profile ... a fourth version where it's drinking water."
  // Nothing in the game knows of versions. A thing shown as another version is the same id with another shape, and
  // what keeps its id keeps its particles (Stay, rule 4): they go to their places in the new picture.
  const versionOf = l => { if (!l.versions) return l; const as = l.as ?? Object.keys(l.versions)[0], version = l.versions[as];
    if (!version) throw new Error('The layer ' + l.id + ' has no version called ' + as); const { versions, ...rest } = l;
    // ("paint": { as }: the version whose amount of paint the entity has, whichever version of it is showing.)
    const counted = l.paint && l.paint.as, measure = counted !== undefined ? versions[counted] : null; if (counted !== undefined && !measure) throw new Error('The layer ' + l.id + ' has no version called ' + counted + ' to be counted as');
    return { ...rest, ...version, as, ...(measure ? { paintOf: measure.painting } : {}) }; };
  // WHICH WAY A THING FACES ("faces": 'left' or 'right'). A painting faces one way; shown facing the other, it is turned
  // half way round about its own upright ("tilted", which any layer may be). Its picture is taken to face right unless it
  // says otherwise ("painted": 'left'). Craig, 21 November: "can we rotate her horizontally too? This should be possible
  // with any entity." It was, but only by saying a tilt of half a turn, which nobody would think to say.
  const facing = l => { if (!l.faces || l.faces === (l.painted || 'right')) return l; return { ...l, tilted: { ...(l.tilted || {}), yaw: ((l.tilted && l.tilted.yaw) || 0) + Math.PI } }; };
  // A THING THAT STANDS ON ANOTHER ("on": the other's id). It is given the depth the other has at the place where this
  // one's foot is, and a little nearer. Craig, 22 November: "I'm hardly able to actually see the boat going down the
  // river. The river is hiding the boat completely."
  //   (The river lies back: it is far off at the top of its picture and close to us at the bottom. The boat stood at
  //    one depth, said by hand, wherever on the river it was. Most of the river that crossed it on the page was nearer
  //    us than it was, and was painted over it.)
  const NEARER = 0.2;
  const standing = (scene, layers, among) => layers.map(l => { const under = l.on && among.find(o => o.id === l.on); if (!under) return l;
    const wide = (scene.wide ?? 2.4), tallOf = o => wide * (o.size ?? 1) * o.painting.height / o.painting.width, foot = (l.at ? l.at[1] : 0) + ((l.foot ?? 0.8) - 0.5) * tallOf(l);
    const there = under.lies ? under.lies.far + (under.lies.near - under.lies.far) * Math.max(0, Math.min(1, (foot - (under.at ? under.at[1] : 0)) / tallOf(under) + 0.5)) : (under.depth || 0);
    return { ...l, depth: there - NEARER }; });
  // (A scene may be asked for only some of its layers ("layers"), while the rest are still there to stand on ("among").)
  const settled = scene => { const apart = scene.apart ?? 1, haze = scene.haze || 0;
    const set = l => { l = facing(versionOf(l)); return { ...l, depth: (l.depth || 0) * apart, lies: l.lies && { far: l.lies.far * apart, near: l.lies.near * apart },
      density: (l.density ?? 2) * (1 - haze * Math.max(0, Math.min(1, (back(l) + 0.7) / 2.2))) }; };
    const all = scene.layers.map(set); return standing(scene, all, scene.among ? scene.among.map(set) : all); };
  const shapes = (scene, names) => { const all = settled(scene), as = { ...scene, layers: all };      // (the layers as they stand, for one that makes way for another)
    return [...all].sort((a, b) => back(b) - back(a)).flatMap(l => shapesOf(l, as, names)); };
  // A SCENE WITH ITS ENTITIES, for the game, which holds where each one is (game.js, part 9). Every layer is an entity.
  // Its frame is where it is and how big, as it really stands in this scene (on its river, at its depth). Its shapes
  // are given as they stand in this scene too, but said INSIDE that frame; so the game, putting them back by the frame,
  // has them exactly where the scene has them, and on the way from one scene to the next has them wherever the entity
  // is. A layer that is in the next scene too, in another place or at another size, is taken there with its paint.
  // ("shapes", above, gives the same shapes on the page, with no frames said: for a tool that only wants to see them.)
  // WHAT A LAYER MAKES HAS A NAME ("inside"): everything it is made from, said as words. All the layer says; what the
  // scene says for all its layers; the colours' names. WHERE IT STANDS IS LEFT OUT ONLY FOR A LAYER THAT STANDS UPRIGHT
  // AND BY ITSELF: such a layer is the same inside wherever it is put. One that lies back is not (where it stands goes
  // into how its depth is seen), nor one that stands on another or makes way for one, whose name has all the other says too.
  //   (Every layer's place was left out. A layer that lies back, set down one unit to the side, was named as before and
  //    was 0.07 otherwise inside. Astra, reviewing, 22 November.)
  //   So the same layer in two beats of a story is named alike, though each beat says it afresh, and the game leaves it
  //   as it stands (game.js, "fillPlaces"). The name is true: test/forms.test.mjs holds that what is named alike is
  //   alike, point for point.
  //   (A painting, a function, a row of numbers is known by which it is, not by what is in it: these are not changed
  //    once given.)
  // AND WHAT IS NAMED ALIKE AND STANDS IN THE SAME PLACE IS MADE ONCE ("MADE"), for every scene that asks.
  //   (It was known by being the very same object, and only among the pictures a layer passes through on its way.)
  const WHICH = new WeakMap(); let which = 0; const whichOf = thing => { if (!WHICH.has(thing)) WHICH.set(thing, '#' + ++which); return WHICH.get(thing); };
  const words = said => JSON.stringify(said, (k, v) => typeof v === 'function' || (v && typeof v === 'object' && (k === 'painting' || ArrayBuffer.isView(v))) ? whichOf(v) : v);
  // (Kept with the palette it was made for, and let go with it: a page that makes many stages does not keep them all.)
  const MADE_FOR = new WeakMap(), NO_NAMES = {};
  const standsAs = (of, names) => { const all = settled(of), as = { ...of, layers: all }, entities = {}; const palette = names || NO_NAMES; if (!MADE_FOR.has(palette)) MADE_FOR.set(palette, new Map()); const MADE = MADE_FOR.get(palette);
    const { layers, among, takes: _t, follows: _f, apart: _a, ...forAll } = of, scenewide = whichOf(palette) + words(forAll) + (among ? whichOf(among) : '');
    const shapes = [...all].sort((a, b) => back(b) - back(a)).flatMap(l => {
      // ITS FRAME IS IN THE PICTURE: where the layer is on the page as one looks at it, how deep, and how big it is there.
      // (See "lens" in game.js. Its shapes are worked out in space, as ever, and said inside that frame: each point
      //  taken back to where it is SEEN, by its own depth. So a layer that lies back is the same inside wherever on the
      //  page it is put.)
      const d = l.depth || 0, g = (EYE + d) / EYE, s = l.size ?? 1, c = [l.at ? l.at[0] : 0, l.at ? l.at[1] : 0, d];
      // ("scale": what share of its own size it is shown at. The game makes its paint, and a drawing its dabs, that share.)
      entities[l.entity ?? l.id] = { at: c, size: s, scale: ownSizes(l), ...(l.arc ? { arc: true } : {}), ...(l.takes ? { takes: l.takes } : {}) };
      const leans = [].concat(l.under || [], l.on || []).map(id => all.find(o => o.id === id)).filter(Boolean), { at, takes, arc, ...rest } = l;
      const inside = scenewide + words(leans.length || l.lies ? { ...rest, at } : rest) + leans.map(words).join(''), known = inside + words(at || 0);
      if (MADE.has(known)) return MADE.get(known);
      // (What runs in an entity runs inside it: the game is told an arrow's speed in the entity's own measure, as it is its points.)
      // (A layer that makes way for another is told where its entity stands at that moment: see "placed". No other asks.)
      const asks = [].concat(l.under || []).length > 0;
      const shapes = shapesOf(l, as, names).map(shape => ({ ...shape, inside: inside + '|' + shape.id, ...(shape.arrow ? { arrow: { ...shape.arrow, speed: shape.arrow.speed / (s * g) } } : {}), at: (spot, time, turns, f) => { const p = shape.at(spot, time, turns, asks && f ? { x: f.x, y: f.y, k: f.size / s } : undefined), seen = EYE / (EYE + p[2]); return [(p[0] * seen - c[0]) / s, (p[1] * seen - c[1]) / s, (p[2] - c[2]) / s, (p[3] || 0) / s]; } }));
      MADE.set(known, shapes); return shapes; });
    return { entities, shapes, lens: EYE, ...(of.takes ? { takes: of.takes } : {}) }; };
  // A LAYER MAY PASS THROUGH OTHER PICTURES OF ITSELF ON ITS WAY ("through": versions of it, in turn, before the one it is
  // shown "as"). A boat that was bow-on and is to be side-on comes round through the views between, as she goes.
  // Craig, 22 November: "If it can move, sway, or change shapes, that would be awesome."
  // Nothing new is asked of the game for it but that a scene may say what follows it (game.js, "follows"). The scene is
  // made once for each picture on the way, each the same but for that; each says the next follows it, after an even
  // share of the time the move takes ("takes", which the scene says: 2.4 seconds if it does not). The game goes from
  // one to the next as it goes from any scene to any other: what is the same stays, and what is another picture of
  // itself has its paint shift to spots near it. (What does not change on the way is named alike in each, and made once.)
  const scene = (of, names) => { const passing = of.layers.filter(l => l.through && l.through.length); if (!passing.length) return standsAs(of, names);
    const steps = Math.max(...passing.map(l => l.through.length)) + 1, takes = of.takes ?? 2.4;
    const at = k => ({ ...of, takes, layers: of.layers.map(l => { if (!l.through || !l.through.length) return l; const { through, ...rest } = l, all = [...through, l.as]; return { ...rest, as: all[Math.min(all.length - 1, Math.floor(k * all.length / steps))] }; }) });
    let made = null; for (let k = steps - 1; k >= 0; k--) { const one = standsAs(at(k), names); if (made) one.follows = { scene: made, after: takes / steps }; made = one; }
    return made; };
  return { universe, shapes, scene, share, back, EYE, versionOf };
})();
if (typeof module !== 'undefined') module.exports = layersFile;
