/** A scene written as painted layers (see demos/particle-game/layers.js for every word a layer may say). */
export interface Scene { wide?: number; haze?: number; layers: Array<Record<string, unknown>>; [word: string]: unknown }
/** A change of scene written as a wind (see demos/particle-game/winds.js). */
export interface Wind { id: string; label: string; why?: string; lines?: Record<string, unknown>; apart?: number; chance?: number; hold?: number; order?: Record<string, unknown>; away?: string | { push?: number; toward?: number[]; seconds?: number }; seconds?: number; fade?: number }
/** What is settled: the engine's settings, a change of scene, and the drawing. */
export interface Settled { away: string; leaves: number; comes: number; budget: number; pickAtOnce: number; nearby: number; sight: number; amount: number; closeness: number; wandering: number; flow: number; sway: number; apart: number; colours: number; journey: number; fade: number; wind: string; dab: number; size: number; sizeAt: number; fewer: number; fewest: number; deep: number; turned: number; tilted: number; longest: number; bright: number; strong: number; dark: number; fill: number; drawing: 'canvas' | 'card' }
export interface Stage {
  /** Shows a scene, by a wind (its id, or the wind itself). With no wind, the settled one. */
  show(scene: Scene, by?: string | Wind): void;
  /** A scene as the game wants it: its entities (every layer is one) and their shapes. `some`: only these of its layers. */
  scene(of: Scene, some?: Array<Record<string, unknown>>): { entities: Record<string, { at: number[]; size: number; arc?: boolean; takes?: number }>; shapes: unknown[]; takes?: number };
  /** Shows what `scene` made. What is in the next scene too is taken there by the game, with its paint. */
  showScene(made: { entities?: Record<string, unknown>; shapes: unknown[]; takes?: number }, by?: string | Wind): void;
  /** A scene's shapes on the page, with no frames said. */
  shapes(scene: Scene): unknown[];
  showShapes(shapes: unknown[], by?: string | Wind): void;
  /** Keeps it playing. `each` is called once before every picture, with the seconds that go by in it (which the rules may take in up to three steps). */
  run(each?: (seconds: number) => void): void;
  fit(): void;
  /** Turns one settled value while it plays. Seven are settled when the stage is made (budget, apart, colours, fewer, fewest, bright, strong): for those it throws. */
  set(name: keyof Settled, value: number | boolean | string): void;
  settled: Settled;
  game: Game; view: Record<string, unknown>; sight: unknown; palette: unknown;
  /** How long a step of the rules and a picture have been taking, in milliseconds (evened out). */
  took: { rules: number; drawing: number };
}
/** A scene as the game wants it: entities, and shapes said inside them. `follows`: the scene that comes after it, of itself. */
export interface Made { entities?: Record<string, unknown>; shapes: unknown[]; lens?: number; takes?: number; follows?: { scene: Made; after: number } }
/** The engine. Only `show` and `step` change what it remembers. */
export interface Game {
  show(scene: Made, wind?: Record<string, unknown>): void;
  step(seconds: number): void;
  /** Every scene that will be shown, said before the first: how much paint each thing has is settled once for them all. Returns the share. */
  fits(scenes: Made[]): number;
  save(): unknown;
  load(saved: unknown): void;
  /** places, how many are full, particles; and at the last change how many particles stayed (kept) and how many places stood untouched (stood). */
  tally(): { points: number; full: number; particles: number; kept: number; stood: number; [more: string]: unknown };
  /** How long particle p's stroke is, no longer than `most`; leaves in `strokeAt` the place half way back along it and the place at its end. */
  stroke(p: number, most: number): number;
  strokeAt: Float32Array;
  /** Changes any of the engine's numbers, by name. */
  tune(changes: Record<string, unknown>): void;
  readonly time: number;
  readonly state: Record<string, unknown>;
  readonly numbers: Record<string, unknown>;
  particles: Record<string, ArrayLike<number>>;
  CAP: number; PAST_STEPS: number;
  /** Dials: each multiplies something over the whole scene. */
  pace: number; swinging: number; amount: number; closeness: number; wandering: number; strength: number; growth: number; thickness: number;
  /** The engine shows a following scene through this (the stage gives it the clock). */
  showing: <T>(work: () => T) => T;
}
export const SETTLED: Settled;
/** Any settled number a page's address says, by its name ("?flow=0.3&journey=3"), to give to createStage. */
export function settledFrom(search: string): Partial<Settled>;
export function createStage(canvas: HTMLCanvasElement, scenes: Scene[], wants?: Partial<Settled>): Stage;
export const WINDS: Record<string, Wind>;
export const WINDS_LIST: Wind[];
export const windsFile: { settings(wind: Wind, defaults?: { seconds?: number; fade?: number; away?: string | { push?: number; toward?: number[]; seconds?: number } }): Record<string, unknown> };
export const layersFile: { share(scenes: Scene[], many: number): unknown; shapes(scene: Scene, names: unknown): unknown[]; scene(scene: Scene, names: unknown): Made; universe(scene: Scene): unknown };
export function createGame(universe: unknown, changes?: Record<string, unknown>): Game;
/** A journey between two scenes, as pure functions. A route is ROOM numbers (15) in R, from q. */
export const journey: {
  ROOM: number;
  seconds(base: number, own: number, far: number): number;
  /** Writes a route into R from q (ROOM numbers) and gives the seconds it will take. (x, y, z) where it is; (hx, hy, hz) the way it was going; (tx, ty) its place. */
  route(R: Float32Array, q: number, x: number, y: number, z: number, hx: number, hy: number, hz: number, speed: number, tx: number, ty: number, wind: { across(x: number, y: number): number; onto(k: number, x: number, y: number, f: number): number[] }, apart: number, hold: number, draw: number, takes: number): number;
  along(u: number, m0: number): number;
  at(R: Float32Array, q: number, e: number, tx: number, ty: number, tz: number, out: Float64Array): Float64Array;
};
/** The older drawing, for pages that ask for what only it draws (trails, see-through paint, a glow). The stage does not use it. */
export function createView(canvas: HTMLCanvasElement, game: unknown, universe: unknown): unknown;
/** What is to be painted, said once: every seen particle as a dab, in the order to paint them. `prepare(pixelsWide, pixelsHigh)` gives how many; they are in `F` and `U`, eight numbers each. */
export function createDabs(game: unknown, universe: unknown): { prepare(wide: number, high: number): number; F: Float32Array; U: Uint32Array; view: Record<string, unknown>; recolour(change: (rgb: number[]) => number[]): void };
/** The browser paints the dabs: a line stroked for each. */
export function createDabView(canvas: HTMLCanvasElement, game: unknown, universe: unknown): unknown;
/** The drawing by the graphics card: the settled one. Gives null where there is no WebGL 2; the stage then paints with createDabView. */
export function createCardView(canvas: HTMLCanvasElement, game: unknown, universe: unknown): unknown;
export const VERSION: string;
export const BUILT_FROM: Record<string, string>;
