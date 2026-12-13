/* ============================================================
   THE ENGINE'S FRONT DOOR

   Everything a page or a measuring script takes from the engine, it takes from here; and so does a test, but one
   that holds a single file's inner parts, which takes those from that file.
   Each file of the engine says at its top which other files it takes from. The engine reads no file: the book is
   read beside it (docs/demos/book/read.js), and handed to it.

   It hands out only what something takes: a name with no user is not here.
   ============================================================ */
export { WAITING, readBook } from './said.js';
export { paletteOf } from './palette.js';
export { sceneOf } from './scene.js';
export { createHeld, shareOf } from './held.js';
export { BOOK_NUMBERS, bookOf, dotsFor, dotsAt, madeBefore } from './book.js';
export { PLAIN, drawTurnChance } from './turn.js';
export { createShow } from './show.js';
export { rateFrom, ticksDue } from './clock.js';
export { PAGE, fitOf } from './page.js';
export { PROPS, dots } from './dots.js';
export { thingsOf } from './things.js';
export { MIXED, chanceOf } from './chance.js';
export { EASES, easeOf } from './ease.js';
export { ticksOf, lineOf } from './line.js';
export { change } from './change.js';
export { nearestFirst } from './nearest.js';
export { numbered } from './names.js';
export { riverBetween } from './rivers.js';
export { RIVERS, ANY_RIVER } from './river-kinds.js';
export { createStrokes } from './strokes.js';
export { sizedTo } from './canvas.js';
export { strokePainter } from './painter.js';
export { createCard } from './card.js';
export { SHAPES, described } from './described.js';
export { STYLES, styleOf } from './styles.js';
export { drawWays } from './ways.js';
export { createFloatingGroup } from './motion/group.js';
export { attract } from './motion/attraction.js';
export { gestureField, GESTURE } from './motion/gestures.js';
export { makeVibration } from './motion/vibration.js';
export { createDabDrift } from './motion/drift.js';
export { createStrokeTrails } from './motion/trails.js';
export { bindParticleBehaviors } from './motion/behaviors.js';
export { createStrokeFinish, lightAt } from './motion/finish.js';
export {
  PAINT_STUDIES,
  STUDY_SCENE,
  LOOKS,
  DEFAULT_FILTER,
  FILTERS,
  FILTER_GROUPS,
  FILTER_KEYS,
  onStrokeGround,
  mixStrokeLook
} from './filters.js';
export {
  freezeStrokeFrame,
  copyStrokeFrameInto,
  createStrokeOrder,
  createStrokeDepthOrder
} from './motion/frames.js';
export {
  trackStrokeMotion,
  planStrokeWind,
  createStrokeTransition,
  STROKE_WIND
} from './motion/transition.js';
export { createBrushworkPlayback } from './motion/playback.js';
