// One work painted by two builds of the Rust Brushwork engine, side by side, with the web painter as an
// optional reference. Bundled by esbuild.
//
//   createComparison(beforeCanvas, afterCanvas, referenceCanvas, entry, initial?)
//     -> { draw(seconds, dt, options) -> { before, after, identical, limit }, dispose(),
//          count, beforeVersion, afterVersion, bookDigest() }
//
// The builds are served at /rust-before/ and /rust-after/. Both load the same book, made from the work's
// frame at time 0 under the atlas's default settings. draw is synchronous; `before` and `after` are the
// stroke counts each engine emitted, and `limit` is the most each was loaded to emit. options:
//   live       pose the revised engine's strokes from the work's frame at this moment (off: the time-0 pose)
//   life, length, size   stroke controls of the revised engine only
//   reference  also paint referenceCanvas with the web painter (ignored without a referenceCanvas)
//   control    load both engines with the book's strokes removed; `identical` then says whether their
//              instance bytes and params match bit for bit (null when control is off)
//   exportLimit  load both engines at the export limit (budget.js); the web painter stays at full density
// `initial` is the options of the first draw: its control and exportLimit avoid loading the engines twice.
// beforeVersion / afterVersion are the start of the SHA-256 of each build's brushwork_bg.wasm, or 'unknown'.
// bookDigest() resolves to the same for the book as made, before control removes its strokes.
//
// An entry of kind 'native' is not a work of the atlas but an original Rust book. Both engines load its
// JSON exactly as served and run its own motion; no JavaScript scene is built. It is always a parity
// check, so `identical` is never null and every option but exportLimit is ignored.
//
// Limitations
//   - One work, held in its first scene: no turns or wind between works.
//   - The Rust canvases are drawn by the Rust engine's own brush, not the work's authored look; only the
//     reference wears that. It is a visual guide, not a pixel target.
//   - `identical` compares what the engines hand over, not the pixels on screen.
//   - Live pose needs the work to keep its number of strokes; draw throws if it changes. It is not applied
//     while control is on, which compares the two builds on one book.
//   - Switching control or the limit loads both engines afresh, so their stroke history starts again.
//   - A failure is thrown to the caller; nothing falls back to another engine.
//   - Dispose a comparison before making another on the same canvases.
import { build, DEFAULTS, lookOf } from 'brushwork-catalog';
import { bookFor, poseRows } from './adapter.js';
import { instanceLimit } from './budget.js';
import { createBrushworkSurface } from './surface.js';
import * as PS from '@dotwork/particle-shapes';

const W = 960, H = 720;
const PAINTING = 'art';
const BEFORE = '/rust-before/', AFTER = '/rust-after/';
const NATIVE_BOOK = `${BEFORE}hillside.json`;
// (a reference paints over its last picture only when this moment follows on from it)
const FOLLOWS = 0.1;

const builds = new Map();

