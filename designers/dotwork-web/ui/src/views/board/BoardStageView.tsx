import { useCallback, useRef } from 'react';
import type { CSSProperties, PointerEvent as ReactPointerEvent, ReactNode } from 'react';
import type { Transform } from '@dotwork/stage-protocol';
import { normalizeWheel } from '../stage/normalizeWheel.ts';
import type { StageWheelPayload } from '../stage/StageShell.tsx';

/** One canvas on a LayerThing board, at its board geometry. */
export type BoardCanvasCard = {
  id: string;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  selected: boolean;
  /** Spawned by Claude and not yet looked at. */
  isNew: boolean;
  status: 'loading' | 'ready' | 'failed';
  error: string | null;
  /** A web render module draws this look; otherwise a placeholder names the look. */
  live: boolean;
  artwork: 'idle' | 'ready' | 'failed';
  artworkError: string | null;
  lookLabel: string | null;
  thumbnailUrl: string | null;
};

export type BoardStageViewProps = {
  transform: Transform;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  canvases: BoardCanvasCard[];
  loading?: string | null;
  empty?: ReactNode;
  chrome?: ReactNode;
  drawer?: ReactNode;
  onStageElement?: (el: HTMLDivElement | null) => void;
  onWheel: (payload: StageWheelPayload) => void;
  onPan: (dx: number, dy: number) => void;
  onSelectCanvas: (canvasId: string) => void;
  onMoveCanvas: (canvasId: string, x: number, y: number, done: boolean) => void;
  onCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
};

type Drag =
  | { kind: 'canvas'; canvasId: string; pointerId: number; sx: number; sy: number; ox: number; oy: number; moved: boolean }
  | { kind: 'pan'; pointerId: number; lx: number; ly: number };

export function useStableCanvasRefs(onCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void) {
  const cbRef = useRef(onCanvasElement);
  cbRef.current = onCanvasElement;
  const refs = useRef(new Map<string, (el: HTMLCanvasElement | null) => void>());
  return useCallback((canvasId: string) => {
    let fn = refs.current.get(canvasId);
    if (!fn) {
      fn = (el: HTMLCanvasElement | null) => cbRef.current(canvasId, el);
      refs.current.set(canvasId, fn);
    }
    return fn;
  }, []);
}

