import type { Cue } from '@dotwork/content';

export interface PictureOptions {
  canvas: HTMLCanvasElement;
  picker?: HTMLElement;
  /** True when the picture has the whole canvas to itself. */
  center?: boolean;
  /** Called every frame with the seconds since the last one. Returns what the picture should show. */
  frame?: (dt: number) => Cue;
  onTap?: () => void;
  onFull?: (on: boolean) => void;
  onBeforeResize?: () => void;
  onResize?: () => void;
}

export interface Picture {
  setFull(on: boolean): void;
  isFull(): boolean;
  /** 1 carries the view into the sphere; 0 brings it back. */
  setDive(amount: number): void;
  /** Loudness of the voice, 0 to 1. */
  setVoice(level: number): void;
  shuffle(): void;
  /** The animations there are, each under its id. A cue's `picture` names the one that is on. The engine knows nothing of where they come from. */
  setScenes(scenes: { id: string; scene: unknown }[]): void;
  /** Frames of one traced picture at the moments that matter (arriving, around each step, at rest, leaving), each with a label saying when. */
  capture(id: string, cue?: Cue): { label: string; image: string }[];
  /**
   * Holds that picture at an exact moment on its own clock: `t` is seconds since it arrived, or null if it has not yet;
   * `left` is when on that clock it began to leave. Held still, its steps stand still but it goes on shimmering.
   * Called with the index alone, lets it run by itself again from the moment it was held at.
   */
  setTime(id: string, t?: number | null, left?: number | null): void;
  /** When each word of that picture's marker is spoken, in seconds after the picture arrives. */
  setWords(id: string, times: number[] | null): void;
  /** How far through that picture's words the reading is, 0 to 1. Null lets it run on its own. */
  setProgress(id: string, amount: number | null): void;
  /** Written behaviours of that picture that did not compile on this device, and so are not running: the layer, and what the compiler said. */
  problems(id: string): { layer: string; problem: string }[];
  edge: unknown;
  /** Stops drawing and lets go of the canvas. */
  destroy(): void;
}

/** Returns null when WebGL is not available. */
export function createPicture(opts: PictureOptions): Picture | null;

export interface Look { id: string; name: string; [key: string]: unknown }
export const LAYS: Look[];
export const CASTS: Look[];
export const FIGS: Look[];
export const ARTS: Look[];
