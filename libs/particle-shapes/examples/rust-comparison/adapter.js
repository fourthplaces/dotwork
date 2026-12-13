/* ANY STROKE FRAME (src/motion/frames.js) INTO A RUST BRUSHWORK BOOK, so the engine as it is and a
   revised one can be given exactly the same JSON.

   poseRows(frame, reuse) is n rows of 13 numbers, in the frame's order:
     tailX tailY headX headY radius z r g b visible key long drift
   Places and `long` are in page units (2.4 x 1.8, origin at the centre, y down), radius is in pixels,
   r g b are 0 to 255, visible is 0 to 1. drift is 0 for a row frame.threadMask pins (a thread's core,
   which src/motion/drift.js leaves still), else 1.

   bookFor(frame, ground) is the book: one 960 x 720 painting, a dab at each stroke's head. The same
   rows go along whole as `painting.strokes`, which the engine as it is does not read. */
import { plainKey } from '../../src/chance.js';
import { checkStrokeFrame } from '../../src/motion/frames.js';

const ROW = 13;
const WIDTH = 960;
const HEIGHT = 720;
const PER_UNIT = 400; // pixels to a page unit
const RADIUS = 1.54; // pixels of radius to 1 of size
// what brushwork.rs draws a dot of `s` 1 at, in this book: width / 260, times 0.85 for brush 0
const DOT_RADIUS = (WIDTH / 260) * 0.85;

const clamp = (v, most) => Math.max(0, Math.min(most, v));

// a number that is still a number in the Float32 it is kept in
function number(value, name, row) {
  if (!Number.isFinite(value) || !Number.isFinite(Math.fround(value)))
    throw new Error('A compared stroke frame has no finite ' + name + ' in row ' + row);
  return value;
}

// Row i of the frame into `to` at `at`.
function readRow(frame, i, to, at) {
  const { places, path, now, keys } = frame;
  const tail = i * places * 2,
    head = tail + (places - 1) * 2;
  to[at] = number(path[tail], 'tail x', i);
  to[at + 1] = number(path[tail + 1], 'tail y', i);
  to[at + 2] = number(path[head], 'head x', i);
  to[at + 3] = number(path[head + 1], 'head y', i);
  to[at + 4] = number(RADIUS * number(now.size[i], 'size', i), 'radius', i);
  to[at + 5] = number(now.z[i], 'z', i);
  to[at + 6] = clamp(number(now.r[i], 'r', i), 255);
  to[at + 7] = clamp(number(now.g[i], 'g', i), 255);
  to[at + 8] = clamp(number(now.b[i], 'b', i), 255);
  to[at + 9] = clamp(number(now.here[i], 'here', i) * number(now.seen[i], 'seen', i), 1);
  to[at + 10] = number(keys ? keys[i] : plainKey(i), 'key', i);
  to[at + 11] = number(frame.long[i], 'long', i);
  // (as drift.js reads the mask: any truthy value pins, and a row past its end is not pinned)
  to[at + 12] = frame.threadMask?.[i] ? 0 : 1;
}

export function poseRows(frame, reuse) {
  checkStrokeFrame(frame, 'A compared stroke frame');
  const { n } = frame;
  // (every row is read before any is written: a refused frame leaves `reuse` as it was)
  const trial = new Float32Array(ROW);
  for (let i = 0; i < n; i++) readRow(frame, i, trial, 0);
  const out = reuse instanceof Float32Array && reuse.length === n * ROW ? reuse : new Float32Array(n * ROW);
  for (let i = 0; i < n; i++) readRow(frame, i, out, i * ROW);
  return out;
}

const hex = (r, g, b) =>
  '#' + [r, g, b].map(v => Math.round(v).toString(16).padStart(2, '0')).join('');

/* `rl` for a resting dab whose spine is `length` pixels long. brushwork_strokes.wgsl draws half of
   it as radius * (0.28 + e * 1.05), and brushwork.rs reads e as rl / 28, from 0 to 1: strokes much
   shorter or longer than their width stop at those ends. */
const elongation = (length, radius) =>
  28 * clamp((length / (2 * Math.max(1, radius)) - 0.28) / 1.05, 1);

export function bookFor(frame, ground) {
  if (
    ground?.length !== 3 ||
    !Array.from(ground).every(v => Number.isInteger(v) && v >= 0 && v <= 255)
  )
    throw new Error('A compared book needs ground as three whole numbers from 0 to 255');

  const rows = poseRows(frame),
    { n } = frame,
    x = new Array(n),
    y = new Array(n),
    c = new Array(n),
    s = new Array(n),
    o = new Array(n),
    a = new Array(n),
    rl = new Array(n),
    palette = [],
    colours = new Map();

  for (let i = 0; i < n; i++) {
    const [tailX, tailY, headX, headY, radius, , r, g, b, visible, , long] = rows.subarray(
      i * ROW,
      (i + 1) * ROW
    );
    x[i] = headX * PER_UNIT + WIDTH / 2;
    y[i] = headY * PER_UNIT + HEIGHT / 2;
    const colour = hex(r, g, b);
    if (!colours.has(colour)) {
      colours.set(colour, palette.length);
      palette.push(colour);
    }
    c[i] = colours.get(colour);
    s[i] = radius / DOT_RADIUS;
    o[i] = visible;
    const degrees = (Math.atan2(headY - tailY, headX - tailX) * 180) / Math.PI;
    a[i] = (degrees + 180) % 180;
    rl[i] = elongation(long * PER_UNIT, radius);
  }

  return {
    palette: { ground: hex(...ground) },
    paintings: {
      art: {
        width: WIDTH,
        height: HEIGHT,
        palette,
        x,
        y,
        c,
        s,
        o,
        a,
        rl,
        strokes: Array.from(rows)
      }
    },
    entities: { art: { brush: 0, forms: { main: { painting: 'art' } } } },
    scenes: [{ name: 'art', holds: { art: { as: 'main', at: [0, 0], size: 1, depth: 0 } } }]
  };
}
