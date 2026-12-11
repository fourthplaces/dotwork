import { memo } from 'react';
import type { OverlayPrimitive, OverlayTone, Size, Transform } from '@dotwork/stage-protocol';

const TONE_STYLES: Record<
  OverlayTone,
  { stroke: string; fill: string; chipBg: string; chipInk: string }
> = {
  selection: {
    stroke: '#38bdf8',
    fill: 'rgba(56, 189, 248, 0.05)',
    chipBg: '#38bdf8',
    chipInk: '#06131c',
  },
  hover: {
    stroke: 'rgba(56, 189, 248, 0.85)',
    fill: 'rgba(56, 189, 248, 0.06)',
    chipBg: 'var(--dw-panel-strong, rgba(14, 18, 28, 0.92))',
    chipInk: 'var(--dw-ink, #bae6fd)',
  },
  component: {
    stroke: '#a78bfa',
    fill: 'rgba(167, 139, 250, 0.08)',
    chipBg: '#8b5cf6',
    chipInk: '#ffffff',
  },
  slot: {
    stroke: '#34d399',
    fill: 'rgba(52, 211, 153, 0.14)',
    chipBg: '#10b981',
    chipInk: '#031c13',
  },
  drop: {
    stroke: '#22d3ee',
    fill: 'rgba(34, 211, 238, 0.14)',
    chipBg: '#06b6d4',
    chipInk: '#03191e',
  },
  measurement: {
    stroke: '#fb7185',
    fill: 'none',
    chipBg: '#f43f5e',
    chipInk: '#ffffff',
  },
  padding: {
    stroke: 'rgba(52, 211, 153, 0.45)',
    fill: 'rgba(52, 211, 153, 0.16)',
    chipBg: '#059669',
    chipInk: '#ecfdf5',
  },
  margin: {
    stroke: 'rgba(251, 191, 36, 0.45)',
    fill: 'rgba(251, 191, 36, 0.16)',
    chipBg: '#d97706',
    chipInk: '#fffbeb',
  },
};

function toScreenX(x: number, transform: Transform): number {
  return x * transform.z + transform.x;
}

function toScreenY(y: number, transform: Transform): number {
  return y * transform.z + transform.y;
}

