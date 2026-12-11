import type { Point, Transform } from '@dotwork/stage-protocol';

export type LiveMarqueeState = {
  startSurface: Point;
  currentSurface: Point;
  additive: boolean;
  deep: boolean;
  spaceHeld: boolean;
};

export type MarqueeOverlayProps = {
  marquee: LiveMarqueeState | null;
  transform: Transform;
  selectedCount: number;
};

/**
 * Pure presentation overlay for the world-anchored rubber-band marquee selection box
 * and its subtle modifier / hit-count HUD pill. Zero side effects, zero store knowledge.
 */
export function MarqueeOverlay({ marquee, transform, selectedCount }: MarqueeOverlayProps) {
  if (!marquee) return null;

  const z = transform.z || 1;
  const sx = marquee.startSurface.x * z + transform.x;
  const sy = marquee.startSurface.y * z + transform.y;
  const cx = marquee.currentSurface.x * z + transform.x;
  const cy = marquee.currentSurface.y * z + transform.y;
  const left = Math.min(sx, cx);
  const top = Math.min(sy, cy);
  const width = Math.max(1, Math.abs(cx - sx));
  const height = Math.max(1, Math.abs(cy - sy));

  const modeTag = marquee.spaceHeld
    ? 'Move box'
    : marquee.deep
      ? '⌘ Deep'
      : marquee.additive
        ? '⇧ Add'
        : null;
  const hudText =
    modeTag && selectedCount > 0
      ? `${modeTag} · ${selectedCount}`
      : modeTag
        ? modeTag
        : selectedCount > 0
          ? `${selectedCount}`
          : null;

  return (
    <div
      data-testid="marquee-selection-box"
      aria-hidden="true"
      style={{
        position: 'absolute',
        left: `${left}px`,
        top: `${top}px`,
        width: `${width}px`,
        height: `${height}px`,
        border: marquee.deep
          ? '1px solid rgba(168, 85, 247, 0.95)'
          : '1px solid rgba(96, 149, 255, 0.92)',
        background: marquee.deep
          ? 'rgba(168, 85, 247, 0.14)'
          : 'rgba(96, 149, 255, 0.14)',
        borderRadius: 2,
        pointerEvents: 'none',
        zIndex: 28,
        boxSizing: 'border-box',
      }}
    >
      {hudText && width >= 28 && height >= 18 ? (
        <span
          data-testid="marquee-hud-pill"
          style={{
            position: 'absolute',
            right: 4,
            bottom: 4,
            padding: '1px 6px',
            borderRadius: 999,
            background: marquee.deep
              ? 'rgba(126, 34, 206, 0.92)'
              : 'rgba(30, 58, 138, 0.9)',
            color: '#f8fafc',
            fontSize: 'var(--dw-textMicro, 11px)',
            fontWeight: 600,
            letterSpacing: '0.02em',
            whiteSpace: 'nowrap',
            lineHeight: '14px',
            boxShadow: '0 2px 6px rgba(0, 0, 0, 0.35)',
          }}
        >
          {hudText}
        </span>
      ) : null}
    </div>
  );
}
