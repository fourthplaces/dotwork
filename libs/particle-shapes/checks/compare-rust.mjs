/* THE RUST BRUSHWORK ENGINE, BEFORE AND AFTER A REVISION, run in Node with no packages.

     node libs/particle-shapes/checks/compare-rust.mjs [--git-30f00d1] BEFORE_DIR AFTER_DIR
       [inline-book.json ...]

   By default BEFORE must read a painting's per-dot `s` (scale) and `o` (opacity) as AFTER does.
   --git-30f00d1 (first argument) is for BEFORE built from Git 30f00d1, which reads neither: the
   synthetic books of 1 are then given to both engines without `s` and `o`, and the difference is
   measured by itself on a one-mark book. Book files are given as they are in both modes.

   Each DIR is what `wasm-pack build --target web --out-name brushwork` wrote (brushwork.js and
   brushwork_bg.wasm): BEFORE from the engine as it was, AFTER from the revised one with its
   `stroke-motion` feature on. Each book is a JSON file without `painting.strokes`.

   1. Books without `strokes` must give the same instance bytes and params from both, bit for bit.
   2. AFTER's authored strokes must have their tail (p0) and head (p1) where the JS stroke finish
      puts them, to within 0.005 px, also with new controls and a new pose, and with some rows
      pinned by a thread mask. */
import { readFile } from 'node:fs/promises';
import { basename, join, resolve } from 'node:path';

import { bookFor, poseRows } from '../examples/rust-comparison/adapter.js';
import { createStrokeFinish } from '../src/index.js';

const USAGE =
  'usage: node compare-rust.mjs [--git-30f00d1] BEFORE_DIR AFTER_DIR [inline-book.json ...]';
const ARGS = process.argv.slice(2);
const OLD_BASE = ARGS[0] === '--git-30f00d1';
if (OLD_BASE) ARGS.shift();
let STRIDE = 48;
const DT = 1 / 60;
// bookFor's painting is 960 x 720: on a page of that size a page unit is 400 px, from the centre
const WIDTH = 960;
const HEIGHT = 720;
const PER_UNIT = 400;
const RADIUS = 1.54; // pixels of radius to 1 of size
const TOLERANCE = 0.005; // px
const MOVES = 0.1; // px: less than this is not motion
const ROWS = 48;
const GROUND = [14, 18, 28];
const EXPORTS = ['setStrokeControls', 'setStrokePose'];

const failures = [];
const check = (ok, message) => {
  if (!ok) failures.push(message);
  return ok;
};

// (a section that throws is a failure, and the others are still measured)
function section(name, run) {
  try {
    run();
  } catch (error) {
    failures.push(name + ': ' + (error?.stack || error));
  }
}

async function load(directory, tag) {
  const root = resolve(directory);
  const [source, wasm] = await Promise.all([
    readFile(join(root, 'brushwork.js'), 'utf8'),
    readFile(join(root, 'brushwork_bg.wasm'))
  ]);
  // The tag keeps the two URLs, and so the two module instances, apart even for identical sources.
  const code = Buffer.from(source + '\n// ' + tag + '\n').toString('base64');
  const module = await import('data:text/javascript;base64,' + code);
  await module.default({ module_or_path: wasm });
  return module.WasmBrushworkEngine;
}

/* ---- synthetic pictures ---- */

// A grid of bent strokes about the middle of the page: thin to heavy, short to long, some with no
// `long` of their own, some pinned by the thread mask. `pose` 1 is the same rows moved, turned,
// resized, in part re-keyed and with other rows pinned.
function frameOf(places, pose = 0) {
  const n = ROWS;
  const path = new Float32Array(n * places * 2);
  const long = new Float32Array(n);
  const keys = new Float32Array(n);
  const threadMask = Uint8Array.from({ length: n }, (_, i) => (i % 7 === (pose ? 5 : 3) ? 1 : 0));
  const now = {};
  for (const name of ['seen', 'here', 'size', 'z', 'r', 'g', 'b']) now[name] = new Float32Array(n);

  for (let i = 0; i < n; i++) {
    const x = -0.84 + (i % 8) * 0.24 + pose * 0.07 * Math.sin(i + 1);
    const y = -0.5 + Math.floor(i / 8) * 0.2 + pose * 0.05 * Math.cos(i + 1);
    const angle = i * 0.7 + pose * 1.1;
    const length = (0.02 + (i % 6) * 0.035) * (1 + pose * 0.2);
    const dx = Math.cos(angle) * length;
    const dy = Math.sin(angle) * length;
    for (let p = 0; p < places; p++) {
      const u = p / (places - 1);
      const bend = Math.sin(u * Math.PI) * 0.15;
      path[(i * places + p) * 2] = x + dx * (u - 0.5) - dy * bend;
      path[(i * places + p) * 2 + 1] = y + dy * (u - 0.5) + dx * bend;
    }
    long[i] = i % 4 === 0 ? 0 : length * 1.1;
    keys[i] = i + 0.25 + (pose && i % 3 === 0 ? 1000.5 : 0);
    now.seen[i] = 1;
    now.here[i] = 1;
    now.size[i] = [0.5, 1.2, 2, 3, 4.5][i % 5] * (1 + pose * 0.15);
    now.z[i] = ((i % 5) - 2) * 0.01;
    now.r[i] = 60 + ((i * 37) % 190);
    now.g[i] = 60 + ((i * 53) % 190);
    now.b[i] = 60 + ((i * 71) % 190);
  }
  return { n, places, path, long, keys, now, threadMask };
}

