// TypeScript declarations for @dotwork/particle-shapes public front door (src/index.js).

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
  wear(style: Record<string, unknown>): void;
  set(key: string, value: unknown): void;
  focus?(mask: Float32Array | null): void;
  setClock?(seconds: number): void;
  setBackplates?(list: PainterBackplate[] | null): void;
  setBackplateState?(stateMap: Record<string, { visible?: boolean; dim?: number; opacity?: number }> | null): void;
  setRoleRemaps?(pairs: Array<[[number, number, number], [number, number, number]]>): void;
  setTransparent?(enabled: boolean): void;
  dispose?(): void;
  paint(frame: CompiledFrame): void;
}

export const BOOK_NUMBERS: Record<string, number>;
export const PLAIN: Record<string, unknown>;
export const PAGE: { wide: number; high: number; colour: [number, number, number] };
export const STYLES: Record<string, Record<string, unknown>>;
export const SHAPES: Record<string, unknown>;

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
