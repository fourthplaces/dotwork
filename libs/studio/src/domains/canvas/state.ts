import { DEFAULT_TRANSFORM } from '@dotwork/stage-protocol';
import type { BoardFrame, Size, Transform } from '@dotwork/stage-protocol';

export type PendingCanvasFit =
  | { kind: 'all' }
  | { kind: 'target'; targetId: string; fitZoom: boolean };

export type CanvasState = {
  size: Size;
  /** True once `ui/canvasResized` has reported the real viewport dimensions. */
  hasMeasuredSize: boolean;
  transform: Transform;
  /** Armed on project open / file switch; fulfilled once artboard rects settle (and re-fit on first resize). */
  pendingFit: PendingCanvasFit | null;
  placingComment: boolean;
  /** Pure editor viewport frames on the board (x, y, width, height, title). */
  frames: BoardFrame[];
  activeFrameId: string | null;
};

export const initialCanvasState: CanvasState = {
  size: { width: 1280, height: 800 },
  hasMeasuredSize: false,
  transform: DEFAULT_TRANSFORM,
  pendingFit: { kind: 'all' },
  placingComment: false,
  frames: [],
  activeFrameId: null,
};
