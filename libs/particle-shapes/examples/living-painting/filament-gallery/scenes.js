// The Filament gallery's nine wordless paintings behind one API. Each is an existing scene (Finding
// Light's boat, The Bend, the surf and directed-paint studies); this module only loads its art,
// dresses the painter, for the Filament look bends its strokes into threads (../bend/filament.js),
// and in every look sets each stroke and dot quivering where it is (vibration.js). The Bend and
// September Wheat are ambient: their world clock runs on without end.
//
// By default art comes from <script type="text/plain" id="art-..."> data URLs that build.mjs puts in
// the page: art-<id> for a reference, art-Bend-<layer> for The Bend's planes. It is decoded on first
// use. The boat's paintings come as JSON, by their full dot-names, in the script id="boat-paintings".
// A host with its own assets hands them to makeScene instead, and then nothing here touches the DOM.
import { STYLES } from '../../../src/index.js';
import saved from '../../finding-light/boat-and-waves.book.json' with { type: 'json' };
import { makeFilament } from '../bend/filament.js';
import { makeBend } from '../bend/scene.js';
import { FILTERS } from '../filters.js';
import { direction } from '../tide/direction.js';
import { surf } from '../tide/surf.js';
import { tide } from '../tide/tide.js';
import { makeBoat } from './boat.js';
import { makeHistory } from './history.js';
import { PHOTO_LAYERS, PHOTOS } from './photo-list.js';
import { photoWears, STANDING_LOOKS } from './photo-looks.js';
import { makePhoto } from './photos.js';
import { makeVibration } from './vibration.js';
import { makeWheat } from './wheat-sky.js';

/** True in the photos edition (build.mjs --photos). */
export const PHOTO = typeof PHOTO_EDITION !== 'undefined' && PHOTO_EDITION;

/** The scenes, in the order they hang. */
export const IDS = PHOTO ? PHOTOS.map(([id]) => id)
  : ['Boat', 'Glass', 'Gust', 'Falls', 'Bend', 'Lace', 'Ember', 'Sound', 'Veil'];

const ART_W = 960, ART_H = 720, LOOP = 12, BEND = 18, PHOTO_LOOP = 24;
const SURF = new Set(['Glass', 'Sound', 'Lace']);
const LAYERS = ['sky', 'clouds', 'valley', 'boat', 'reeds']; // back to front: makeBend's keys

// No trails or time-varying grain in any look: a source frame depends only on its time. A multipass
// look also smooths adjacent live frames (history.js); any other painting is that frame alone.
const STILL = { trail: 0, twinkle: 0, accumulate: 0 };

/** The wear last put on each painter, so it is only changed when the scene or look does. */
const worn = new WeakMap();
/** One history a painter across all scenes, so a change of scene is seen as a cut. */
const history = makeHistory();

/**
 * The raw 960x720 RGBA of one embedded picture.
 * @param {string} name The script id without its `art-` prefix.
 * @returns {Promise<Uint8ClampedArray>}
 */
async function pixels(name) {
  const source = document.getElementById(`art-${name}`)?.textContent.trim();
  if (!source) throw new Error(`The art "${name}" is not in this page`);
  const comma = source.indexOf(',');
  const type = source.slice(source.indexOf(':') + 1, source.indexOf(';'));
  const bytes = Uint8Array.from(atob(source.slice(comma + 1)), (c) => c.charCodeAt(0));
  const bitmap = await createImageBitmap(new Blob([bytes], { type }));
  const canvas = document.createElement('canvas');
  canvas.width = ART_W;
  canvas.height = ART_H;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0, ART_W, ART_H);
  bitmap.close();
  return context.getImageData(0, 0, ART_W, ART_H).data;
}

/**
 * What the painter wears for each look: fine bristled threads, chunkier oil, or dots.
 * @param {number[]} ground What shows between the paint looks' strokes.
 * @param {number[]} dotsGround The dots' night ground.
 */
function dress(ground, dotsGround) {
  const oil = {
    ...FILTERS.maple.wear, ...STILL, ground,
    painterly: 0, relief: 0.3, paper: 0.08, vary: 0.2, wideBy: 1.1, strength: 1.15,
  };
  return {
    // Oil as finer threads: narrower, fuller along their length, their bristles showing.
    Filament: {
      ...oil, wideBy: 0.85, longest: 22, bristles: 11, grain: 0.9, dry: 0.45, dab: 0.45, bend: 0.08,
      vivid: 1.22, strength: 1.3,
    },
    Oil: oil,
    Dots: { ...STYLES.painted, ...STILL, ground: dotsGround },
  };
}

