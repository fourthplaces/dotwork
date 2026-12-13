import type { StrokeFrame } from './transition.js';

export interface StrokeFinishOptions {
  /** How much the marks drift, 0 (still) and up. Default 1. */
  life?: number;
  /** Times each stroke's length, measured from its last point. Default 1. */
  length?: number;
  /** Times each mark's size. Default 1. */
  size?: number;
}

/**
 * Drift, then length and size. The frame given is not written. The returned path, long and size
 * buffers are reused by the next call, and may be longer than the frame's rows need.
 */
export type StrokeFinish = (
  source: StrokeFrame,
  seconds: number,
  options?: StrokeFinishOptions
) => StrokeFrame;

export function createStrokeFinish(options?: { seed?: number; gain?: number }): StrokeFinish;

/**
 * Writes the unit direction from (x, y, z) toward the lamp into out[0..2] and returns an
 * attenuation from 0.82 to 1.06.
 */
export function lightAt(
  lamp: ArrayLike<number>,
  x: number,
  y: number,
  z: number,
  out: { [index: number]: number }
): number;
