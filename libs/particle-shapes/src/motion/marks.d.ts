// Types for the mark-level motion primitives (attraction.js, gestures.js, vibration.js, drift.js).

/** A compiled change whose travelling dots may be made to lean together. */
export interface AttractSource {
  readonly n: number;
  readonly made: {
    tap: number;
    wait: ArrayLike<number>;
    takes: ArrayLike<number>;
    rests?: ArrayLike<number>;
    lasts?: number;
  };
  readonly home?: unknown;
  readonly place?: unknown;
  readonly entity?: unknown;
  readonly shape?: unknown;
  readonly retold?: number;
  kindOf(index: number): string;
  at(tick: number): { x: Float32Array; y: Float32Array };
  was(tick: number, ago: ArrayLike<number>): { x: Float32Array; y: Float32Array };
}

export type Attracted<C extends AttractSource> = Pick<C, 'n' | 'home' | 'place' | 'entity' | 'shape' | 'at' | 'was'> & {
  /** How many rows the forces can move. */
  readonly affected: number;
  readonly retold: number;
  setForces(pull?: number, spin?: number): void;
};

export function attract<C extends AttractSource>(change: C, options?: { rate?: number; radius?: number }): Attracted<C>;

export const GESTURE: Readonly<{
  period: number;
  openCycles: number;
  loopCycles: number;
  ref: number;
  core: number;
  outer: number;
  travel: number[];
  ease: number;
  seg: number;
  minLength: number;
  minRadius: number;
  bank: number;
  bankArc: number;
  align: number;
  maxStrokes: number;
  maxPoints: number;
}>;

/** A rest mark: what decides how far it may be carried. */
export interface GestureMark {
  kind?: string;
  part?: string;
  flex?: number;
  /** 0 (kept still) to 1; overrides the rule by kind. */
  gesture?: number;
}

export interface GestureStroke {
  /** x and y 0..1 from the top-left. */
  points: ReadonlyArray<readonly number[] | { x: number; y: number }>;
  loop?: boolean;
  /** Session seconds the stroke was drawn at. */
  start?: number;
}

export interface GestureFrame {
  path: Float32Array;
  n?: number;
  /** Points per row (3 if unsaid). */
  places?: number;
  now?: { seen?: Float32Array };
  /** The point of a row that is the mark, 0 .. places - 1 (the middle one if unsaid). */
  gestureAnchor?: number;
}

export interface GestureField {
  /** Moves the frame's path (and now.seen) in place and returns the same frame. */
  <F extends GestureFrame>(frame: F, seconds: number): F;
  /** How many strokes were usable. */
  readonly strokes: number;
}

export function gestureField(
  marks: ReadonlyArray<GestureMark>,
  halfWidth: number,
  halfHeight: number,
  strokes: ReadonlyArray<GestureStroke>,
  options?: { period?: number },
): GestureField;

export interface VibrationFrame {
  n: number;
  keys: Float32Array;
  places: number;
  path: Float32Array;
  now: { x: Float32Array; y: Float32Array };
}

export function makeVibration(options?: { period?: number }): <F extends VibrationFrame>(
  frame: F,
  seconds: number,
  strength?: number,
) => F;

export interface DriftFrame {
  n: number;
  path: Float32Array;
  /** Points per row (3 if unsaid). */
  places?: number;
  keys?: Float32Array;
  now: { size: Float32Array; here?: object };
  long?: Float32Array;
  threadMask?: ArrayLike<number> | null;
}

export function createDabDrift(options?: {
  period?: number;
  seed?: number;
  gain?: number;
  /** Seed each mark's motion by its key, not its row. */
  stableKeys?: boolean;
}): <F extends DriftFrame>(
  frame: F,
  seconds: number,
  strength?: number,
) => F;