function OverlayRendererInner(props: {
  overlays: readonly OverlayPrimitive[];
  transform: Transform;
  stageSize: Size;
}) {
  const { overlays, transform, stageSize } = props;
  if (overlays.length === 0) return null;

  return (
    <div className="dw-overlay-primitives" aria-hidden="true">
      <svg className="dw-overlay-svg" width="100%" height="100%">
        {overlays.map((ov) => {
          const style = TONE_STYLES[ov.tone] ?? TONE_STYLES.hover;
          const dash = ov.dashed ? '5 4' : undefined;
          switch (ov.shape.kind) {
            case 'rect': {
              const x = toScreenX(ov.shape.box.x, transform);
              const y = toScreenY(ov.shape.box.y, transform);
              const w = Math.max(0, ov.shape.box.width * transform.z);
              const h = Math.max(0, ov.shape.box.height * transform.z);
              return (
                <rect
                  key={ov.id}
                  x={x}
                  y={y}
                  width={w}
                  height={h}
                  fill={style.fill}
                  stroke={style.stroke}
                  strokeWidth={ov.tone === 'drop' || ov.tone === 'slot' ? 1.75 : 1.25}
                  strokeDasharray={dash}
                  rx={ov.tone === 'slot' || ov.tone === 'drop' ? 4 : 1.5}
                />
              );
            }
            case 'quad': {
              const pts = ov.shape.points
                .map((p) => `${toScreenX(p.x, transform)},${toScreenY(p.y, transform)}`)
                .join(' ');
              return (
                <polygon
                  key={ov.id}
                  points={pts}
                  fill={style.fill}
                  stroke={style.stroke}
                  strokeWidth={1.5}
                  strokeDasharray={dash}
                />
              );
            }
            case 'polyline': {
              const pts = ov.shape.points
                .map((p) => `${toScreenX(p.x, transform)},${toScreenY(p.y, transform)}`)
                .join(' ');
              const strokeW = ov.tone === 'drop' ? 2.5 : 1.35;
              const p0 = ov.shape.points[0];
              const p1 = ov.shape.points[ov.shape.points.length - 1];
              return (
                <g key={ov.id}>
                  {ov.shape.closed ? (
                    <polygon
                      points={pts}
                      fill={style.fill}
                      stroke={style.stroke}
                      strokeWidth={strokeW}
                      strokeDasharray={dash}
                    />
                  ) : (
                    <polyline
                      points={pts}
                      fill="none"
                      stroke={style.stroke}
                      strokeWidth={strokeW}
                      strokeLinecap="round"
                      strokeDasharray={dash}
                    />
                  )}
                  {ov.tone === 'drop' && p0 && p1 ? (
                    <>
                      <circle cx={toScreenX(p0.x, transform)} cy={toScreenY(p0.y, transform)} r={3.5} fill={style.stroke} />
                      <circle cx={toScreenX(p1.x, transform)} cy={toScreenY(p1.y, transform)} r={3.5} fill={style.stroke} />
                    </>
                  ) : null}
                </g>
              );
            }
            case 'point': {
              const cx = toScreenX(ov.shape.x, transform);
              const cy = toScreenY(ov.shape.y, transform);
              const r = ov.shape.radius ?? 10;
              return (
                <g key={ov.id}>
                  <circle
                    cx={cx}
                    cy={cy}
                    r={r}
                    fill={style.fill}
                    stroke={style.stroke}
                    strokeWidth={1.75}
                    strokeDasharray={dash}
                  />
                  <circle cx={cx} cy={cy} r={3} fill={style.stroke} />
                </g>
              );
            }
            case 'fullSurface': {
              const x = toScreenX(0, transform);
              const y = toScreenY(0, transform);
              const w = Math.max(0, stageSize.width * transform.z);
              const h = Math.max(0, stageSize.height * transform.z);
              return (
                <rect
                  key={ov.id}
                  x={x}
                  y={y}
                  width={w}
                  height={h}
                  fill={style.fill}
                  stroke={style.stroke}
                  strokeWidth={2}
                  strokeDasharray={dash}
                  rx={6}
                />
              );
            }
          }
        })}
      </svg>

      {overlays.map((ov) => {
        if (!ov.label) return null;
        const style = TONE_STYLES[ov.tone] ?? TONE_STYLES.hover;
        let left = 0;
        let top = 0;
        let centered = false;

        if (ov.shape.kind === 'rect') {
          if (ov.tone === 'padding' || ov.tone === 'margin') {
            if (ov.shape.box.width * transform.z < 18 && ov.shape.box.height * transform.z < 14) {
              return null;
            }
            left = toScreenX(ov.shape.box.x + ov.shape.box.width / 2, transform);
            top = toScreenY(ov.shape.box.y + ov.shape.box.height / 2, transform);
            centered = true;
          } else {
            left = toScreenX(ov.shape.box.x, transform);
            top = toScreenY(ov.shape.box.y, transform) - 20;
          }
        } else if (ov.shape.kind === 'quad') {
          left = toScreenX(ov.shape.points[0].x, transform);
          top = toScreenY(ov.shape.points[0].y, transform) - 20;
        } else if (ov.shape.kind === 'polyline' && ov.shape.points.length >= 2) {
          const a = ov.shape.points[0]!;
          const b = ov.shape.points[ov.shape.points.length - 1]!;
          left = toScreenX((a.x + b.x) / 2, transform);
          top = toScreenY((a.y + b.y) / 2, transform);
          centered = true;
        } else if (ov.shape.kind === 'point') {
          left = toScreenX(ov.shape.x, transform);
          top = toScreenY(ov.shape.y, transform) - (ov.shape.radius ?? 10) - 14;
          centered = true;
        } else if (ov.shape.kind === 'fullSurface') {
          left = toScreenX(8, transform);
          top = toScreenY(8, transform);
        }

        return (
          <span
            key={`lbl-${ov.id}`}
            className="dw-overlay-chip"
            style={{
              left: `${left}px`,
              top: `${top}px`,
              transform: centered ? 'translate(-50%, -50%)' : undefined,
              background: style.chipBg,
              color: style.chipInk,
            }}
          >
            {ov.label}
          </span>
        );
      })}
    </div>
  );
}

export const OverlayRenderer = memo(OverlayRendererInner);
