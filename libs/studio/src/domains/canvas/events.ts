import type { Box, Point, Size } from '@dotwork/stage-protocol';
import type { PendingCanvasFit } from './state.ts';

export type CanvasEvent =
  | { type: 'ui/canvasResized'; size: Size; viewportWidth?: number }
  | { type: 'ui/canvasClicked'; point: Point; altKey: boolean }
  | {
      type: 'ui/canvasPanned';
      delta: Point;
      mousePosition: Point;
      metaKey: boolean;
      ctrlKey: boolean;
      zoomFactor?: number;
    }
  | { type: 'ui/canvasZoomStepped'; direction: 'in' | 'out' }
  | { type: 'ui/canvasZoomReset' }
  | { type: 'ui/canvasCenterBox'; box: Box; fitZoom?: boolean }
  | { type: 'ui/canvasAutoFitRequested'; target?: PendingCanvasFit }
  | { type: 'ui/commentModeToggled' }
  | { type: 'canvas/targetFocused'; targetId: string; select?: boolean; instanceIndex?: number }
  | { type: 'canvas/transformSet'; transform: { x: number; y: number; z: number } };
