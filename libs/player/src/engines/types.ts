// The contract between the player core and an engine module (`engines/wgsl`, `engines/brushwork`,
// `engines/web-frame`), each loaded with a standard dynamic `import()` only when a bundle needs it.

import type { ReaderClock, ReaderWasmSource, RenderPlan } from '@dotwork/render-host/player-wasm';
import type { DotworkBundleJson } from '../bundle.ts';
import type { Control } from '../clock.ts';
import type { LoadedDotwork } from '../container.ts';
import type { CueSource, PlayerInterface } from '../types.ts';

export type EngineEvent =
  | { type: 'cue'; id: string; source: CueSource }
  | { type: 'scene'; id: string }
  | { type: 'parts'; rects: Record<string, { x: number; y: number; width: number; height: number }> }
  | { type: 'progress'; loaded: number; total: number }
  | { type: 'error'; error: unknown };

/** What a frame is drawn for, in backing pixels. */
export interface FrameSize {
  width: number;
  height: number;
  dpr: number;
  /** Millimetres per backing pixel, when known. */
  mmPerPx: number | null;
}

/** A live image a slot shows, uploaded each frame it changes (video: each frame). */
export type LiveMedia = TexImageSource;

export interface FrameResult {
  /** The engine wants another frame soon (animation, a transition, a playing video). */
  animate: boolean;
  plan?: RenderPlan | null;
}

export interface EngineSession {
  /** The element showing the frames (a canvas, or the web-frame's iframe). */
  readonly element: HTMLElement;
  /** Active GPU/rendering backend name for telemetry and diagnostics. */
  readonly backend?: 'webgpu' | 'webgl2' | 'canvas2d' | 'web-frame';
  /** Apply a control at a clock; returns cues it fired (crossings), if any. */
  apply(control: Control, clock: ReaderClock): void;
  frame(size: FrameSize, clock: ReaderClock): FrameResult | Promise<FrameResult>;
  setMedia?(slot: string, media: LiveMedia | null): void;
  /** Optional debug/inspector hook: stop after rendering the named pass and show its output. */
  setStopAtPass?(passId: string | null): void;
  /** The frame as a PNG/WebP blob, drawn at `size`. */
  capture?(size: FrameSize, clock: ReaderClock, type?: string, quality?: number): Promise<Blob>;
  /** The part under a point in CSS pixels of the element, if the engine has parts. */
  partAt?(x: number, y: number): string | null;
  dispose(): void;
}

export interface EngineContext {
  bundle: DotworkBundleJson;
  loaded: LoadedDotwork;
  iface: PlayerInterface;
  readerWasm?: ReaderWasmSource;
  transparent?: boolean;
  signal: AbortSignal;
  emit(event: EngineEvent): void;
  /** A `blob:` URL for an asset's bytes (revoked when the player is disposed). */
  assetUrl(key: string): Promise<string>;
}

export interface Engine {
  readonly kind: 'wgsl' | 'brushwork' | 'web-frame';
  /** Frames depend on earlier frames (a feedback pass): `renderFrameAt` steps from the start at 60 Hz. */
  readonly stateful?: boolean;
  /** A fresh session in its initial (config) state. `offscreen` sessions never attach to the page. */
  createSession(opts: { offscreen: boolean }): Promise<EngineSession>;
  dispose(): void;
}

export type CreateEngine = (ctx: EngineContext) => Promise<Engine>;

/** Cue ids a crossing control fired, reported back by sessions that compute crossings. */
export type { ReaderClock };
