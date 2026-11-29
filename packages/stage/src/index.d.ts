import type { Scene } from '@dotwork/score';

export interface StageOptions {
  canvas: HTMLCanvasElement;
  /** How many particles there are, for good. 36,000 unless said. */
  count?: number;
  /** False if the host will call `tick` itself. */
  run?: boolean;
}
/** A scene as the stage needs it: every layer of every frame carrying its points (x, y pairs, within about -1..1, y up). */
export type StagedScene = Scene;

export interface Stage {
  /** Gives the stage a scene to keep, under an id. */
  load(id: string, scene: StagedScene): void;
  unload(id: string): void;
  /** Shows a scene: the particles travel to it from wherever they are. With null, they go back to the background. */
  show(id: string | null, how?: { over?: number }): void;
  showing(): string | null;
  /** Holds the showing scene at an exact moment on its own clock. With no time, lets it run again. */
  setTime(t?: number, left?: number | null): void;
  setWords(times: number[] | null): void;
  setProgress(amount: number | null): void;
  setVoice(level: number): void;
  problems(id: string): { layer: string; problem: string }[];
  tick(dt: number, draw?: boolean): void;
  resize(): void;
  census(): { all: number; inScene: number };
  destroy(): void;
}
/** Returns null when WebGL is not available. */
export function createStage(opts: StageOptions): Stage | null;