function legacyBookOf(frame) {
  const book = bookFor(frame, GROUND);
  delete book.paintings.art.strokes;
  if (OLD_BASE) {
    delete book.paintings.art.s;
    delete book.paintings.art.o;
  }
  return book;
}

// Two paintings and two scenes, so that scene changes and the storyboard have somewhere to go.
function twoSceneBook() {
  const book = legacyBookOf(frameOf(3));
  book.paintings.other = legacyBookOf(frameOf(5, 1)).paintings.art;
  book.entities.other = { brush: 0.4, forms: { main: { painting: 'other' } } };
  book.scenes.push({
    name: 'other',
    ground: '#203040',
    holds: { other: { as: 'main', at: [0.05, 0], size: 0.9, depth: 0.1 } }
  });
  return book;
}

/* ---- 1. books without strokes: the same bytes ---- */

// The same calls, in the same order, are made of both engines.
function scriptOf(scenes) {
  const calls = [];
  let clock = 0;
  const add = (label, call = {}) =>
    calls.push({
      label,
      time: (clock += DT),
      width: WIDTH,
      height: HEIGHT,
      calm: false,
      ...call
    });

  for (const time of [0, DT, 0.5, 2.75, 17.9, 36, 100.5, 3.3]) add('t=' + time.toFixed(3), { time });
  add('640x480', { width: 640, height: 480 });
  add('390x844', { width: 390, height: 844 });
  for (const scene of [...scenes, scenes[0]])
    for (let i = 0; i < 20; i++) add('scene ' + scene + ' frame ' + i, { scene });
  for (const storyboard of [0, 0.2, 0.5, 0.8, 1, 0.35, 0])
    add('storyboard ' + storyboard, { storyboard });
  for (let i = 0; i < 4; i++) add('calm ' + i, { calm: true, storyboard: 0 });
  // wind: a hover across the middle, a drag, then the pointer lifted and its wake dying away
  for (let i = 0; i < 12; i++)
    add('wind hover ' + i, { storyboard: 0, pointer: [0.4 + i * 0.015, 0.5, true, false] });
  for (let i = 0; i < 12; i++)
    add('wind drag ' + i, { storyboard: 0, pointer: [0.58 - i * 0.02, 0.45 + i * 0.01, true, true] });
  for (let i = 0; i < 24; i++)
    add('wind release ' + i, { storyboard: 0, pointer: [0.34, 0.56, false, false] });
  return calls;
}

function apply(engine, call) {
  if (call.pointer) engine.setPointer(...call.pointer);
  const count = engine.step(
    call.time,
    DT,
    call.width,
    call.height,
    call.scene,
    call.storyboard,
    call.calm
  );
  const params = engine.paramsF32();
  return {
    count,
    bytes: Buffer.from(engine.instanceBytes()),
    params: Buffer.from(params.buffer, params.byteOffset, params.byteLength)
  };
}

const firstDifference = (a, b) => {
  const length = Math.min(a.length, b.length);
  for (let i = 0; i < length; i++) if (a[i] !== b[i]) return i;
  return length;
};

