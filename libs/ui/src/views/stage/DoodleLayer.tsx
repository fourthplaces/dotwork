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

/**
 * Pure helper: converts `[x, y]` points + relative `pointTimesMs` into SVG `<animateMotion>`
 * `keyPoints` and `keyTimes` (with a calm trailing pause beat) so the Ghost Bead replays the
 * user's exact hand-drawn speed, easing, and hesitations at 60fps with zero JS timers.
 */
export function buildTempoMotionKeyframes(
  screenPts: Array<[number, number]>,
  pointTimesMs: number[] | undefined,
  durationMs: number | null | undefined,
): { keyPoints: string; keyTimes: string; cycleSec: number; drawSec: number; pathLengthPx: number } | null {
  if (screenPts.length < 3) return null;
  const times =
    pointTimesMs && pointTimesMs.length === screenPts.length ? pointTimesMs : null;
  const rawDur =
    typeof durationMs === 'number' && Number.isFinite(durationMs) && durationMs > 0
      ? durationMs
      : times
        ? times[times.length - 1] ?? 0
        : 0;
  if (!times || rawDur < 80) return null;

  const cumDist: number[] = [0];
  let totalLen = 0;
  for (let i = 1; i < screenPts.length; i += 1) {
    const dx = screenPts[i]![0] - screenPts[i - 1]![0];
    const dy = screenPts[i]![1] - screenPts[i - 1]![1];
    totalLen += Math.hypot(dx, dy);
    cumDist.push(totalLen);
  }
  if (totalLen < 36) return null;

  const pauseMs = 550;
  const cycleMs = rawDur + pauseMs;
  // Downsample to at most 24 clean monotonic keyframes for lightweight SVG SMIL animation.
  const maxSamples = 24;
  const step = Math.max(1, Math.floor((screenPts.length - 1) / (maxSamples - 1)));
  const kPts: string[] = [];
  const kTimes: string[] = [];
  let prevT = -1;
  for (let i = 0; i < screenPts.length; i += step) {
    const idx = i;
    const p = Math.max(0, Math.min(1, cumDist[idx]! / totalLen));
    const t = Math.max(0, Math.min(rawDur / cycleMs, (times[idx] ?? 0) / cycleMs));
    if (t > prevT) {
      kPts.push(p.toFixed(3));
      kTimes.push(t.toFixed(3));
      prevT = t;
    }
  }
  const endT = Math.min(0.995, rawDur / cycleMs);
  if (prevT < endT - 0.002) {
    kPts.push('1');
    kTimes.push(endT.toFixed(3));
  }
  // Hold gently at the endpoint for the trailing pause beat before looping.
  kPts.push('1');
  kTimes.push('1');

  if (kPts.length < 2) return null;
  return {
    keyPoints: kPts.join(';'),
    keyTimes: kTimes.join(';'),
    cycleSec: Math.max(0.4, Math.round((cycleMs / 1000) * 100) / 100),
    drawSec: Math.round((rawDur / 1000) * 10) / 10,
    pathLengthPx: totalLen,
  };
}

/** Smooth quadratic midpoint SVG path so hand-drawn ink lines, arrows, and shapes stay faithful and crisp. */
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

export type DoodleLayerProps = {
  strokes: StageDoodleStroke[];
  transform: Transform;
  visible: boolean;
  /** Gently lowers opacity after an AI turn fulfills the sketch so the new render shines cleanly. */
  dimmed?: boolean;
};

/**
 * Pure SVG overlay for collaborative freehand doodles & explicit motion arrows.
 * Renders every freehand pen stroke faithfully as smooth continuous ink in world coordinates.
 */
export function DoodleLayer(props: DoodleLayerProps) {
  if (!props.visible || props.strokes.length === 0) return null;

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
      {props.strokes.map((st) => {
        if (st.points.length === 0) return null;
        const screenPts: Array<[number, number]> = st.points.map(([wx, wy]) => [
          wx * props.transform.z + props.transform.x,
          wy * props.transform.z + props.transform.y,
        ]);
        const smoothPath = buildSmoothInkPath(screenPts);
        const last = screenPts[screenPts.length - 1]!;
        const prev = screenPts[Math.max(0, screenPts.length - 2)]!;
        const angle = Math.atan2(last[1]! - prev[1]!, last[0]! - prev[0]!);
        const head = 12;
        const ax1 = last[0]! - head * Math.cos(angle - Math.PI / 6);
        const ay1 = last[1]! - head * Math.sin(angle - Math.PI / 6);
        const ax2 = last[0]! - head * Math.cos(angle + Math.PI / 6);
        const ay2 = last[1]! - head * Math.sin(angle + Math.PI / 6);
        const tempo = !props.dimmed
          ? buildTempoMotionKeyframes(screenPts, st.pointTimesMs, st.durationMs)
          : null;
        const start = screenPts[0]!;
        const badgeLabel = !props.dimmed
          ? [
              st.targetLabel ? `◇ ${st.targetLabel}` : null,
              tempo ? `${tempo.drawSec}s` : null,
            ]
              .filter(Boolean)
              .join(' · ')
          : '';
        return (
          <g key={st.id}>
            <path
              d={smoothPath}
              fill="none"
              stroke={st.color}
              strokeWidth={Math.max(2, st.width)}
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeDasharray={st.kind === 'arrow' ? '8 5' : undefined}
            />
            {st.kind === 'arrow' && screenPts.length >= 2 ? (
              <polygon
                points={`${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`}
                fill={st.color}
              />
            ) : null}
            {tempo ? (
              <circle
                data-testid="doodle-tempo-bead"
                r={3.5}
                fill="#ffffff"
                stroke={st.color}
                strokeWidth={1.6}
                opacity={0.92}
              >
                <animateMotion
                  path={smoothPath}
                  dur={`${tempo.cycleSec}s`}
                  repeatCount="indefinite"
                  calcMode="linear"
                  keyPoints={tempo.keyPoints}
                  keyTimes={tempo.keyTimes}
                />
              </circle>
            ) : null}
            {badgeLabel ? (
              <g
                data-testid="doodle-stroke-tag"
                transform={`translate(${Math.round(start[0]! + 6)}, ${Math.round(start[1]! - 12)})`}
              >
                <rect
                  x={-4}
                  y={-11}
                  width={Math.max(38, badgeLabel.length * 6.2 + 10)}
                  height={16}
                  rx={8}
                  fill="rgba(15, 23, 42, 0.82)"
                  stroke={st.color}
                  strokeWidth={0.8}
                />
                <text
                  x={2}
                  y={0}
                  fill="#f8fafc"
                  fontSize={9.5}
                  fontWeight={550}
                  fontFamily="Inter, -apple-system, sans-serif"
                >
                  {badgeLabel}
                </text>
              </g>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}
