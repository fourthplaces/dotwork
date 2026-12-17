import { memo, useMemo, useRef } from 'react';
import type { Box, Point, Size, Transform } from '@dotwork/stage-protocol';

export type CanvasMinimapFrame = {
  id: string;
  label?: string;
  box: Box;
  selected?: boolean;
};

export type CanvasMinimapProps = {
  frames: readonly CanvasMinimapFrame[];
  transform: Transform;
  stageSize: Size;
  leftInset?: number;
  rightInset?: number;
  /** Layout mode: docked full-width card in the right rail (`panel`) or corner card when rail is collapsed (`floating`). */
  variant?: 'panel' | 'floating';
  /** Card width in pixels (matches `rightPanelWidth` when docked). */
  width?: number;
  /** Card height in pixels. */
  height?: number;
  onNavigate: (worldCenter: Point) => void;
  onFitAll?: () => void;
};

export const CanvasMinimap = memo(function CanvasMinimap(props: CanvasMinimapProps) {
  const draggingRef = useRef(false);
  const { frames, transform, stageSize } = props;

  const variant = props.variant ?? 'panel';
  const mapW = Math.max(120, Math.round(props.width ?? (variant === 'panel' ? 280 : 184)));
  const mapH = Math.max(72, Math.round(props.height ?? (variant === 'panel' ? 116 : 104)));
  const pad = variant === 'panel' ? 12 : 10;

  const layout = useMemo(() => {
    if (frames.length === 0) return null;
    let minX = Number.POSITIVE_INFINITY;
    let minY = Number.POSITIVE_INFINITY;
    let maxX = Number.NEGATIVE_INFINITY;
    let maxY = Number.NEGATIVE_INFINITY;
    for (const f of frames) {
      if (f.box.width <= 0 || f.box.height <= 0) continue;
      minX = Math.min(minX, f.box.x);
      minY = Math.min(minY, f.box.y);
      maxX = Math.max(maxX, f.box.x + f.box.width);
      maxY = Math.max(maxY, f.box.y + f.box.height);
    }
    if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) {
      return null;
    }

    const contentW = Math.max(1, maxX - minX);
    const contentH = Math.max(1, maxY - minY);
    const innerW = mapW - pad * 2;
    const innerH = mapH - pad * 2;
    const scale = Math.min(innerW / contentW, innerH / contentH);
    const offX = pad + (innerW - contentW * scale) / 2;
    const offY = pad + (innerH - contentH * scale) / 2;

    const frameRects = frames.map((f) => {
      if (f.box.width <= 0 || f.box.height <= 0) return null;
      const x = offX + (f.box.x - minX) * scale;
      const y = offY + (f.box.y - minY) * scale;
      const w = Math.max(3, f.box.width * scale);
      const h = Math.max(3, f.box.height * scale);
      return (
        <rect
          key={f.id}
          className={
            f.selected
              ? 'dw-canvas-minimap-frame dw-canvas-minimap-frame--selected'
              : 'dw-canvas-minimap-frame'
          }
          x={x}
          y={y}
          width={w}
          height={h}
          rx={2}
          ry={2}
        />
      );
    });

    return { minX, minY, scale, offX, offY, frameRects };
  }, [frames, mapW, mapH, pad]);

  if (!layout || stageSize.width <= 0 || stageSize.height <= 0) {
    return null;
  }

  const { minX, minY, scale, offX, offY, frameRects } = layout;
  const toMapX = (wx: number) => offX + (wx - minX) * scale;
  const toMapY = (wy: number) => offY + (wy - minY) * scale;
  const toWorldX = (mx: number) => minX + (mx - offX) / scale;
  const toWorldY = (my: number) => minY + (my - offY) / scale;

  const z = Math.max(0.05, transform.z || 1);
  const leftInset = props.leftInset ?? 0;
  const rightInset = props.rightInset ?? 0;
  const visLeft = leftInset;
  const visRight = Math.max(visLeft + 80, stageSize.width - rightInset);
  const vpWorldX = (visLeft - transform.x) / z;
  const vpWorldY = -transform.y / z;
  const vpWorldW = (visRight - visLeft) / z;
  const vpWorldH = stageSize.height / z;

  const rawVpX = toMapX(vpWorldX);
  const rawVpY = toMapY(vpWorldY);
  const rawVpW = vpWorldW * scale;
  const rawVpH = vpWorldH * scale;
  const vpW = Math.max(10, rawVpW);
  const vpH = Math.max(8, rawVpH);
  const vpX = rawVpX - (vpW - rawVpW) / 2;
  const vpY = rawVpY - (vpH - rawVpH) / 2;

  const navigateFromEvent = (e: React.PointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const mx = ((e.clientX - rect.left) / rect.width) * mapW;
    const my = ((e.clientY - rect.top) / rect.height) * mapH;
    props.onNavigate({ x: toWorldX(mx), y: toWorldY(my) });
  };

  return (
    <div
      className={`dw-canvas-minimap dw-canvas-minimap--${variant}`}
      data-testid="canvas-minimap"
      data-minimap-variant={variant}
      role="region"
      aria-label="Canvas minimap — click or drag to pan, double-click to fit"
      title="Click or drag to pan · Double-click to fit"
      style={{
        width: mapW,
        height: mapH,
      }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        e.preventDefault();
        draggingRef.current = true;
        try {
          e.currentTarget.setPointerCapture(e.pointerId);
        } catch {
          // Synthetic events in tests may not support pointer capture.
        }
        navigateFromEvent(e);
      }}
      onPointerMove={(e) => {
        if (!draggingRef.current) return;
        e.stopPropagation();
        navigateFromEvent(e);
      }}
      onPointerUp={(e) => {
        if (!draggingRef.current) return;
        e.stopPropagation();
        draggingRef.current = false;
        try {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            e.currentTarget.releasePointerCapture(e.pointerId);
          }
        } catch {
          // Ignore synthetic pointer capture errors.
        }
      }}
      onPointerCancel={() => {
        draggingRef.current = false;
      }}
      onDoubleClick={(e) => {
        e.stopPropagation();
        props.onFitAll?.();
      }}
      onWheel={(e) => {
        e.stopPropagation();
      }}
    >
      <svg
        className="dw-canvas-minimap-svg"
        width={mapW}
        height={mapH}
        viewBox={`0 0 ${mapW} ${mapH}`}
        aria-hidden="true"
      >
        {frameRects}
        <rect
          className="dw-canvas-minimap-viewport"
          data-testid="canvas-minimap-viewport"
          x={vpX}
          y={vpY}
          width={vpW}
          height={vpH}
          rx={2.5}
          ry={2.5}
        />
      </svg>
    </div>
  );
});