/**
 * One gallery scene around a source of 3-place frames.
 * @param {object} options
 * @param {number} options.duration Seconds.
 * @param {boolean} options.loop False plays once, holding its last picture.
 * @param {(t: number, look: string, options: {skyTrail?: number, clouds?: string, hidden?: string[]}) => object}
 *   options.frame The source frame at a scene time.
 * @param {Record<string, object>} options.wears One wear a look.
 * @param {number} [options.period] The quiver's loop, in seconds; unset for a one-way scene.
 * @param {boolean} [options.ambient] True hands the source any time from 0 on, neither wrapped nor
 *   stopped at the duration.
 * @param {string[]} [options.standing] Looks besides Dots that are painted from the Dots frame.
 */
function scene({ duration, loop, frame, wears, period, ambient = false, standing = [] }) {
  const filament = makeFilament({ period });
  const vibrate = makeVibration({ period });
  const within = (t) => {
    const at = Number.isFinite(t) ? t : 0;
    if (ambient) return Math.max(0, at);
    return loop ? ((at % duration) + duration) % duration : Math.min(duration, Math.max(0, at));
  };
  // One instant's choices, made sound: shared by paint() and sample().
  const momentOf = (time, look, {
    vibration = 1, hold = null, skyTrail, clouds = 'air', hidden = [],
  }) => ({
    name: Object.hasOwn(wears, look) ? look : 'Filament',
    t: within(typeof hold === 'number' && !Number.isNaN(hold) ? hold : time),
    clock: Number.isFinite(time) ? time : 0,
    strength: Number.isFinite(vibration) ? Math.min(2, Math.max(0, vibration)) : 1,
    skyTrail, clouds, hidden,
  });
  // The strokes of that instant. The quiver runs on the time as asked, not on the scene's clock.
  const strokesOf = (time, { name, t, strength, skyTrail, clouds, hidden }) => {
    const source = frame(t, name === 'Dots' || standing.includes(name) ? 'Dots' : 'Oil', { skyTrail, clouds, hidden });
    const shaped = name === 'Filament' ? filament(source, time, strength) : source;
    return vibrate(shaped, time, strength);
  };
  const made = {
    duration,
    loop,
    ambient,
    /**
     * One instant without a painter or any painterly history: what paint() would put on one.
     * The frame's arrays are reused by the next call to sample() or paint().
     * @param {number} time Seconds, as for paint().
     * @param {string} [look] As for paint().
     * @param {object} [options] vibration, hold, skyTrail, clouds and hidden, as for paint().
     * @returns {{frame: object, wear: object, look: string, time: number, clock: number}} The
     *   strokes; what the painter wears for them (shared: do not write it); the look used; the
     *   scene's clock (what paint() hands setClock); and the quiver's clock.
     */
    sample(time, look = 'Filament', options = {}) {
      const moment = momentOf(time, look, options);
      return {
        frame: strokesOf(time, moment),
        wear: wears[moment.name],
        look: moment.name,
        time: moment.t,
        clock: moment.clock,
      };
    },
    /**
     * Paints one instant.
     * @param {object} painter A Brushwork strokePainter.
     * @param {number} time Seconds; it always drives the quiver.
     * @param {string} [look] 'Filament', 'Oil', 'Dots', or in the photos edition one of PHOTO_LOOKS.
     * @param {object} [options]
     * @param {number} [options.vibration] 0..2; 0 leaves the strokes as they are.
     * @param {?number} [options.hold] A scene time at which everything but the quiver stands.
     * @param {number} [options.skyTrail] Seconds of sky trail; only the Boat uses it.
     * @param {'air'|'drift'|'off'} [options.clouds] Only The Bend, September Wheat and the Prairie
     *   photograph use it.
     * @param {string[]} [options.hidden] Particle layers to leave out; only the photographs use it.
     * @param {boolean} [options.continuous] True for a frame of a running sequence: a multipass look
     *   may then smooth it with the frame before. By default the painting is stateless.
     * @param {boolean} [options.cut] True after a seek: the sequence begins again at this frame.
     */
    paint(painter, time, look = 'Filament', options = {}) {
      const { continuous = false, cut = false } = options;
      const asked = momentOf(time, look, options);
      const { name, t, strength, skyTrail, clouds, hidden } = asked;
      if (worn.get(painter) !== wears[name]) {
        painter.wear(wears[name]);
        worn.set(painter, wears[name]);
      }
      const moment = {
        continuous, cut, multipass: wears[name].painterly > 0, source: made,
        settings: JSON.stringify([name, strength, clouds, skyTrail, [...hidden].sort()]),
        time: t, clock: asked.clock, quivers: strength > 0,
      };
      // Clears the painterly history unless this frame carries on from the last, so a jump in time
      // leaves no ghost.
      history(painter, moment, () => {
        painter.setClock(t);
        painter.paint(strokesOf(time, asked));
      });
    },
  };
  return made;
}

