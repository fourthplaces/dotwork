import { memo, useCallback, useRef } from 'react';
import type { MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from 'react';
import type { BoardCanvasItem } from '@dotwork/stage-protocol';

export type CanvasBoardLayerProps = {
  canvases: BoardCanvasItem[];
  activeCanvasId: string;
  /** Prefer `getZoom` so panning/zooming never re-renders board cards. */
  getZoom?: () => number;
  zoom?: number;
  onSelectCanvas: (canvasId: string) => void;
  onMoveCanvas: (canvasId: string, x: number, y: number) => void;
  onSurfaceElement: (surfaceId: string, el: HTMLElement | null) => void;
  onSurfaceClick?: (canvasId: string, normPoint: { x: number; y: number }, altKey: boolean) => void;
  onSurfaceDoubleClick?: (canvasId: string, normPoint: { x: number; y: number }) => void;
  onSurfaceContextMenu?: (
    canvasId: string,
    normPoint: { x: number; y: number },
    clientPoint: { x: number; y: number },
  ) => void;
};

type DragSession = {
  canvasId: string;
  pointerId: number;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
};

export const CanvasBoardLayer = memo(function CanvasBoardLayer(props: CanvasBoardLayerProps) {
  const {
    canvases,
    activeCanvasId,
    getZoom,
    zoom,
    onSelectCanvas,
    onMoveCanvas,
    onSurfaceElement,
    onSurfaceClick,
    onSurfaceDoubleClick,
    onSurfaceContextMenu,
  } = props;
  const dragRef = useRef<DragSession | null>(null);
  const elMapRef = useRef(new Map<string, HTMLElement>());
  const onSurfaceElementRef = useRef(onSurfaceElement);
  onSurfaceElementRef.current = onSurfaceElement;
  const refCallbacksRef = useRef(new Map<string, (el: HTMLElement | null) => void>());

  const getSurfaceRef = useCallback((surfaceId: string) => {
    let fn = refCallbacksRef.current.get(surfaceId);
    if (!fn) {
      fn = (el: HTMLElement | null) => {
        const prev = elMapRef.current.get(surfaceId) ?? null;
        if (prev === el) return;
        if (el) {
          elMapRef.current.set(surfaceId, el);
        } else {
          elMapRef.current.delete(surfaceId);
        }
        onSurfaceElementRef.current(surfaceId, el);
      };
      refCallbacksRef.current.set(surfaceId, fn);
    }
    return fn;
  }, []);

  const handleTitlePointerDown = (
    ev: ReactPointerEvent<HTMLDivElement>,
    item: BoardCanvasItem,
  ) => {
    if (ev.button !== 0) return;
    ev.stopPropagation();
    onSelectCanvas(item.id);
    ev.currentTarget.setPointerCapture(ev.pointerId);
    dragRef.current = {
      canvasId: item.id,
      pointerId: ev.pointerId,
      startClientX: ev.clientX,
      startClientY: ev.clientY,
      originX: item.x,
      originY: item.y,
    };
  };

  const handleTitlePointerMove = (ev: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== ev.pointerId) return;
    ev.stopPropagation();
    const scale = Math.max(0.05, (getZoom ? getZoom() : zoom) || 1);
    const nextX = drag.originX + (ev.clientX - drag.startClientX) / scale;
    const nextY = drag.originY + (ev.clientY - drag.startClientY) / scale;
    onMoveCanvas(drag.canvasId, Math.round(nextX), Math.round(nextY));
  };

  const handleTitlePointerUp = (ev: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== ev.pointerId) return;
    if (ev.currentTarget.hasPointerCapture(ev.pointerId)) {
      ev.currentTarget.releasePointerCapture(ev.pointerId);
    }
    dragRef.current = null;
  };

  const handleBodyClick = (ev: ReactMouseEvent<HTMLDivElement>, item: BoardCanvasItem) => {
    if (!onSurfaceClick) return;
    const rect = ev.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = (ev.clientX - rect.left) / rect.width;
    const ny = (ev.clientY - rect.top) / rect.height;
    onSurfaceClick(item.id, { x: nx, y: ny }, ev.altKey);
  };

  const handleBodyDoubleClick = (ev: ReactMouseEvent<HTMLDivElement>, item: BoardCanvasItem) => {
    if (!onSurfaceDoubleClick) return;
    ev.stopPropagation();
    const rect = ev.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = (ev.clientX - rect.left) / rect.width;
    const ny = (ev.clientY - rect.top) / rect.height;
    onSurfaceDoubleClick(item.id, { x: nx, y: ny });
  };

  const handleBodyContextMenu = (ev: ReactMouseEvent<HTMLDivElement>, item: BoardCanvasItem) => {
    if (!onSurfaceContextMenu) return;
    ev.preventDefault();
    ev.stopPropagation();
    const rect = ev.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = (ev.clientX - rect.left) / rect.width;
    const ny = (ev.clientY - rect.top) / rect.height;
    onSurfaceContextMenu(item.id, { x: nx, y: ny }, { x: ev.clientX, y: ev.clientY });
  };

  return (
    <div className="dw-board-layer" data-testid="canvas-board-layer">
      {canvases.map((item) => {
        const active = item.id === activeCanvasId;
        return (
          <div
            key={item.id}
            className={`dw-board-card${active ? ' dw-board-card--active' : ''}`}
            data-testid={`board-card-${item.id}`}
            data-active={active ? 'true' : 'false'}
            style={{
              left: `${item.x}px`,
              top: `${item.y}px`,
              width: `${item.width}px`,
              height: `${item.height}px`,
            }}
            onPointerDown={(ev) => {
              ev.stopPropagation();
              if (!active) onSelectCanvas(item.id);
            }}
            onClick={(ev) => {
              ev.stopPropagation();
            }}
          >
            <div
              className="dw-board-card-head"
              data-testid={`board-drag-${item.id}`}
              title="Drag to reposition canvas"
              onPointerDown={(ev) => handleTitlePointerDown(ev, item)}
              onPointerMove={handleTitlePointerMove}
              onPointerUp={handleTitlePointerUp}
              onPointerCancel={handleTitlePointerUp}
            >
              <span className="dw-board-card-title">{item.title}</span>
              <span className="dw-board-card-dim">
                {item.width}×{item.height}
              </span>
            </div>
            <div
              className="dw-board-card-body"
              style={{ width: `${item.width}px`, height: `${item.height}px` }}
              onClick={(ev) => handleBodyClick(ev, item)}
              onDoubleClick={(ev) => handleBodyDoubleClick(ev, item)}
              onContextMenu={(ev) => handleBodyContextMenu(ev, item)}
            >
              <div
                className="dw-board-card-surface"
                style={{ width: '100%', height: '100%' }}
                ref={getSurfaceRef(item.id)}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
});
