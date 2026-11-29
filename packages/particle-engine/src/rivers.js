/* ============================================================
   A RIVER BETWEEN TWO SCENES

   Craig, of the wind sketch once its paint was drawn as strokes: "this is getting much, much closer. Is there any way
   to do something like a river almost? I would love just to see how ... the wind can kind of gust and branch, and that
   can branch." "If we have, let's say, a set of general areas where we want dots to go, then we figure out how to get
   them there through rivers and deltas." "From A to B, find your nearest river that flows into the nearest delta."

   So a river is made from where the paint is and where it is to go:
     the paint is gathered into a few AREAS, and each area into a few smaller ones; so is where it is to go;
     a STREAM runs somewhere between them;
     a RIVER runs from each area of paint down into the upper part of the stream, with smaller rivers into it;
     a DELTA runs out of the lower part of the stream into each area the paint is to go to, and parts again there.
   From A to B: onto the nearest river, down it into the stream, along the stream the way it flows, and out by the
   branch of the delta nearest B.

   BY CHANCE (Craig: "Better! But we need to randomize it" "on each transition"): everything about it comes from one
   number. Another number is another river.

   HOW MANY STREAMS it has, and WHAT COURSE each takes, it is told (RIVER_NUMBERS, below). The kinds of river the
   book's page turns go by are each only such a telling: river-kinds.js.
   ============================================================ */
import { sourceOf, ownBitsOf } from './chance.js';
import { toldOver } from './told.js';
import { PAGE, TAU } from './page.js';

// A LITTLE PAST THE PAGE'S EDGES: how far from the page's middle a stream that wanders may go
// before it turns back.
const BEYOND = 0.1,
  PAST = { wide: PAGE.wide / 2 + BEYOND, high: PAGE.high / 2 + BEYOND };
// WHAT A RIVER IS TOLD, and what each is when it is not said.
const RIVER_NUMBERS = {
  streams: 1, // how many streams there are
  // what course a stream takes: 'across', 'wander', 'wind', 'swirl', 'loop'; or 'any': each stream
  // its own, by chance
  course: 'across',
  // into about how many areas a stream's paint is gathered, and where it is to go: two fewer or two
  // more, by chance
  areas: 5,
  parts: 3, // and each of those into about how many smaller ones: one fewer or one more, by chance
  bends: 0.2, // how far a stream and its branches may bend, as a share of how long they are
  // 'across': how far a stream may lie off the straight way from the paint to where it goes, to
  // either side (1 is nearly two thirds of a right angle)
  turns: 1,
  aside: 0.3 // 'across': how far to one side of the middle a stream may run
};
// ---------------------------------------------------------------
// A LINE through some points, smoothly: kept as many short steps, with how far along each is.
const smooth = points => {
  const xs = [],
    ys = [],
    far = [0],
    P = n => points[Math.max(0, Math.min(points.length - 1, n))];
  for (let n = 0; n < points.length - 1; n++)
    for (let m = 0; m < 10; m++) {
      const t = m / 10,
        t2 = t * t,
        t3 = t2 * t,
        a = P(n - 1),
        b = P(n),
        c = P(n + 1),
        d = P(n + 2);
      for (const [axis, into] of [
        [0, xs],
        [1, ys]
      ])
        into.push(
          0.5 *
            (2 * b[axis] +
              (c[axis] - a[axis]) * t +
              (2 * a[axis] - 5 * b[axis] + 4 * c[axis] - d[axis]) * t2 +
              (3 * b[axis] - a[axis] - 3 * c[axis] + d[axis]) * t3)
        );
    }
  xs.push(points[points.length - 1][0]);
  ys.push(points[points.length - 1][1]);
  for (let n = 1; n < xs.length; n++)
    far.push(far[n - 1] + Math.hypot(xs[n] - xs[n - 1], ys[n] - ys[n - 1]));
  return { xs, ys, far, long: far[far.length - 1] };
};
// The point so far along a line.
const pointOn = (b, along) => {
  const { xs, ys, far } = b,
    a = Math.max(0, Math.min(b.long, along));
  let lo = 0,
    hi = far.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (far[mid] <= a) lo = mid;
    else hi = mid;
  }
  const t = far[hi] > far[lo] ? (a - far[lo]) / (far[hi] - far[lo]) : 0;
  return [xs[lo] + (xs[hi] - xs[lo]) * t, ys[lo] + (ys[hi] - ys[lo]) * t];
};
// The point of a line nearest a place: across, down, how far along the line it is, and how far from
// the place (squared). (Into one answer, used again at each asking: whoever asks takes what it
// wants from it at once.)
const NEAR = [0, 0, 0, 0];
const nearestOn = (b, x, y) => {
  const { xs, ys, far } = b;
  let least = Infinity;
  for (let n = 0; n < xs.length - 1; n++) {
    const dx = xs[n + 1] - xs[n],
      dy = ys[n + 1] - ys[n],
      long = dx * dx + dy * dy,
      t = long > 0 ? Math.max(0, Math.min(1, ((x - xs[n]) * dx + (y - ys[n]) * dy) / long)) : 0,
      px = xs[n] + dx * t,
      py = ys[n] + dy * t,
      d = (x - px) * (x - px) + (y - py) * (y - py);
    if (d < least) {
      least = d;
      NEAR[0] = px;
      NEAR[1] = py;
      NEAR[2] = far[n] + (far[n + 1] - far[n]) * t;
      NEAR[3] = d;
    }
  }
  return NEAR;
};

