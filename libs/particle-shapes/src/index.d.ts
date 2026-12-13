// TypeScript declarations for @dotwork/particle-shapes public front door (src/index.js).

import type { StrokeFrame } from './motion/transition.js';

export interface CompiledFrame {
  n: number;
  x?: Float32Array;
  y?: Float32Array;
  [key: string]: unknown;
}

export interface CompiledPicture {
  n: number;
  entity?: Int32Array;
  at(tick: number): CompiledFrame;
  [key: string]: unknown;
}

export interface CompiledBook {
  readonly count: number;
  readonly names: string[];
  entityId(name: string): number;
  picture(index: number): CompiledPicture;
  state?(told: Record<string, unknown>): number;
  named?(name: string): number;
  manner?(name: unknown): Record<string, unknown>;
  [key: string]: unknown;
}

export interface ShowHandle {
  at(tick: number): CompiledFrame;
  page?(tick: number): number;
  turning?(tick: number): unknown;
  set(key: string, value: unknown): void;
  tap?(page: number | string | Record<string, unknown>, tick: number, manner?: unknown): unknown;
  letGo(): void;
}

export interface GpuCard {
  of(picture: CompiledPicture): unknown;
  drop(picture: CompiledPicture): void;
  holding?(picture: CompiledPicture): boolean;
}

export interface PainterBackplate {
  id: string;
  pixels: Uint8Array;
  width: number;
  height: number;
  depth?: number;
  size?: number;
  parallax?: [number, number];
  parallaxDuration?: number;
  drift?: [number, number];
  /** Ground-anchored organic wind sway: [amplitude, frequency, anchorY (0=top..1=bottom)]. */
  sway?: [number, number, number];
  /** Smooth opacity pulse for glowing/toggling lights: [minOpacity, maxOpacity, periodSeconds]. */
  pulse?: [number, number, number];
  wrap?: boolean;
  opacity?: number;
  visible?: boolean;
}

export interface StrokePainter {
  readonly card: GpuCard;
  readonly strokes: unknown;
  /** A turn's wind worked out ahead on this painter's card, for `createBrushworkPlayback`. */
  readonly wind: import('./motion/playback.js').StrokeWindSampler;
  wear(style: Record<string, unknown>): void;
  set(key: string, value: unknown): void;
  focus?(mask: Float32Array | null): void;
  setClock?(seconds: number): void;
  setBackplates?(list: PainterBackplate[] | null): void;
  setBackplateState?(stateMap: Record<string, { visible?: boolean; dim?: number; opacity?: number }> | null): void;
  setRoleRemaps?(pairs: Array<[[number, number, number], [number, number, number]]>): void;
  setTransparent?(enabled: boolean): void;
  dispose?(): void;
  paint(frame: CompiledFrame | StrokeFrame): void;
}

export interface FloatingActor {
  id: string;
  x: number;
  y: number;
  z: number;
  radius: number;
}

export interface FloatingGroupOptions {
  actors: FloatingActor[];
  /**
   * Absent: no thread and no thread tension. A thread is drawn only when it follows two or more actors;
   * following a single actor returns a single anchor (one sample, at that actor's centre).
   * `tension` is an optional gain, 0..4 (default 1 = as designed).
   */
  thread?: { follows: string[]; tension?: number };
  /** Optional gain, 0..4 (default 1 = as designed). */
  repulsion?: number;
  clusters?: boolean;
  /** Seconds for one loop of playback. */
  period?: number;
  seed?: number;
  clusterSeed?: number;
  camera?: { cx: number; cy: number; focal: number; width: number; height: number };
}

export interface FloatingWave {
  x: number;
  y: number;
  z: number;
  radius: number;
  alpha: number;
}

/** One object, written over by every call of `at`. Positions are in the order of `actors`. */
export interface FloatingFrame {
  readonly x: Float32Array;
  readonly y: Float32Array;
  readonly z: Float32Array;
  readonly thread: {
    readonly x: Float32Array;
    readonly y: Float32Array;
    readonly z: Float32Array;
    /** In the order of `thread.follows`; empty when there is no thread. */
    readonly anchorSamples: Int32Array;
  };
  readonly waves: readonly FloatingWave[];
}

export interface FloatingGroup {
  readonly ids: readonly string[];
  readonly period: number;
  readonly frame: FloatingFrame;
  at(seconds: number, gather?: number): FloatingFrame;
}

export function createFloatingGroup(options: FloatingGroupOptions): FloatingGroup;

export interface StrokeTrails {
  /** Once a frame, before its rows. A step back, or one longer than `gapSeconds`, starts over. */
  begin(timeSeconds: number, reachSeconds: number, gapSeconds: number): void;
  /**
   * Once a frame for every row. The stroke is `places` x, y pairs from `offset`, head last. Keeps the
   * head, blends the other places toward where it has been, and returns the weight actually taken.
   */
  follow(
    row: number,
    path: Float32Array | Float64Array | number[],
    offset: number,
    places: number,
    weight: number,
    soft?: boolean,
  ): number;
  forget(): void;
}

/**
 * `maxStep` (path units, default Infinity): a row's head moving further than this between samples has
 * jumped, and that row's history starts over from where it landed.
 */
export function createStrokeTrails(count: number, options?: { maxStep?: number }): StrokeTrails;

export const BOOK_NUMBERS: Record<string, number>;
export const PLAIN: Record<string, unknown>;
export const PAGE: { wide: number; high: number; colour: [number, number, number] };
export const STYLES: Record<string, Record<string, unknown>>;
export const SHAPES: Record<string, unknown>;

/**
 * One fresh turn chance, a whole number from 1 to 1000000, drawn once from `random` (a number from
 * 0 to 1; the machine's when absent or null). Keep it to have the same turn again.
 */
export function drawTurnChance(random?: (() => number) | null): number;
export function fitOf(wide: number, high: number): number;
export function dotsAt(width: number, height: number): number;
export function dotsFor(budget: number): Record<string, number>;

export function bookOf(
  source: {
    book: Record<string, unknown>;
    paintingNamed?: (name: string) => unknown;
  },
  options?: { rate?: number; budget?: number },
): CompiledBook;

export function madeBefore(
  book: CompiledBook,
  said?: (done: number, total: number) => void,
  also?: (picture: CompiledPicture) => void,
): Promise<void>;

export function createShow(
  book: CompiledBook,
  options?: { page?: number; chance?: number; strokes?: unknown },
): ShowHandle;

export function strokePainter(
  canvas: HTMLCanvasElement | OffscreenCanvas,
  options?: { transparent?: boolean; style?: Record<string, unknown>; [key: string]: unknown },
): StrokePainter;
export function styleOf(style: Record<string, unknown>): Record<string, unknown>;
export function sizedTo(canvas: HTMLCanvasElement | OffscreenCanvas): {
  dpr: number;
  w: number;
  h: number;
  unit: number;
};
export * from './motion/marks.js';
export * from './motion/transition.js';
export * from './motion/playback.js';
export * from './motion/behaviors.js';
export * from './motion/finish.js';
export * from './filters.js';