/** Wheel pan/zoom on a stage element, reported in stage coordinates. */
export function useStageWheel(onWheel: (payload: StageWheelPayload) => void) {
  const elRef = useRef<HTMLDivElement | null>(null);
  const onWheelRef = useRef(onWheel);
  onWheelRef.current = onWheel;
  const listenerRef = useRef<((ev: WheelEvent) => void) | null>(null);
  return useCallback((el: HTMLDivElement | null) => {
    if (elRef.current && listenerRef.current) {
      elRef.current.removeEventListener('wheel', listenerRef.current);
    }
    elRef.current = el;
    if (!el) return;
    const handle = (ev: WheelEvent) => {
      if ((ev.target as HTMLElement | null)?.closest?.('[data-wheel-scroll]')) return;
      ev.preventDefault();
      const { pixelX, pixelY } = normalizeWheel(ev);
      const rect = el.getBoundingClientRect();
      onWheelRef.current({
        delta: { x: pixelX, y: pixelY },
        mousePosition: { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
        metaKey: ev.metaKey,
        ctrlKey: ev.ctrlKey,
      });
    };
    listenerRef.current = handle;
    el.addEventListener('wheel', handle, { passive: false });
  }, []);
}

function statusLabel(c: BoardCanvasCard): { text: string; tone: 'ok' | 'busy' | 'bad' } | null {
  if (c.status === 'failed') return { text: 'Failed', tone: 'bad' };
  if (c.status === 'loading') return { text: 'Loading', tone: 'busy' };
  if (c.live && c.artwork === 'failed') return { text: 'Not drawn', tone: 'bad' };
  return null;
}

export function BoardStageView(props: BoardStageViewProps) {
  const { transform, canvases } = props;
  const z = transform.z > 0 ? transform.z : 1;
  const dragRef = useRef<Drag | null>(null);
  const canvasRef = useStableCanvasRefs(props.onCanvasElement);
  const wheelRef = useStageWheel(props.onWheel);
  const onStageElementRef = useRef(props.onStageElement);
  onStageElementRef.current = props.onStageElement;
  const shellRef = useCallback(
    (el: HTMLDivElement | null) => {
      wheelRef(el);
      onStageElementRef.current?.(el);
    },
    [wheelRef],
  );
  const layerStyle = {
    transform: `translate(${transform.x}px, ${transform.y}px) scale(${z})`,
    transformOrigin: 'top left',
    '--dw-board-px': `${1 / z}px`,
  } as CSSProperties;

  const onShellPointerDown = (ev: ReactPointerEvent<HTMLDivElement>) => {
    if (ev.button !== 0 && ev.button !== 1) return;
    const target = ev.target as HTMLElement;
    if (target.closest('.dw-board-card') || target.closest('[data-board-chrome]')) return;
    ev.currentTarget.setPointerCapture(ev.pointerId);
    dragRef.current = { kind: 'pan', pointerId: ev.pointerId, lx: ev.clientX, ly: ev.clientY };
  };

  const onShellPointerMove = (ev: ReactPointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== ev.pointerId) return;
    if (d.kind === 'pan') {
      const dx = ev.clientX - d.lx;
      const dy = ev.clientY - d.ly;
      d.lx = ev.clientX;
      d.ly = ev.clientY;
      if (dx !== 0 || dy !== 0) props.onPan(dx, dy);
    } else {
      const nx = Math.round(d.ox + (ev.clientX - d.sx) / z);
      const ny = Math.round(d.oy + (ev.clientY - d.sy) / z);
      if (!d.moved && Math.abs(ev.clientX - d.sx) + Math.abs(ev.clientY - d.sy) < 3) return;
      d.moved = true;
      props.onMoveCanvas(d.canvasId, nx, ny, false);
    }
  };

  const endDrag = (ev: ReactPointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== ev.pointerId) return;
    if (ev.currentTarget.hasPointerCapture(ev.pointerId)) ev.currentTarget.releasePointerCapture(ev.pointerId);
    dragRef.current = null;
    if (d.kind === 'canvas' && d.moved) {
      const nx = Math.round(d.ox + (ev.clientX - d.sx) / z);
      const ny = Math.round(d.oy + (ev.clientY - d.sy) / z);
      props.onMoveCanvas(d.canvasId, nx, ny, true);
    }
  };

  const startCanvasDrag = (ev: ReactPointerEvent<HTMLDivElement>, c: BoardCanvasCard) => {
    if (ev.button !== 0) return;
    ev.stopPropagation();
    props.onSelectCanvas(c.id);
    const shell = (ev.currentTarget as HTMLElement).closest('.dw-stage-shell') as HTMLDivElement | null;
    shell?.setPointerCapture(ev.pointerId);
    dragRef.current = {
      kind: 'canvas',
      canvasId: c.id,
      pointerId: ev.pointerId,
      sx: ev.clientX,
      sy: ev.clientY,
      ox: c.x,
      oy: c.y,
      moved: false,
    };
  };

  return (
    <div
      ref={shellRef}
      className="dw-stage-shell dw-board-shell"
      data-testid="board-stage"
      data-left-open={props.leftPanelOpen ? 'true' : 'false'}
      data-right-open={props.rightPanelOpen ? 'true' : 'false'}
      onPointerDown={onShellPointerDown}
      onPointerMove={onShellPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
    >
      <div className="dw-board-stage" style={layerStyle}>
        <div className="dw-board-layer" data-testid="board-canvases">
          {canvases.map((c) => {
            const status = statusLabel(c);
            return (
              <div
                key={c.id}
                className={`dw-board-card dw-lt-card${c.selected ? ' dw-board-card--active' : ''}`}
                data-testid={`board-canvas-${c.id}`}
                data-status={c.status}
                data-artwork={c.live ? c.artwork : 'placeholder'}
                style={{ left: c.x, top: c.y, width: c.width, height: c.height }}
                onPointerDown={(ev) => {
                  if (ev.button !== 0) return;
                  ev.stopPropagation();
                  if (!c.selected) props.onSelectCanvas(c.id);
                }}
              >
                <div
                  className="dw-board-card-head dw-lt-card-head"
                  style={{ width: c.width * z, transform: `scale(${1 / z})` }}
                  title="Drag to move this canvas"
                  data-testid={`board-drag-${c.id}`}
                  onPointerDown={(ev) => startCanvasDrag(ev, c)}
                >
                  <span className="dw-board-card-title">{c.title}</span>
                  {c.isNew ? (
                    <span className="dw-lt-badge dw-lt-badge--new" title="Spawned by Claude">
                      New by Claude
                    </span>
                  ) : null}
                  {status ? (
                    <span className={`dw-lt-badge dw-lt-badge--${status.tone}`}>{status.text}</span>
                  ) : null}
                  <span className="dw-board-card-dim">
                    {c.width}×{c.height}
                  </span>
                </div>
                <div
                  className="dw-board-card-body dw-lt-card-body"
                  style={{
                    width: c.width,
                    height: c.height,
                    backgroundImage: c.thumbnailUrl && c.artwork !== 'ready' ? `url(${c.thumbnailUrl})` : undefined,
                  }}
                >
                  {c.live ? <canvas ref={canvasRef(c.id)} data-testid={`board-art-${c.id}`} /> : null}
                  {!c.live || c.status === 'failed' || c.artwork === 'failed' ? (
                    <div className="dw-lt-placeholder" style={{ transform: `scale(${Math.min(1 / z, 6)})` }}>
                      <span className="dw-lt-placeholder-title">{c.lookLabel ?? c.title}</span>
                      <span className="dw-lt-placeholder-sub">
                        {c.status === 'failed'
                          ? (c.error ?? 'This canvas failed to load.')
                          : c.artwork === 'failed'
                            ? (c.artworkError ?? 'The web renderer could not draw this look.')
                            : 'Drawn by LayerThing. No web renderer for this look yet.'}
                      </span>
                    </div>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      </div>
      {props.loading ? (
        <div className="dw-lt-stage-note" data-testid="board-loading">
          {props.loading}
        </div>
      ) : canvases.length === 0 && props.empty ? (
        <div className="dw-lt-stage-note">{props.empty}</div>
      ) : null}
      {props.drawer}
      {props.chrome}
    </div>
  );
}