function compareLegacy(Before, After, name, json, everyStepDraws) {
  const before = new Before(json, 1_000_000);
  const after = new After(json, 1_000_000);
  const scenesJson = before.sceneNamesJson();
  check(after.sceneNamesJson() === scenesJson, name + ': scene names differ');
  check(after.totalDots() === before.totalDots(), name + ': total dots differ');

  const calls = scriptOf(JSON.parse(scenesJson));
  let instances = 0;
  let different = 0;
  let empty = 0;
  for (const call of calls) {
    const a = apply(before, call);
    const b = apply(after, call);
    instances += a.count;
    if (a.count === 0) empty++;
    const same = a.count === b.count && a.bytes.equals(b.bytes) && a.params.equals(b.params);
    if (same) continue;
    if (different++ === 0) {
      const at = firstDifference(a.bytes, b.bytes);
      failures.push(
        `${name}: first difference at "${call.label}": count ${a.count} / ${b.count}, ` +
          (a.bytes.equals(b.bytes)
            ? 'instance bytes equal'
            : `instance ${Math.floor(at / STRIDE)} byte ${at % STRIDE}`) +
          (a.params.equals(b.params) ? '' : ', params differ')
      );
    }
  }
  check(instances > 0, name + ': nothing was drawn');
  if (everyStepDraws) check(empty === 0, `${name}: ${empty} steps drew nothing`);
  console.log(
    `legacy ${name}: ${calls.length} steps, ${instances} instances, ${different} steps differ`
  );
  before.free();
  after.free();
}

// (the wind in the script must really have moved something, or comparing it says nothing)
function checkWind(Engine, json) {
  const still = new Engine(json, 4096);
  const blown = new Engine(json, 4096);
  const call = { time: 1, width: WIDTH, height: HEIGHT, storyboard: 0, calm: false };
  apply(still, call);
  apply(blown, { ...call, pointer: [0.5, 0.5, true, true] });
  check(
    !apply(still, call).bytes.equals(apply(blown, call).bytes),
    'wind: an active pointer moved nothing on the synthetic book'
  );
  still.free();
  blown.free();
}

/* ---- with --git-30f00d1: what that baseline does not read ---- */

// One dot saying `s` 0.5 and `o` 0.25. Git 30f00d1 draws it as if it said neither; AFTER draws it at
// half the radius and a quarter of the opacity (byte 27: 232 of 255 becomes 58). Nothing else differs.
function checkScaleAndOpacity(Before, After) {
  const name = 'known s and o difference';
  const painting = { width: WIDTH, height: HEIGHT, x: [WIDTH / 2], y: [HEIGHT / 2] };
  const bookWith = dot =>
    JSON.stringify({
      paintings: { art: { ...painting, ...dot } },
      entities: { art: { forms: { main: { painting: 'art' } } } },
      scenes: [{ name: 'art', holds: { art: {} } }]
    });
  const draw = (Engine, json) => {
    const engine = new Engine(json, 4096);
    const got = apply(engine, {
      time: 0,
      width: WIDTH,
      height: HEIGHT,
      calm: false
    });
    engine.free();
    check(got.count === 1, `${name}: ${got.count} instances, not 1`);
    return got;
  };
  const said = bookWith({ s: [0.5], o: [0.25] });
  const before = draw(Before, said);
  const after = draw(After, said);
  const plain = draw(After, bookWith({}));

  check(
    before.bytes.equals(plain.bytes) && before.params.equals(plain.params),
    name + ': BEFORE does not draw the dot as AFTER draws it without s and o'
  );
  const radius = [before.bytes.readFloatLE(16), after.bytes.readFloatLE(16)];
  const alpha = [before.bytes[27], after.bytes[27]];
  check(
    radius[0] > 0 && radius[1] === radius[0] / 2,
    `${name}: radius ${radius.join(' -> ')}, not halved`
  );
  check(
    alpha[0] === 232 && alpha[1] === 58,
    `${name}: alpha ${alpha.join(' -> ')}, not 232 -> 58`
  );
  const expected = Buffer.from(before.bytes);
  expected.writeFloatLE(radius[0] / 2, 16);
  expected[27] = 58;
  check(
    after.bytes.equals(expected) && after.params.equals(before.params),
    name + ': something besides radius and alpha differs'
  );
  console.log(`${name}: radius ${radius.join(' -> ')} px, alpha ${alpha.join(' -> ')}`);
}

/* ---- 2. authored strokes: where the JS finish puts them ---- */

function sample(engine, time) {
  const count = engine.step(time, DT, WIDTH, HEIGHT, undefined, undefined, false);
  const bytes = Buffer.from(engine.instanceBytes());
  return { count, bytes };
}

