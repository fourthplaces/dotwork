import { memo } from 'react';
import type { Transform } from '@dotwork/stage-protocol';

export type StageDoodleStroke = {
  id: string;
  kind: 'stroke' | 'arrow' | 'callout';
  authorName: string;
  color: string;
  width: number;
  points: Array<[number, number]>;
  pointTimesMs?: number[];
  durationMs?: number | null;
  targetLabel?: string | null;
  label?: string | null;
};

/** Smooth quadratic midpoint SVG path so hand-drawn ink lines stay faithful and crisp. */
export function buildSmoothInkPath(pts: Array<[number, number]>): string {
  if (pts.length === 0) return '';
  if (pts.length === 1) return `M ${pts[0]![0]} ${pts[0]![1]}`;
  if (pts.length === 2) {
    return `M ${pts[0]![0]} ${pts[0]![1]} L ${pts[1]![0]} ${pts[1]![1]}`;
  }
  let d = `M ${pts[0]![0]} ${pts[0]![1]}`;
  for (let i = 1; i < pts.length - 1; i += 1) {
    const cx = pts[i]![0];
    const cy = pts[i]![1];
    const nx = pts[i + 1]![0];
    const ny = pts[i + 1]![1];
    const mx = (cx + nx) / 2;
    const my = (cy + ny) / 2;
    d += ` Q ${cx} ${cy} ${mx} ${my}`;
  }
  const last = pts[pts.length - 1]!;
  d += ` L ${last[0]} ${last[1]}`;
  return d;
}

const worldPathCache = new WeakMap<Array<[number, number]>, string>();
function getCachedWorldInkPath(pts: Array<[number, number]>): string {
  const hit = worldPathCache.get(pts);
  if (hit !== undefined) return hit;
  const built = buildSmoothInkPath(pts);
  worldPathCache.set(pts, built);
  return built;
}

export type DoodleLayerProps = {
  strokes: StageDoodleStroke[];
  transform: Transform;
  visible: boolean;
  /** Gently lowers opacity after an AI turn fulfills the sketch so the new render shines cleanly. */
  dimmed?: boolean;
};

/**
 * Pure SVG overlay for freehand canvas doodles.
 * Renders every hand-drawn stroke in world space under a single `<g transform>` so 120Hz zoom/pan
 * never recomputes Bezier path strings.
 */
export const DoodleLayer = memo(function DoodleLayer(props: DoodleLayerProps) {
  if (!props.visible || props.strokes.length === 0) return null;
  const safeZ = props.transform.z > 0 ? props.transform.z : 1;
  const invZ = 1 / safeZ;

  return (
    <svg
      data-testid="multiplayer-doodle-layer"
      data-dimmed={props.dimmed ? 'true' : 'false'}
      style={{
        position: 'absolute',
        inset: 0,
        width: '100%',
        height: '100%',
        pointerEvents: 'none',
        zIndex: 24,
        opacity: props.dimmed ? 0.28 : 1,
        transition: 'opacity 220ms ease',
      }}
      aria-hidden="true"
    >
      <g transform={`translate(${props.transform.x}, ${props.transform.y}) scale(${safeZ})`}>
        {props.strokes.map((st) => {
          if (st.points.length === 0) return null;
          const smoothPath = getCachedWorldInkPath(st.points);
          const last = st.points[st.points.length - 1]!;
          const prev = st.points[Math.max(0, st.points.length - 2)]!;
          const angle = Math.atan2(last[1]! - prev[1]!, last[0]! - prev[0]!);
          const head = 12 * invZ;
          const ax1 = last[0]! - head * Math.cos(angle - Math.PI / 6);
          const ay1 = last[1]! - head * Math.sin(angle - Math.PI / 6);
          const ax2 = last[0]! - head * Math.cos(angle + Math.PI / 6);
          const ay2 = last[1]! - head * Math.sin(angle + Math.PI / 6);
          return (
            <g key={st.id}>
              <path
                d={smoothPath}
                fill="none"
                stroke={st.color}
                strokeWidth={Math.max(2, st.width)}
                vectorEffect="non-scaling-stroke"
                strokeLinecap="round"
                strokeLinejoin="round"
                strokeDasharray={st.kind === 'arrow' ? '8 5' : undefined}
              />
              {st.kind === 'arrow' && st.points.length >= 2 ? (
                <polygon
                  points={`${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`}
                  fill={st.color}
                />
              ) : null}
            </g>
          );
        })}
      </g>
    </svg>
  );
});