async function digestOf(bytes) {
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  return Array.from(hash.subarray(0, 6), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

async function versionOf(base) {
  try {
    const got = await fetch(`${base}brushwork_bg.wasm`);
    if (!got.ok) return 'unknown';
    return await digestOf(await got.arrayBuffer());
  } catch {
    return 'unknown';
  }
}

// Each build is initialised once, however many comparisons are made.
function loadBuild(base) {
  let made = builds.get(base);
  if (!made) {
    made = (async () => {
      // (the address is a variable, so that esbuild leaves the import to the browser)
      const url = `${base}brushwork.js`;
      const module = await import(url);
      await module.default();
      return { Engine: module.WasmBrushworkEngine, version: await versionOf(base) };
    })();
    builds.set(base, made);
    made.catch(() => builds.delete(base));
  }
  return made;
}

const withoutStrokes = (json) => {
  const book = JSON.parse(json);
  delete book.strokes;
  for (const painting of Object.values(book.paintings ?? {})) delete painting.strokes;
  return JSON.stringify(book);
};

// The book's text untouched (it is parsed here only to size the engines).
async function nativeBook() {
  const got = await fetch(NATIVE_BOOK);
  if (!got.ok) throw new Error(`The native book could not be loaded (HTTP ${got.status})`);
  const json = await got.text();
  const paintings = Object.values(JSON.parse(json).paintings ?? {});
  const count = paintings.reduce((sum, painting) => sum + (painting?.x?.length ?? 0), 0);
  if (!count) throw new Error('The native book has no painted strokes');
  return { json, count };
}

// A work's book, made from its frame at time 0, with what is needed to move it afterwards.
async function workBook(entry) {
  const scene = await build(entry);
  const settings = { ...DEFAULTS, hidden: [...DEFAULTS.hidden] };
  const first = scene.frame(0, settings);
  const ground = scene.ground && Array.from(scene.ground, Math.round);
  return {
    scene,
    settings,
    count: first.n,
    json: JSON.stringify(bookFor(first, ground)),
    // taken now: the scene reuses its frame's buffers
    initialRows: poseRows(first),
  };
}

const bytesOf = (array) => new Uint8Array(array.buffer, array.byteOffset, array.byteLength);

function sameBytes(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

// The web painter on its own canvas, off the page so that it stays 960x720, copied to the host canvas.
function referencePainter(canvas) {
  canvas.width = W;
  canvas.height = H;
  const view = canvas.getContext('2d');
  const sheet = Object.assign(document.createElement('canvas'), { width: W, height: H });
  const painter = PS.strokePainter(sheet);
  const finish = PS.createStrokeFinish();
  let worn = '', last = null;
  return {
    paint(scene, frame, seconds, dt, settings) {
      const look = lookOf(scene, settings), key = JSON.stringify(look);
      if (key !== worn) {
        painter.wear(look);
        worn = key;
      }
      const follows = dt > 0 && last !== null && seconds >= last && seconds - last <= FOLLOWS;
      if (!follows) painter.setTransparent(false);
      last = seconds;
      const at = seconds * scene.rate(settings);
      painter.setClock(scene.clock?.(at) ?? at);
      painter.paint(finish(frame, seconds * settings.speed, settings));
      view.drawImage(sheet, 0, 0, W, H);
    },
    rest() {
      last = null;
    },
    dispose() {
      painter.dispose();
      sheet.getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext();
    },
  };
}

export async function createComparison(beforeCanvas, afterCanvas, referenceCanvas, entry, initial = {}) {
  const [before, after] = await Promise.all([loadBuild(BEFORE), loadBuild(AFTER)]);
  for (const name of ['setStrokeControls', 'setStrokePose'])
    if (typeof after.Engine.prototype[name] !== 'function')
      throw new Error(`The revised Rust build has no ${name}`);

  const native = entry.kind === 'native';
  // (a native book has no scene, settings or pose rows)
  const { scene, settings, count, json, initialRows } = native ? await nativeBook() : await workBook(entry);

  let engines = null; // [before, after]
  const surfaces = [];
  let reference = null;
  let rows; // reused by poseRows from one live moment to the next
  let controlled = false, capacity = 0, posed = false, disposed = false;
  let digest = null;

  const freeEngines = () => {
    const held = engines;
    engines = null;
    posed = false;
    held?.forEach((engine) => engine.free());
  };

  const loadEngines = (control, limit) => {
    freeEngines(); // first, so that a huge book is not held twice
    const book = control && !native ? withoutStrokes(json) : json;
    const old = new before.Engine(book, limit);
    try {
      engines = [old, new after.Engine(book, limit)];
    } catch (error) {
      old.free();
      throw error;
    }
    controlled = control;
    capacity = limit;
  };

  const dispose = () => {
    if (disposed) return;
    disposed = true;
    for (const release of [freeEngines, ...surfaces.map((s) => () => s.dispose()), () => reference?.dispose()]) {
      try {
        release();
      } catch (error) {
        console.warn('Brushwork comparison did not release cleanly', error);
      }
    }
    surfaces.length = 0;
    reference = null;
  };

  try {
    loadEngines(native || Boolean(initial.control), instanceLimit(count, Boolean(initial.exportLimit)));
    for (const [canvas, base] of [[beforeCanvas, BEFORE], [afterCanvas, AFTER]]) {
      canvas.width = W;
      canvas.height = H;
      surfaces.push(await createBrushworkSurface(canvas, base));
    }
  } catch (error) {
    dispose();
    throw error;
  }

  const draw = (seconds, dt, options = {}) => {
    if (disposed) throw new Error('This Brushwork comparison has been disposed');
    const { live = false, life = 1, length = 1, size = 1 } = options;
    const control = native || Boolean(options.control);
    const referring = !native && Boolean(options.reference && referenceCanvas);
    const limit = instanceLimit(count, Boolean(options.exportLimit));
    if (!engines || control !== controlled || limit !== capacity) loadEngines(control, limit);

    const posing = Boolean(live) && !controlled;
    const frame = posing || referring ? scene.frame(seconds * scene.rate(settings), settings) : null;
    // checked before either engine steps, so that the two stay in step
    if (posing && frame.n !== count)
      throw new Error(`Live pose is unsupported for this work: its stroke count changed from ${count} to ${frame.n}`);

    const [old, revised] = engines;
    if (!native) revised.setStrokeControls(life, length, size);
    if (posing) {
      rows = poseRows(frame, rows);
      revised.setStrokePose(PAINTING, rows);
      posed = true;
    } else if (posed) {
      revised.setStrokePose(PAINTING, initialRows);
      posed = false;
    }

    const emitted = engines.map((engine) => engine.step(seconds, dt, W, H, undefined, undefined, false));
    const instances = engines.map((engine) => engine.instanceBytes());
    const params = engines.map((engine) => engine.paramsF32());
    surfaces.forEach((surface, i) => surface.paint(instances[i], params[i], seconds, dt));

    const identical = controlled
      ? sameBytes(instances[0], instances[1]) && sameBytes(bytesOf(params[0]), bytesOf(params[1]))
      : null;

    if (referring) {
      reference ??= referencePainter(referenceCanvas);
      reference.paint(scene, frame, seconds, dt, settings);
    } else reference?.rest();

    return { before: emitted[0], after: emitted[1], identical, limit: capacity };
  };

  // Hashed only when asked for: a large book takes a moment to encode.
  const bookDigest = () => (digest ??= Promise.resolve()
    .then(() => digestOf(new TextEncoder().encode(json)))
    .catch(() => 'unknown'));

  return { draw, dispose, count, beforeVersion: before.version, afterVersion: after.version, bookDigest };
}