// Tail, head and radius of every instance, in px.
function marksOf({ bytes }) {
  const read = offset =>
    Array.from({ length: bytes.length / STRIDE }, (_, i) => bytes.readFloatLE(i * STRIDE + offset));
  return { tailX: read(0), tailY: read(4), headX: read(8), headY: read(12), radius: read(16) };
}

// The JS finish's places for the frame, in the same px.
function expectedOf(finish, frame, time, controls) {
  const { path, places, now } = finish(frame, time, controls);
  const span = places * 2;
  const at = (offset, centre) =>
    Array.from({ length: frame.n }, (_, i) => centre + path[i * span + offset] * PER_UNIT);
  return {
    tailX: at(0, WIDTH / 2),
    tailY: at(1, HEIGHT / 2),
    headX: at(span - 2, WIDTH / 2),
    headY: at(span - 1, HEIGHT / 2),
    radius: Array.from({ length: frame.n }, (_, i) => RADIUS * now.size[i])
  };
}

const apart = (a, b, end, i) =>
  Math.hypot(a[end + 'X'][i] - b[end + 'X'][i], a[end + 'Y'][i] - b[end + 'Y'][i]);

const farthest = (a, b) => Math.max(...a.headX.map((_, i) => apart(a, b, 'head', i)));

// Samples `engine` at each time against the finish; the largest errors are kept in `worst`.
function measure(engine, finish, frame, times, controls, worst, label) {
  const samples = [];
  for (const time of times) {
    const got = sample(engine, time);
    if (!check(got.count === frame.n, `${label} t=${time}: ${got.count} instances, not ${frame.n}`))
      continue;
    const marks = marksOf(got);
    const want = expectedOf(finish, frame, time, controls);
    for (let i = 0; i < frame.n; i++) {
      worst.tail = Math.max(worst.tail, apart(marks, want, 'tail', i));
      worst.head = Math.max(worst.head, apart(marks, want, 'head', i));
      worst.radius = Math.max(worst.radius, Math.abs(marks.radius[i] - want.radius[i]));
    }
    samples.push({ time, marks, bytes: got.bytes });
  }
  return samples;
}

const nothingYet = () => ({ tail: 0, head: 0, radius: 0 });

function report(label, worst, extra = '') {
  const px = value => value.toFixed(5) + ' px';
  console.log(
    `${label}: max error tail ${px(worst.tail)}, head ${px(worst.head)}, radius ${px(worst.radius)}${extra}`
  );
  // (NaN is not within the tolerance either)
  for (const [name, value] of Object.entries(worst))
    check(value <= TOLERANCE, `${label}: ${name} is off by ${px(value)} (most allowed ${TOLERANCE})`);
}

// (the mask must matter to the JS finish, or matching it says nothing)
function checkPins(finish, frame, label) {
  const rest = expectedOf(finish, frame, 3.3, { life: 0 });
  const held = expectedOf(finish, frame, 3.3, { life: 1 });
  const free = expectedOf(finish, { ...frame, threadMask: undefined }, 3.3, { life: 1 });
  const rows = Array.from({ length: frame.n }, (_, i) => i);
  const pinned = rows.filter(i => frame.threadMask[i]);
  check(pinned.length > 0 && pinned.length < frame.n, label + ': the mask pins no rows, or all');
  check(
    pinned.every(i => apart(held, rest, 'head', i) === 0),
    label + ': the JS finish moves a pinned row'
  );
  check(
    pinned.some(i => apart(free, rest, 'head', i) > MOVES),
    label + ': the pinned rows would not have moved anyway'
  );
}