// GATHERED INTO AREAS: some dots, into so many groups, each about a middle. (The usual way: each
// dot to the nearest middle, each middle to the middle of its dots, a few times over.) "at": where
// the dot of a row is.
const gathered = (at, rows, many) => {
  many = Math.max(1, Math.min(many, rows.length));
  const mids = Array.from({ length: many }, (_, k) =>
      at(rows[Math.floor(((k + 0.5) * rows.length) / many)]).slice()
    ),
    of = new Int32Array(rows.length);
  for (let turn = 0; turn < 8; turn++) {
    const sum = mids.map(() => [0, 0, 0]);
    rows.forEach((i, r) => {
      const p = at(i);
      let best = 0,
        least = Infinity;
      mids.forEach((m, k) => {
        const d = (p[0] - m[0]) ** 2 + (p[1] - m[1]) ** 2;
        if (d < least) {
          least = d;
          best = k;
        }
      });
      of[r] = best;
      sum[best][0] += p[0];
      sum[best][1] += p[1];
      sum[best][2]++;
    });
    sum.forEach((v, k) => {
      if (v[2]) mids[k] = [v[0] / v[2], v[1] / v[2]];
    });
  }
  return mids
    .map((mid, k) => ({ mid, rows: rows.filter((_, r) => of[r] === k) }))
    .filter(g => g.rows.length);
};
const middleOf = (at, rows) => {
  let x = 0,
    y = 0;
  for (const i of rows) {
    const p = at(i);
    x += p[0];
    y += p[1];
  }
  return [x / rows.length, y / rows.length];
};
// Some of a scene's dots, evenly: enough to say where its paint is.
const someOf = d => {
  const step = Math.max(1, Math.floor(d.n / 1200)),
    rows = [];
  for (let i = 0; i < d.n; i += step) rows.push(i);
  return rows;
};

// ---------------------------------------------------------------

