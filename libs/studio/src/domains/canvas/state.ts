import { DEFAULT_TRANSFORM } from '@dotwork/stage-protocol';
import type { BoardFrame, Size, Transform } from '@dotwork/stage-protocol';

export type CanvasState = {
  size: Size;
  transform: Transform;
  placingComment: boolean;
  /** Pure editor viewport frames on the board (x, y, width, height, title). */
  frames: BoardFrame[];
  activeFrameId: string | null;
};

export const initialCanvasState: CanvasState = {
  size: { width: 1280, height: 800 },
  transform: DEFAULT_TRANSFORM,
  placingComment: false,
  frames: [],
  activeFrameId: null,
};
