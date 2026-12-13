import type { GroundedStrokeLook, StrokeLook } from '../filters.js';
import type {
  StrokeFrame,
  StrokeWindDots,
  StrokeWindMode,
  StrokeWindPlan,
} from './transition.js';

/**
 * Works out a turn's wind ahead, as a painter may on its own hardware. Both calls are made within
 * one `step`. A decline, a null or a throw is made up for by the plan's own `change.at`.
 */
export interface StrokeWindSampler {
  /**
   * Set going the plan's places at `tick`. True if taken: only then is `read` called. A turn hands
   * the same plan object each time. A launch may go unread.
   */
  launch(plan: StrokeWindPlan, tick: number): boolean;
  /** What `plan.change.at(tick)` of the last launch would give, or null. */
  read(): StrokeWindDots | null;
}

/**
 * What playback reads of the settings. A scene is handed the same object, so it may hold more.
 * Values are not clamped and the object is not written.
 */
export interface BrushworkSettings {
  /** Default true. False holds every clock; a change of scene is then a cut. */
  playing?: boolean;
  /** Default 1. The rate of a scene with no `rate`, and of the marks' own drift. */
  speed?: number;
  /** `'dots'` paints a turn's marks as dots. */
  style?: string;
  /** Default 1. Stroke size. */
  size?: number;
  /** Default 1. Stroke length. */
  length?: number;
  /** Default 1. The marks' own drift; 0 holds them still. */
  life?: number;
  /** Default 4.8. Seconds a change of scene takes; 0 cuts, also a turn in flight. */
  turn?: number;
  /** Default 1. Motion trails of a turn's marks. */
  trail?: number;
  /** A new turn's chance, for a repeatable render. Not said, one is drawn from `random`. */
  chance?: number;
  /**
   * A new turn's wind, default `'starry'`. A turn in flight keeps the one it started with, also
   * when built again.
   */
  windMode?: StrokeWindMode;
  [word: string]: unknown;
}

/** A scene that paints itself. It is known by the object it is. */
export interface BrushworkScene<S extends BrushworkSettings = BrushworkSettings> {
  /** The picture at `t`, its own seconds played. It may write over its buffers at each call. */
  frame(t: number, settings: S): StrokeFrame;
  ground: readonly number[];
  look: StrokeLook;
  /** Its seconds per second played. Default `settings.speed ?? 1`. */
  rate?(settings: S): number;
  /** The painter's clock at `t`. Default `t`. */
  clock?(t: number): number;
}

export interface BrushworkMoment {
  /** Paint it before the next call: its buffers are reused, and may be longer than its rows need. */
  frame: StrokeFrame;
  look: GroundedStrokeLook;
  /** For the painter's clock. */
  seconds: number;
}

export interface BrushworkPlayback<S extends BrushworkSettings = BrushworkSettings> {
  /**
   * Go to a scene, from its beginning. A cut hands back its first moment (the painter's history
   * should then be cleared). null: a turn has started, or the scene is the one already shown.
   */
  show(scene: BrushworkScene<S>, settings?: S): BrushworkMoment | null;
  /**
   * Play `dtSeconds` on (at most 0.1; not finite or negative is 0) and hand back the moment.
   * null before any scene is shown.
   */
  step(dtSeconds: number, settings?: S): BrushworkMoment | null;
}

export function createBrushworkPlayback<S extends BrushworkSettings = BrushworkSettings>(options?: {
  /**
   * Which rows the settings ask of a scene, as a primitive. When it changes during a turn, the turn
   * is built again from where its marks are, with the same chance. Default `style === 'dots'`.
   */
  poseOf?: (settings: S) => unknown;
  /** Default `{ ...scene.look, ground: scene.ground }`. */
  lookOf?: (scene: BrushworkScene<S>, settings: S) => GroundedStrokeLook;
  /** Numbers from 0 to 1, taken once for each new turn. Default the machine's. */
  random?: () => number;
  /** Default none: a turn's wind is worked out in `step`. */
  wind?: StrokeWindSampler | null;
}): BrushworkPlayback<S>;