// THE COURSES A STREAM MAY TAKE.
// Each gives the points its stream runs through. It is told:
//   ma, mid          the middle of the paint; and the middle between that and where it is to go
//   gap, toward      how far apart the paint and where it is to go are, and which way from the one
//                    to the other
//   share            how much of the page this stream has (less, when there are more streams; long
//                    or short by chance, when it is its own)
//   N                what the river was told
//   between(lo, hi), chance()    the river's chance
const COURSE = {
  // it goes round and round a place, closing in on it or opening out from it
  swirl({ mid, share, between, chance }) {
    const round = between(1.2, 2.1) * (chance() < 0.5 ? -1 : 1),
      wide = between(0.55, 0.85) * share + 0.1,
      tight = wide * between(0.15, 0.35),
      inward = chance() < 0.6,
      from = between(0, TAU),
      about = [mid[0] + between(-0.25, 0.25) * share, mid[1] + between(-0.2, 0.2) * share],
      steps = Math.ceil(Math.abs(round) * 10),
      course = [];
    for (let k = 0; k <= steps; k++) {
      const t = k / steps,
        r = inward ? wide + (tight - wide) * t : tight + (wide - tight) * t,
        a = from + round * TAU * t;
      course.push([about[0] + Math.cos(a) * r, about[1] + Math.sin(a) * r * 0.8]);
    }
    return course;
  },
  // it goes across, and on its way makes one whole turn, and goes on
  loop({ mid, gap, toward, share, N, between, chance }) {
    const lies = toward + between(-N.turns, N.turns),
      c = Math.cos(lies),
      s = Math.sin(lies),
      long = Math.max(1.0, gap + 0.3) * between(0.9, 1.3) * share,
      r = between(0.12, 0.22) * share + 0.04,
      side = chance() < 0.5 ? -1 : 1,
      at = between(-0.15, 0.15) * long,
      put = (along, off) => [mid[0] + c * along - s * off, mid[1] + s * along + c * off],
      course = [put(-long / 2, 0), put(-long / 4 + at / 2, between(-0.06, 0.06))];
    for (let k = 0; k <= 8; k++) {
      const a = -Math.PI / 2 + (TAU * k) / 8;
      course.push(put(at + Math.cos(a) * r, side * (r + Math.sin(a) * r)));
    }
    course.push(put(long / 4 + at / 2, between(-0.06, 0.06)), put(long / 2, 0));
    return course;
  },
  // it sets out toward where the paint goes, and turns by chance at every step; kept on the page
  wander({ ma, gap, toward, share, between }) {
    const long = Math.max(1.2, gap + 0.6) * between(1, 1.5) * share,
      steps = 6;
    let heading = toward + between(-1, 1),
      x = ma[0] - Math.cos(heading) * long * 0.2 + between(-0.3, 0.3) * share,
      y = ma[1] - Math.sin(heading) * long * 0.2 + between(-0.3, 0.3) * share;
    const course = [[x, y]];
    for (let k = 0; k < steps; k++) {
      heading += between(-0.9, 0.9);
      // (a little past the page's edge, it turns back toward the middle)
      if (Math.abs(x) > PAST.wide || Math.abs(y) > PAST.high)
        heading = Math.atan2(-y, -x) + between(-0.5, 0.5);
      x += (Math.cos(heading) * long) / steps;
      y += (Math.sin(heading) * long) / steps;
      course.push([x, y]);
    }
    return course;
  },
  // a long line that swings from side to side, lying any way
  wind({ mid, gap, toward, share, between }) {
    const lies = gap > 0.3 ? toward + between(-0.8, 0.8) : between(0, TAU),
      c = Math.cos(lies),
      s = Math.sin(lies),
      half = 1.3 * share + 0.25,
      swing = between(0.25, 0.5) * share,
      waves = between(1, 2),
      from = between(0, TAU),
      course = [];
    for (let k = 0; k <= 8; k++) {
      const t = -half + (2 * half * k) / 8,
        off = swing * Math.sin((waves * Math.PI * t) / half + from);
      course.push([mid[0] + c * t - s * off, mid[1] + s * t + c * off]);
    }
    return course;
  },
  // from the side the paint is on toward the side it is going to, turned a little by chance, and a
  // little to one side
  across({ mid, gap, toward, share, N, between }) {
    const lies = toward + between(-N.turns, N.turns),
      dir = [Math.cos(lies), Math.sin(lies)],
      long = Math.max(1.0, gap + 0.3) * between(0.85, 1.35) * share,
      off = between(-N.aside, N.aside) * share,
      m = [mid[0] - dir[1] * off, mid[1] + dir[0] * off],
      from = [m[0] - (dir[0] * long) / 2, m[1] - (dir[1] * long) / 2];
    return Array.from({ length: 5 }, (_, k) => {
      const bend = k === 0 || k === 4 ? 0 : between(-N.bends, N.bends) * long;
      return [
        from[0] + (dir[0] * long * k) / 4 - dir[1] * bend,
        from[1] + (dir[1] * long * k) / 4 + dir[0] * bend
      ];
    });
  }
};
// (in this order: a stream that takes a course of its own takes one of these, by chance)
const COURSES = ['across', 'wander', 'wind', 'swirl', 'loop'];
// Rivers join a stream in its upper part, and the delta leaves it in its lower: so a stream only
// ever flows one way.
const UP = 0.46,
  DOWN = 0.54;

// ---------------------------------------------------------------

