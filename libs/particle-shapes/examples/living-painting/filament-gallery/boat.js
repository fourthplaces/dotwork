// The boat, for the Filament gallery: Finding Light's own 'boat' scene (boat-and-waves.book.json)
// run by the real engine, as one 12 s shot. makeBoat(data.book, { paintingNamed }) returns
// { frame(seconds, look, controls), ground, dotsGround, duration }; frame() answers what
// strokePainter paints (three places a stroke), and what makeFilament takes. No I/O, no DOM.
//
// The paintings are the caller's: paintingNamed(name) answers each one the scene names. The book's
// own `paintings` is only a list of files, and is not given to the engine.
//
// controls.skyTrail (seconds, 0..1, 0.5 if not said) is the brush of the sky's two upper swirls,
// and of nothing else.
//
// The shot is not a loop: the boat's swing and the running paint do not come round. Time is held at
// its two ends. The engine's clock starts a little in, so the paint is all there at the start.
// The arrays are reused from one call to the next.
import { bookOf, createStrokes } from '../../../src/index.js';
import { ownOf } from '../../../src/strokes.js';

const SCENE = 'boat', DURATION = 12, START = 1.5, RATE = 30, BUDGET = 30000, PLACES = 3;
const SKY_FORM = 'starry_sky_3', SKY_TRAIL = 0.5;
const GROUND = [8, 12, 20];

const fract = (v) => v - Math.floor(v);
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);

// The book cut down to the one scene: what it holds, placed and moving as the book says.
function sceneOnly(book) {
  const { paintings, ...said } = book;
  const scene = said.scenes.find((one) => one.name === SCENE);
  if (!scene) throw new Error('The book has no scene called ' + SCENE);
  const entities = {};
  for (const name of Object.keys(scene.holds)) entities[name] = said.entities[name];
  return { ...said, entities, scenes: [scene] };
}

// The same book, with a brush said on the sky's upper swirls. What is changed is copied.
function withSkyTrail(book, seconds) {
  const sky = book.entities.sky, form = sky?.forms?.[SKY_FORM];
  if (!form?.arrows) return book;
  const arrows = form.arrows.map((arrow) => (arrow.swirl?.at[1] < 0 ? { ...arrow, brush: seconds } : arrow));
  const forms = { ...sky.forms, [SKY_FORM]: { ...form, arrows } };
  return { ...book, entities: { ...book.entities, sky: { ...sky, forms } } };
}

export function makeBoat(book, { paintingNamed, budget = BUDGET } = {}) {
  if (typeof paintingNamed !== 'function') throw new Error('The boat must be given its paintings: paintingNamed');
  const said = sceneOnly(book);

  // the engine's own picture, for one length of sky trail
  function made(skyTrail) {
    const compiled = bookOf({ book: withSkyTrail(said, skyTrail), paintingNamed }, { rate: RATE, budget });
    const picture = compiled.picture(0);
    return {
      skyTrail,
      compiled,
      picture,
      keyOf: ownOf(picture),
      // 16 ticks: three places. 32 ticks: five.
      strokes: createStrokes({ tail: skyTrail <= 0.5 ? 16 : 32 }),
    };
  }

  let held = made(SKY_TRAIL);
  const rows = held.picture.n;
  const idOf = (name) => held.compiled.entityId(name);
  const BOAT_ID = idOf('boat'), SKY_ID = idOf('sky'), CLOUDS_ID = idOf('clouds');

  const now = {};
  for (const k of ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here']) now[k] = new Float32Array(rows);
  const path = new Float32Array(rows * PLACES * 2);
  const long = new Float32Array(rows), keys = new Float32Array(rows);
  const out = { n: 0, now, places: PLACES, path, long, keys };

  function frame(seconds, look = 'Oil', controls = {}) {
    const t = Number.isFinite(seconds) ? clamp(seconds, 0, DURATION) : 0;
    const tick = (START + t) * RATE;
    const dots = look === 'Dots';
    const asked = Number(controls.stroke ?? 1);
    const stroke = Number.isFinite(asked) ? clamp(asked, 0, 1.6) : 1;
    const travels = !dots && stroke > 0;
    const trail = Number(controls.skyTrail ?? SKY_TRAIL);
    const skyTrail = Number.isFinite(trail) ? clamp(trail, 0, 1) : SKY_TRAIL;
    if (skyTrail !== held.skyTrail) held = made(skyTrail);
    const { picture, keyOf, strokes } = held;
    // The engine's own strokes: the way each dot really came.
    const way = travels ? strokes.at(picture, tick) : null;
    const d = way ? way.now : picture.at(tick);
    // of the places along each way: the first, the middle and the last
    const last = way ? way.places - 1 : 0, mid = last / 2;

    let n = 0;
    for (let i = 0; i < rows; i++) {
      if (d.id[i] < 0) continue;
      const x = d.x[i], y = d.y[i], key = keyOf[i];
      if (!Number.isFinite(x + y)) continue;
      const what = picture.entity[i];
      const p = n * PLACES * 2;
      if (way) {
        const from = way.path, q = i * way.places * 2;
        path[p] = from[q]; path[p + 1] = from[q + 1];
        path[p + 2] = from[q + mid * 2]; path[p + 3] = from[q + mid * 2 + 1];
        path[p + 4] = from[q + last * 2]; path[p + 5] = from[q + last * 2 + 1];
        long[n] =
          way.places === PLACES
            ? way.long[i]
            : Math.hypot(path[p + 2] - path[p], path[p + 3] - path[p + 1]) +
              Math.hypot(path[p + 4] - path[p + 2], path[p + 5] - path[p + 3]);
      } else {
        for (let j = 0; j < PLACES * 2; j += 2) {
          path[p + j] = x;
          path[p + j + 1] = y;
        }
        long[n] = 0;
      }
      keys[n] = key;
      now.x[n] = x; now.y[n] = y; now.z[n] = d.z[i];
      now.r[n] = d.r[i]; now.g[n] = d.g[i]; now.b[n] = d.b[i];
      const wide = what === BOAT_ID ? 1.2 : what === SKY_ID ? 1.3 : what === CLOUDS_ID ? 1.45 : 1.35;
      now.size[n] = clamp(d.size[i] * wide * (0.75 + 0.55 * fract(key * 211.9)) * (dots ? 0.55 : 1), 0.2, 8);
      now.seen[n] = d.seen[i];
      now.here[n] = d.here[i];
      n++;
    }
    out.n = n;
    return out;
  }

  return { frame, ground: GROUND, dotsGround: GROUND, duration: DURATION };
}
