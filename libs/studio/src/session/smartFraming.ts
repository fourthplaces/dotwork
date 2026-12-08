// Pure smart-framing geometry & off-screen edge indicator math (framework-agnostic;
// mirrored 1:1 for Desktop, Web, Embedded Slim, and future SwiftUI/Metal clients).

import type { Box, Size } from '@dotwork/stage-protocol';

export type ViewportTransform = { x: number; y: number; z: number };

export type PanelInsets = {
  leftOpen: boolean;
  rightOpen: boolean;
  leftWidth?: number;
  rightWidth?: number;
  topBarHeight?: number;
  bottomBarHeight?: number;
};

export type SafeRect = {
  left: number;
  top: number;
  width: number;
  height: number;
  centerX: number;
  centerY: number;
};

export type SmartFramingResult = {
  shouldMove: boolean;
  targetTransform: ViewportTransform;
  safeRect: SafeRect;
};

export type EdgeIndicator = {
  /** Clamped screen coordinates inside the safe viewport margin. */
  x: number;
  y: number;
  /** Angle in degrees pointing from viewport center toward the off-screen target. */
  angleDeg: number;
  edge: 'left' | 'right' | 'top' | 'bottom';
};

const DEFAULT_SIDEBAR_W = 280;
const HUD_MARGIN = 24;
const MIN_SMART_ZOOM = 0.15;
const MAX_SMART_ZOOM = 1.5;
const MIN_CONTEXT_W = 280;
const MIN_CONTEXT_H = 220;
const CONTEXT_PAD_FACTOR = 2.6;

/** Compute the unobstructed stage safe rect excluding floating sidebars & chrome (`E8`). */
export function computeSafeViewportRect(
  viewportSize: Size,
  panels: PanelInsets,
): SafeRect {
  const w = Math.max(240, viewportSize.width || 1000);
  const h = Math.max(200, viewportSize.height || 700);
  const leftW = panels.leftWidth ?? DEFAULT_SIDEBAR_W;
  const rightW = panels.rightWidth ?? DEFAULT_SIDEBAR_W;
  const left = panels.leftOpen && w > 720 ? leftW + HUD_MARGIN : HUD_MARGIN;
  const right = panels.rightOpen && w > 720 ? rightW + HUD_MARGIN : HUD_MARGIN;
  const top = panels.topBarHeight ?? (h > 360 ? 64 : 24);
  const bottom = panels.bottomBarHeight ?? 44;
  const width = Math.max(200, w - left - right);
  const height = Math.max(140, h - top - bottom);
  return {
    left,
    top,
    width,
    height,
    centerX: left + width / 2,
    centerY: top + height / 2,
  };
}

/**
 * Pure smart-framing calculator:
 * - Already-in-view deadband (`E2`): returns `shouldMove: false` if >= 85% of the box is already
 *   inside the inner 78% of the unobstructed safe rect at readable scale (`[24px .. 92% safe]`).
 * - Context-preserving zoom clamp (`E3`): pads small targets (`max(w*2.6, 280)`) and clamps zoom
 *   strictly to `[0.15, 1.5]` so tiny icons keep surrounding visual context.
 * - Safe-rect centering (`E8`): centers inside the unobstructed viewport between open sidebars.
 */