// THE RIVER BETWEEN TWO SCENES.
// "A": where the paint is; "B": where it is to go (each as where its dots are: { n, x, y }). "seed": which
// chance it is. "told": any of RIVER_NUMBERS.
// A RIVER NEEDS PAINT TO GATHER: with fewer dots than LEAST at either end there is none (it gives
// nothing, and every way is straight).
const LEAST = 12;
function riverBetween(A, B, seed = 1, told = {}) {
  if (A.n < LEAST || B.n < LEAST) return null;
  const N = toldOver(RIVER_NUMBERS, told, 'A river between two scenes');
  if (N.course !== 'any' && !COURSES.includes(N.course))
    throw new Error(
      "A stream's course is one of " + COURSES.join(', ') + ', or "any", not ' + N.course
    );
  const chance = sourceOf(ownBitsOf(seed)),
    between = (lo, hi) => lo + (hi - lo) * chance();
  const atA = i => [A.x[i], A.y[i]],
    atB = i => [B.x[i], B.y[i]];

  // ITS BRANCHES: every stream, river and delta, each a line.
  //   side     a stream ('trunk'), or what flows into one ('up'), or out of one ('down')
  //   level    0 a stream, 1 what joins it, 2 what joins that
  //   parent, joins    which branch it is a branch of, and how far along that one
  //   system   which stream it belongs to
  //   course   of a stream: which course it took
  const branches = [],
    add = (points, side, level, parent, joins, system, course) => {
      const line = smooth(points);
      branches.push({
        ...line,
        side,
        level,
        parent,
        joins,
        system,
        course,
        // (its points again, in pairs: for whoever draws it)
        points: line.xs.map((x, n) => [x, line.ys[n]])
      });
      return branches.length - 1;
    };
  // A branch from a place on another to a middle, bending a little by chance on its way.
  const reach = (parent, joins, to, side, level, system) => {
    const start = pointOn(branches[parent], joins),
      dx = to[0] - start[0],
      dy = to[1] - start[1],
      off = between(-N.bends, N.bends);
    return add(
      [start, [start[0] + dx / 2 - dy * off, start[1] + dy / 2 + dx * off], to],
      side,
      level,
      parent,
      joins,
      system
    );
  };

  // ONE STREAM, with its rivers and its delta: for some of the paint and some of the places.
  function streamFor(rowsA, rowsB, number) {
    const ma = middleOf(atA, rowsA),
      mb = middleOf(atB, rowsB),
      gap = Math.hypot(mb[0] - ma[0], mb[1] - ma[1]),
      toward = gap > 0.3 ? Math.atan2(mb[1] - ma[1], mb[0] - ma[0]) : between(0, TAU),
      mid = [(ma[0] + mb[0]) / 2, (ma[1] + mb[1]) / 2];
    // ITS COURSE. ("any": its own, by chance; and long or short by chance. One may take a long way
    // and one a short.)
    const own = N.course === 'any',
      takes = own ? COURSES[Math.floor(chance() * COURSES.length)] : N.course,
      share = Math.sqrt(1 / Math.max(1, N.streams)) * (own ? between(0.45, 1.9) : 1);
    const stream = add(
        COURSE[takes]({ ma, mid, gap, toward, share, N, between, chance }),
        'trunk',
        0,
        -1,
        0,
        number,
        takes
      ),
      trunk = branches[stream];
    const areas = Math.max(2, Math.round(N.areas + between(-2.4, 2.4))),
      parts = () => Math.max(1, Math.round(N.parts + between(-1.4, 1.4)));
    // ITS RIVERS, to where the paint is; and ITS DELTA, to where the paint is to go.
    for (const [at, rows, which] of [
      [atA, rowsA, 'up'],
      [atB, rowsB, 'down']
    ])
      for (const area of gathered(at, rows, areas)) {
        const along = nearestOn(trunk, area.mid[0], area.mid[1])[2],
          lead = between(0.02, 0.24) * trunk.long,
          joins =
            which === 'up'
              ? Math.max(0.03 * trunk.long, Math.min(UP * trunk.long, along + lead))
              : Math.max(DOWN * trunk.long, Math.min(0.97 * trunk.long, along - lead)),
          mine = reach(stream, joins, area.mid, which, 1, number);
        // (and smaller ones into each, where there is paint enough to part)
        if (area.rows.length >= 24)
          for (const part of gathered(at, area.rows, parts())) {
            if (Math.hypot(part.mid[0] - area.mid[0], part.mid[1] - area.mid[1]) < 0.03) continue;
            const b = branches[mine],
              near = nearestOn(b, part.mid[0], part.mid[1])[2];
            reach(
              mine,
              Math.max(0.2 * b.long, Math.min(0.92 * b.long, near - between(0.05, 0.3) * b.long)),
              part.mid,
              which,
              2,
              number
            );
          }
      }
  }

  // HOW MANY STREAMS. More than one, and the page is shared out among them: the paint and the
  // places together are gathered into that many parts of the page, and each part has a stream of
  // its own.
  {
    const rowsA = someOf(A),
      rowsB = someOf(B);
    let shares = [{ a: rowsA, b: rowsB }];
    if (N.streams > 1) {
      const both = [...rowsA.map(i => atA(i)), ...rowsB.map(i => atB(i))],
        parted = gathered(
          k => both[k],
          both.map((_, k) => k),
          N.streams
        )
          .map(g => ({
            a: g.rows.filter(k => k < rowsA.length).map(k => rowsA[k]),
            b: g.rows.filter(k => k >= rowsA.length).map(k => rowsB[k - rowsA.length])
          }))
          .filter(g => g.a.length >= 6 && g.b.length >= 6);
      if (parted.length) shares = parted;
    }
    shares.forEach((g, number) => streamFor(g.a, g.b, number));
  }

  // CLAIMING: paint is claimed by the nearest river (or the upper part of a stream); a place it is
  // to go to, by the nearest branch of a delta (or the lower part of a stream).
  function claimed(x, y, which) {
    let best = -1,
      bx = 0,
      by = 0,
      bf = 0,
      least = Infinity;
    for (let n = 0; n < branches.length; n++) {
      const b = branches[n];
      if (b.side !== which && b.side !== 'trunk') continue;
      let p = nearestOn(b, x, y),
        px = p[0],
        py = p[1],
        pf = p[2],
        d = p[3];
      if (b.side === 'trunk') {
        const kept = which === 'up' ? Math.min(pf, UP * b.long) : Math.max(pf, DOWN * b.long);
        if (kept !== pf) {
          const q = pointOn(b, kept);
          px = q[0];
          py = q[1];
          pf = kept;
          d = (x - px) * (x - px) + (y - py) * (y - py);
        }
      }
      if (d < least) {
        least = d;
        best = n;
        bx = px;
        by = py;
        bf = pf;
      }
    }
    return { branch: best, x: bx, y: by, far: bf };
  }

  // THE WAY THROUGH: down the branches, each to the one it is a branch of, until the two ways
  // meet; and out again. (There is no way from one stream to another: paint goes by the stream
  // that claims it.)

  // (along one branch, from so far along it to so far, into "out")
  function walk(b, from, to, out) {
    const { far } = b,
      put = p => {
        const last = out[out.length - 1];
        if (!last || Math.abs(last[0] - p[0]) > 1e-9 || Math.abs(last[1] - p[1]) > 1e-9)
          out.push([p[0], p[1]]);
      };
    put(pointOn(b, from));
    if (to >= from) {
      for (let n = 0; n < far.length; n++)
        if (far[n] > from && far[n] < to) put([b.xs[n], b.ys[n]]);
    } else
      for (let n = far.length - 1; n >= 0; n--)
        if (far[n] < from && far[n] > to) put([b.xs[n], b.ys[n]]);
    put(pointOn(b, to));
  }
  function route(ax, ay, bx, by) {
    const a = claimed(ax, ay, 'up'),
      b = claimed(bx, by, 'down');
    if (branches[a.branch].system !== branches[b.branch].system)
      return [
        [a.x, a.y],
        [b.x, b.y]
      ];
    const up = c => {
        const chain = [];
        for (let n = c.branch; n >= 0; n = branches[n].parent) chain.push(n);
        return chain;
      },
      downA = up(a),
      downB = up(b),
      ka = downA.findIndex(n => downB.includes(n)),
      kb = downB.indexOf(downA[ka]),
      out = [];
    let far = a.far;
    for (let k = 0; k < ka; k++) {
      walk(branches[downA[k]], far, 0, out);
      far = branches[downA[k]].joins;
    }
    walk(branches[downA[ka]], far, kb === 0 ? b.far : branches[downB[kb - 1]].joins, out);
    for (let k = kb - 1; k >= 0; k--)
      walk(branches[downB[k]], 0, k === 0 ? b.far : branches[downB[k - 1]].joins, out);
    return out;
  }

  return {
    branches,
    route,
    claimed,
    // The place on a branch nearest a point; and how far along the branch that is.
    nearest(branch, x, y) {
      const p = nearestOn(branches[branch], x, y);
      return [p[0], p[1]];
    },
    along: (branch, x, y) => nearestOn(branches[branch], x, y)[2],
    // Which river claims a place (for dots on one river setting out near each other in time).
    riverAt(x, y) {
      return claimed(x, y, 'up').branch;
    },
    // Which stream claims a place: paint, by its rivers ('up'); a place to be gone to, by its delta
    // ('down').
    streamAt(x, y, which) {
      return branches[claimed(x, y, which).branch].system;
    }
  };
}
export { riverBetween };
