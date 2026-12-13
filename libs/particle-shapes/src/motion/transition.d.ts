// Types for stroke transitions (transition.js) and the stroke frames they carry (frames.js).

/** What each row of a stroke frame is now, a number for each row. */
export interface StrokeFrameNow {
  seen: Float32Array;
  here: Float32Array;
  size: Float32Array;
  z: Float32Array;
  r: Float32Array;
  g: Float32Array;
  b: Float32Array;
}

/**
 * `n` rows, each a stroke of `places` x, y pairs in `path` (`n * places * 2` numbers), tail first and
 * head last. Arrays may be longer than the rows need. Its maker usually writes over it next time.
 */
export interface StrokeFrame {
  n: number;
  places: number;
  path: Float32Array;
  /** The length of each stroke, which may be more than the way through its places. */
  long: Float32Array;
  now: StrokeFrameNow;
  /** Each mark's own chance, 0..1. A frame without it is given the painter's, by row. */
  keys?: Float32Array;
  /** Each row's identity, each of 0..n-1 once, for a picture that re-sorts its rows. */
  ids?: ArrayLike<number>;
  /** Changes when the same row stops being the same mark. */
  order?: unknown;
  /** Set by `createStrokeOrder`: for each row of the live frame, its row in the ordered one. */
  drawOrder?: Int32Array;
}

/** A frame of the engine's own, with keys. */
export type KeptStrokeFrame = StrokeFrame & { keys: Float32Array };

export function freezeStrokeFrame(frame: StrokeFrame): KeptStrokeFrame;

/** `buffer` again if it has the frame's rows and places, else a new copy. `ids`, `order` are not kept. */
export function copyStrokeFrameInto(
  frame: StrokeFrame,
  buffer?: KeptStrokeFrame | null,
): KeptStrokeFrame;

/**
 * Holds each later frame to the rows of `first`, by `ids`. The frame returned is reused. Without
 * `ids` on `first`, frames are handed back as they are.
 */
export function createStrokeOrder(first: StrokeFrame): (frame: StrokeFrame) => StrokeFrame;

/**
 * A transition's rows handed to the painter in depth order: the leaving picture's first
 * (`leaving`, a drawOrder), then the last `arrivingCount` rows (`arriving`, a drawOrder).
 * `arrivingCount` is `arriving.length` if unsaid. The frame returned is reused.
 */
export function createStrokeDepthOrder(): (
  frame: StrokeFrame,
  leaving?: ArrayLike<number> | null,
  arriving?: ArrayLike<number> | null,
  arrivingCount?: number,
) => StrokeFrame;

export interface StrokeMotionTracker {
  /** Once a painted frame. `identity` stays the same while row i is the same mark. */
  record(shown: StrokeFrame, seconds: number, identity?: unknown): void;
  /** x, y speeds for each row of the last recorded frame, or null if none was measured. */
  capture(): Float32Array | null;
}

export function trackStrokeMotion(): StrokeMotionTracker;

/** How the wind takes marks across a transition. */
export const STROKE_WIND: {
  brush: number;
  resting: number;
  apart: { mode: string; travel: number; curl: number; gust: number; stagger: number };
  drift: number;
  shows: number;
  ease: { lifts: number; settles: number };
};

/** What `planStrokeWind` reads of a frame; `now` only of the source, and only when `compact`. */
export interface StrokeWindSource {
  n: number;
  places: number;
  path: Float32Array;
  now?: { seen: Float32Array; here: Float32Array };
}

/** The ways a change's apart wind may blow (change.js). */
export type StrokeWindMode = 'starry' | 'vortices' | 'tide' | 'trade' | 'gather' | 'still';

export interface StrokeWindOptions {
  /** Default `STROKE_WIND.apart.mode`. */
  windMode?: StrokeWindMode;
  /** Leave unseen source marks behind, and carry `most` at the most (the faintest dropped). */
  compact?: boolean;
  most?: number;
  chance?: number;
  ease?: { lifts: number; settles: number } | null;
}

/** A worked-out flight. A worker may send its data back and supply `at` (and `was`) itself. */
export interface StrokeWindPlan {
  rows: number[];
  started: ReadonlyArray<{ x: Float32Array; y: Float32Array }>;
  ticks: number;
  change: {
    n: number;
    fromRow: Int32Array;
    toRow: Int32Array;
    made: { wait: ArrayLike<number>; takes: ArrayLike<number>; rests?: ArrayLike<number> };
    at(tick: number): StrokeWindDots;
    /** Only needed by samples that are given no `motion`. */
    was?(tick: number, ago: ArrayLike<number>): { x: Float32Array; y: Float32Array };
  };
}

export interface StrokeWindDots {
  x: Float32Array;
  y: Float32Array;
  seen: Float32Array;
  size: Float32Array;
}

export function planStrokeWind(
  source: StrokeWindSource,
  destination: StrokeWindSource,
  options?: StrokeWindOptions,
): StrokeWindPlan;

export interface StrokeTransitionOptions extends StrokeWindOptions {
  /** Row i stays row i and is interpolated. Otherwise source marks leave and others arrive. */
  samePicture?: boolean;
  /** x, y for each source row, as `capture()` gives it. */
  velocity?: Float32Array | null;
  /** Story seconds that u from 0 to 1 covers. Default 2.5. */
  duration?: number;
  /**
   * A plan of these two frames made elsewhere; `compact`, `most`, `chance`, `ease`, `windMode` are
   * then its own.
   */
  prepared?: StrokeWindPlan | null;
  /** A 5-place frame at either end gives 5 places back. Default: 3 places. */
  fullPaths?: boolean;
}

/** Trails along where each head has been: across pictures only. */
export interface StrokeTransitionTrail {
  trail?: number;
  dots?: boolean;
  speed?: number;
}

export type StrokeTransitionSample = (
  liveDestination: StrokeFrame,
  u: number,
  /** The source still painted, its rows as in the source given. */
  outgoingLive?: StrokeFrame | null,
  motion?: StrokeTransitionTrail | null,
) => KeptStrokeFrame;

/** `source` is read at every sample and not copied: hand it a frozen one. */
export function createStrokeTransition(
  source: StrokeFrame,
  firstDestination: StrokeFrame,
  options?: StrokeTransitionOptions,
): StrokeTransitionSample;