export function computeSmartFraming(params: {
  box: Box;
  viewportSize: Size;
  currentTransform: ViewportTransform;
  panels: PanelInsets;
  forceCenter?: boolean;
}): SmartFramingResult {
  const { box, viewportSize, currentTransform, panels, forceCenter = false } = params;
  const safeRect = computeSafeViewportRect(viewportSize, panels);
  const curZ = Math.max(0.05, currentTransform.z || 1);

  // Project box to current screen coordinates.
  const sx = box.x * curZ + currentTransform.x;
  const sy = box.y * curZ + currentTransform.y;
  const sw = Math.max(1, box.width * curZ);
  const sh = Math.max(1, box.height * curZ);

  // Inner 78% comfort band inside the unobstructed safe rect.
  const padX = safeRect.width * 0.11;
  const padY = safeRect.height * 0.11;
  const innerL = safeRect.left + padX;
  const innerR = safeRect.left + safeRect.width - padX;
  const innerT = safeRect.top + padY;
  const innerB = safeRect.top + safeRect.height - padY;

  const interW = Math.max(0, Math.min(sx + sw, innerR) - Math.max(sx, innerL));
  const interH = Math.max(0, Math.min(sy + sh, innerB) - Math.max(sy, innerT));
  const visibleFraction = (interW * interH) / (sw * sh);
  const readableSize =
    Math.max(sw, sh) >= 24 && sw <= safeRect.width * 0.92 && sh <= safeRect.height * 0.92;

  if (!forceCenter && visibleFraction >= 0.85 && readableSize) {
    return {
      shouldMove: false,
      targetTransform: { ...currentTransform },
      safeRect,
    };
  }

  // Context-preserving framing box for tiny targets (`E3`).
  const contextW = Math.max(box.width * CONTEXT_PAD_FACTOR, MIN_CONTEXT_W, box.width);
  const contextH = Math.max(box.height * CONTEXT_PAD_FACTOR, MIN_CONTEXT_H, box.height);
  const fitZ = Math.min(
    (safeRect.width * 0.86) / Math.max(1, contextW),
    (safeRect.height * 0.84) / Math.max(1, contextH),
  );
  const z = Number(Math.min(MAX_SMART_ZOOM, Math.max(MIN_SMART_ZOOM, fitZ)).toFixed(3));
  const worldCenterX = box.x + box.width / 2;
  const worldCenterY = box.y + box.height / 2;

  return {
    shouldMove: true,
    targetTransform: {
      x: Math.round(safeRect.centerX - worldCenterX * z),
      y: Math.round(safeRect.centerY - worldCenterY * z),
      z,
    },
    safeRect,
  };
}

/**
 * Compute an edge-clamped directional indicator when a same-file target lies outside the safe rect.
 * Returns `null` if the target center is already inside the safe rect.
 */
export function computeOffscreenEdgeIndicator(params: {
  worldPoint: [number, number];
  viewportSize: Size;
  currentTransform: ViewportTransform;
  panels: PanelInsets;
  insetPx?: number;
}): EdgeIndicator | null {
  const { worldPoint, viewportSize, currentTransform, panels, insetPx = 20 } = params;
  const safe = computeSafeViewportRect(viewportSize, panels);
  const z = Math.max(0.05, currentTransform.z || 1);
  const px = worldPoint[0] * z + currentTransform.x;
  const py = worldPoint[1] * z + currentTransform.y;

  const minX = safe.left + insetPx;
  const maxX = safe.left + safe.width - insetPx;
  const minY = safe.top + insetPx;
  const maxY = safe.top + safe.height - insetPx;

  if (px >= minX && px <= maxX && py >= minY && py <= maxY) {
    return null;
  }

  const dx = px - safe.centerX;
  const dy = py - safe.centerY;
  const halfW = Math.max(1, (maxX - minX) / 2);
  const halfH = Math.max(1, (maxY - minY) / 2);
  const tx = dx !== 0 ? halfW / Math.abs(dx) : Number.POSITIVE_INFINITY;
  const ty = dy !== 0 ? halfH / Math.abs(dy) : Number.POSITIVE_INFINITY;
  const t = Math.min(tx, ty);

  const clampedX = Math.round(safe.centerX + dx * t);
  const clampedY = Math.round(safe.centerY + dy * t);
  const angleDeg = Math.round((Math.atan2(dy, dx) * 180) / Math.PI);
  const edge: EdgeIndicator['edge'] =
    tx < ty ? (dx > 0 ? 'right' : 'left') : dy > 0 ? 'bottom' : 'top';

  return { x: clampedX, y: clampedY, angleDeg, edge };
}