/** The boat's paintings, as the page holds them. */
function pageSheets() {
  const source = document.getElementById('boat-paintings')?.textContent.trim();
  if (!source) throw new Error('The boat\'s paintings are not in this page');
  return JSON.parse(source);
}

/** The boat's original paintings by name, from the sheets given or else the page's. */
function boatPaintings(sheets = pageSheets()) {
  return (name) => {
    if (!Object.hasOwn(sheets, name)) throw new Error(`No painting called "${name}"`);
    return sheets[name];
  };
}

function boat(sheets) {
  const made = makeBoat(saved.book, { paintingNamed: boatPaintings(sheets) });
  const wears = dress(made.ground, made.dotsGround);
  // The boat is drawn in points of light: shorter, rounder threads on its dark ground, so they stay
  // apart and do not smear into one another.
  Object.assign(wears.Filament, { longest: 10, wideBy: 0.8, dab: 0.7, bristles: 8, grain: 0.6, dry: 0.3 });
  return scene({
    duration: made.duration, loop: false, wears,
    frame: (t, look, { skyTrail }) => made.frame(t, look, { skyTrail }),
  });
}

async function bend(load) {
  const layers = await Promise.all(LAYERS.map((key) => load(`Bend-${key}`)));
  const made = makeBend(Object.fromEntries(LAYERS.map((key, i) => [key, layers[i]])));
  return scene({
    duration: BEND, loop: false, ambient: true, wears: dress(made.ground, made.dotsGround),
    // The crossing, camera and course end at BEND; reeds, bob, paint and clouds live on.
    frame: (t, look, { clouds }) => made.frame(Math.min(BEND, t), look, { ambient: t, clouds }),
  });
}

async function wheat(load) {
  const made = makeWheat(await load('Gust'), { stableRows: true });
  return scene({
    duration: LOOP, loop: true, ambient: true, period: LOOP, wears: dress(made.ground, made.dotsGround),
    frame: (t, look, { clouds }) => made.frame(t, look, { clouds }),
  });
}

async function photo(id, load) {
  const made = makePhoto(await load(id), id);
  return scene({
    duration: PHOTO_LOOP, loop: true, ambient: true, period: PHOTO_LOOP, standing: STANDING_LOOKS,
    wears: { ...dress(made.ground, made.dotsGround), ...photoWears(STILL) },
    frame: (t, look, { clouds, hidden }) => made.frame(t, look, { clouds, hidden }),
  });
}

async function study(id, load) {
  const made = tide(await load(id), (art) => (SURF.has(id) ? surf(art, id) : direction(art, id)));
  const wears = dress(made.ground, made.dotsGround);
  if (id === 'Veil') {
    // Veil's soft ribbon takes a gentler bristle, and its paint starts flat.
    for (const wear of [wears.Filament, wears.Oil]) Object.assign(wear, { grain: 0.53, dry: 0.52, relief: 0, paper: 0 });
  }
  return scene({
    duration: LOOP, loop: true, period: LOOP, wears,
    frame: (t, look) => made.frame(t, look),
  });
}

/**
 * Makes a new scene. Nothing is kept here: the caller holds the one it is showing.
 * @param {string} id One of IDS, or with options.photos one of the photographs' ids.
 * @param {object} [options]
 * @param {(name: string) => Promise<Uint8ClampedArray>} [options.pixels] The raw 960x720 RGBA of a
 *   picture, by its script id without `art-`. By default it is read from the page.
 * @param {Record<string, unknown>} [options.sheets] The boat's paintings by their full dot-names.
 *   By default they are read from the page.
 * @param {boolean} [options.photos] True makes a photograph outside the photos edition.
 * @returns {Promise<{duration: number, loop: boolean, ambient: boolean, paint: Function, sample: Function}>}
 */
export async function makeScene(id, { pixels: load = pixels, sheets, photos = PHOTO } = {}) {
  const known = photos ? Object.hasOwn(PHOTO_LAYERS, id) : IDS.includes(id);
  if (!known) throw new Error(`No scene is called "${id}"`);
  if (photos) return photo(id, load);
  return id === 'Boat' ? boat(sheets) : id === 'Bend' ? bend(load) : id === 'Gust' ? wheat(load) : study(id, load);
}
