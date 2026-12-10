import type { Box, Point } from './geom.ts';

/**
 * Declarative canvas pointer interaction statechart (`T4`).
 *
 * Consolidates all mutually exclusive canvas pointer gestures (`idle`, `selecting`,
 * `dragging`, `resizing`, `marquee`, `panning`, `textEditing`, `drawing`, `dropHover`)
 * into one typed state machine so gesture transitions never conflict or leak across modes.
 */
export type CanvasToolMode =
  | 'idle'
  | 'selecting'
  | 'dragging'
  | 'resizing'
  | 'marquee'
  | 'panning'
  | 'textEditing'
  | 'drawing'
  | 'dropHover';

export type CanvasToolState =
  | { mode: 'idle' }
  | { mode: 'selecting'; pointerId: number; start: Point }
  | {
      mode: 'dragging';
      kind: 'frame' | 'element';
      id: string;
      label: string;
      box: Box;
      dxWorld: number;
      dyWorld: number;
    }
  | {
      mode: 'resizing';
      id: string;
      handle: string;
      startBox: Box;
      currentBox: Box;
    }
  | {
      mode: 'marquee';
      start: Point;
      current: Point;
      additive?: boolean;
      deep?: boolean;
      spaceHeld?: boolean;
    }
  | { mode: 'panning'; start: Point }
  | { mode: 'textEditing'; id: string; text: string; box: Box }
  | { mode: 'drawing'; toolId: string; points: ReadonlyArray<readonly [number, number]> }
  | { mode: 'dropHover'; targetId: string | null };

export type CanvasToolEvent =
  | { type: 'selectDown'; pointerId: number; point: Point }
  | { type: 'selectUp' }
  | { type: 'panStart'; point: Point }
  | { type: 'panEnd' }
  | { type: 'dragStart'; kind: 'frame' | 'element'; id: string; label: string; box: Box }
  | { type: 'dragMove'; dxWorld: number; dyWorld: number }
  | { type: 'dragEnd' }
  | { type: 'resizeStart'; id: string; handle: string; box: Box }
  | { type: 'resizeMove'; box: Box }
  | { type: 'resizeEnd' }
  | { type: 'marqueeStart'; point: Point; additive?: boolean; deep?: boolean }
  | {
      type: 'marqueeMove';
      point: Point;
      start?: Point;
      additive?: boolean;
      deep?: boolean;
      spaceHeld?: boolean;
    }
  | { type: 'marqueeEnd' }
  | { type: 'textEditStart'; id: string; text: string; box: Box }
  | { type: 'textEditEnd' }
  | { type: 'drawStart'; toolId: string; point: readonly [number, number] }
  | { type: 'drawMove'; point: readonly [number, number] }
  | { type: 'drawEnd' }
  | { type: 'dropEnter'; targetId: string | null }
  | { type: 'dropMove'; targetId: string | null }
  | { type: 'dropEnd' }
  | { type: 'cancel' };

export const IDLE_CANVAS_TOOL_STATE: CanvasToolState = { mode: 'idle' };

/** Pure statechart transition table enforcing mutually exclusive canvas gesture ownership. */
export function transitionCanvasToolState(
  state: CanvasToolState,
  event: CanvasToolEvent,
): CanvasToolState {
  if (event.type === 'cancel') {
    return state.mode === 'idle' ? state : IDLE_CANVAS_TOOL_STATE;
  }

  switch (event.type) {
    case 'panStart':
      if (state.mode === 'idle' || state.mode === 'selecting') {
        return { mode: 'panning', start: event.point };
      }
      return state;

    case 'panEnd':
      return state.mode === 'panning' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'selectDown':
      if (state.mode === 'idle') {
        return { mode: 'selecting', pointerId: event.pointerId, start: event.point };
      }
      return state;

    case 'selectUp':
      return state.mode === 'selecting' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'dragStart':
      if (state.mode === 'idle' || state.mode === 'selecting') {
        return {
          mode: 'dragging',
          kind: event.kind,
          id: event.id,
          label: event.label,
          box: event.box,
          dxWorld: 0,
          dyWorld: 0,
        };
      }
      return state;

    case 'dragMove':
      if (state.mode === 'dragging') {
        return { ...state, dxWorld: event.dxWorld, dyWorld: event.dyWorld };
      }
      return state;

    case 'dragEnd':
      return state.mode === 'dragging' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'resizeStart':
      if (state.mode === 'idle' || state.mode === 'selecting') {
        return {
          mode: 'resizing',
          id: event.id,
          handle: event.handle,
          startBox: event.box,
          currentBox: event.box,
        };
      }
      return state;

    case 'resizeMove':
      if (state.mode === 'resizing') {
        return { ...state, currentBox: event.box };
      }
      return state;

    case 'resizeEnd':
      return state.mode === 'resizing' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'marqueeStart':
      if (state.mode === 'idle' || state.mode === 'selecting') {
        return {
          mode: 'marquee',
          start: event.point,
          current: event.point,
          additive: event.additive,
          deep: event.deep,
          spaceHeld: false,
        };
      }
      return state;

    case 'marqueeMove':
      if (state.mode === 'marquee') {
        return {
          ...state,
          start: event.start ?? state.start,
          current: event.point,
          additive: event.additive ?? state.additive,
          deep: event.deep ?? state.deep,
          spaceHeld: event.spaceHeld ?? state.spaceHeld,
        };
      }
      return state;

    case 'marqueeEnd':
      return state.mode === 'marquee' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'textEditStart':
      if (state.mode !== 'panning') {
        return { mode: 'textEditing', id: event.id, text: event.text, box: event.box };
      }
      return state;

    case 'textEditEnd':
      return state.mode === 'textEditing' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'drawStart':
      if (state.mode === 'idle' || state.mode === 'selecting') {
        return { mode: 'drawing', toolId: event.toolId, points: [event.point] };
      }
      return state;

    case 'drawMove':
      if (state.mode === 'drawing') {
        return { ...state, points: [...state.points, event.point] };
      }
      return state;

    case 'drawEnd':
      return state.mode === 'drawing' ? IDLE_CANVAS_TOOL_STATE : state;

    case 'dropEnter':
      if (state.mode === 'idle' || state.mode === 'dropHover') {
        return { mode: 'dropHover', targetId: event.targetId };
      }
      return state;

    case 'dropMove':
      if (state.mode === 'dropHover') {
        return state.targetId === event.targetId
          ? state
          : { mode: 'dropHover', targetId: event.targetId };
      }
      return state;

    case 'dropEnd':
      return state.mode === 'dropHover' ? IDLE_CANVAS_TOOL_STATE : state;
  }
}

/** True only when live hover hit-testing should run without interfering with an active gesture. */
export function allowsCanvasHover(state: CanvasToolState): boolean {
  return state.mode === 'idle' || state.mode === 'selecting';
}