function compareStrokes(After, places) {
  const name = `strokes ${places}-place`;
  const frame = frameOf(places);
  const engine = new After(JSON.stringify(bookFor(frame, GROUND)), 4096);
  const finish = createStrokeFinish({ seed: 17, gain: 0.8 });
  const rest = expectedOf(finish, frame, 0, { life: 0 });
  const forward = [0, 0.75, 3.3, 17.9, 36, 41.25];
  const seeks = [3.3, 100.5, -4.5, 0.75];
  checkPins(finish, frame, name);

  for (const life of [0, 1]) {
    const controls = { life, length: 1, size: 1 };
    const label = `${name}, life ${life}`;
    engine.setStrokeControls(life, 1, 1);
    const worst = nothingYet();
    const played = measure(engine, finish, frame, forward, controls, worst, label);
    const sought = measure(engine, finish, frame, seeks, controls, worst, label + ', seek');
    for (const again of sought) {
      const first = played.find(one => one.time === again.time);
      if (first)
        check(first.bytes.equals(again.bytes), `${label}: seeking back to t=${again.time} differs`);
    }
    let extra = '';
    if (life > 0 && check(played.length > 1, label + ': no samples to show motion')) {
      const fromPose = Math.max(...played.map(one => farthest(one.marks, rest)));
      const overTime = Math.max(...played.map(one => farthest(one.marks, played[0].marks)));
      extra = `; heads move up to ${fromPose.toFixed(3)} px from pose, ${overTime.toFixed(3)} px over time`;
      check(fromPose > MOVES && overTime > MOVES, `${label}: the motion is trivial`);
    }
    report(label, worst, extra);
  }

  // Controls, still and drifting at several strengths (life 0.5, 1, 2).
  for (const life of [0, 0.5, 1, 2])
    for (const [length, size] of [
      [1.5, 0.5],
      [0.5, 2],
      [1, 1]
    ]) {
      const label = `${name}, controls life ${life} length ${length} size ${size}`;
      engine.setStrokeControls(life, length, size);
      const worst = nothingYet();
      measure(engine, finish, frame, [0.75, 17.9], { life, length, size }, worst, label);
      report(label, worst);
    }

  const posed = frameOf(places, 1);
  const moved = farthest(expectedOf(finish, posed, 0, { life: 0 }), rest);
  check(moved > 1, name + ': the new pose is no different from the first');
  checkPins(finish, posed, name + ', new pose');
  engine.setStrokePose('art', poseRows(posed));
  for (const [life, length, size] of [
    [0, 1, 1],
    [1, 1, 1],
    [1, 1.5, 0.5],
    [1, 0.5, 2],
    [2, 1.5, 2]
  ]) {
    const label = `${name}, new pose life ${life} length ${length} size ${size}`;
    engine.setStrokeControls(life, length, size);
    const worst = nothingYet();
    measure(engine, finish, posed, [0.75, 17.9, 3.3], { life, length, size }, worst, label);
    report(label, worst);
  }
  engine.free();
}

/* ---- the run ---- */

const [beforeDirectory, afterDirectory, ...bookFiles] = ARGS;
if (!beforeDirectory || !afterDirectory) {
  console.error(USAGE);
  process.exit(2);
}

const Before = await load(beforeDirectory, 'before');
const After = await load(afterDirectory, 'after');
STRIDE = typeof After.instanceStrideBytes === 'function' ? After.instanceStrideBytes() : 48;

for (const method of EXPORTS) {
  check(!(method in Before.prototype), `BEFORE_DIR already exports ${method}`);
  check(typeof After.prototype[method] === 'function', `AFTER_DIR does not export ${method}`);
}

console.log(
  OLD_BASE
    ? 'mode --git-30f00d1: synthetic books go to both engines without s and o, which the baseline ' +
        'does not read; their difference is expected and checked apart. Book files are unchanged.'
    : 'mode strict: both engines get the same books, s and o included'
);

const synthetic = [
  ['synthetic 3-place', JSON.stringify(legacyBookOf(frameOf(3)))],
  ['synthetic 5-place', JSON.stringify(legacyBookOf(frameOf(5)))],
  ['synthetic two scenes', JSON.stringify(twoSceneBook())]
];
for (const [name, json] of synthetic)
  section(name, () => compareLegacy(Before, After, name, json, true));
section('wind', () => checkWind(After, synthetic[0][1]));
if (OLD_BASE) section('known s and o difference', () => checkScaleAndOpacity(Before, After));

for (const file of bookFiles) {
  const name = basename(file);
  try {
    // (both engines are given the file's text as it is)
    const json = await readFile(resolve(file), 'utf8');
    const paintings = Object.values(JSON.parse(json)?.paintings ?? {});
    if (paintings.some(painting => painting?.strokes != null))
      throw new Error('it has painting strokes: the same bytes are expected only without them');
    compareLegacy(Before, After, name, json, false);
  } catch (error) {
    failures.push(name + ': ' + (error?.message || error));
  }
}

for (const places of [3, 5])
  section(`strokes ${places}-place`, () => compareStrokes(After, places));

if (failures.length) {
  console.error(`\n${failures.length} failed:`);
  for (const failure of failures) console.error('  ' + failure);
  process.exitCode = 1;
} else console.log('\nall the same, within tolerance');
