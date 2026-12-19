// Paperclip-style wheel normalization (handles trackpad pixels, mouse lines, and pages).

const PIXEL_STEP = 10;
const LINE_HEIGHT = 40;
const PAGE_HEIGHT = 800;

export type NormalizedWheel = {
  pixelX: number;
  pixelY: number;
};

type WheelLike = WheelEvent & {
  wheelDelta?: number;
  wheelDeltaX?: number;
  wheelDeltaY?: number;
  detail?: number;
};

export function normalizeWheel(event: WheelEvent): NormalizedWheel {
  const ev = event as WheelLike;
  let sX = 0;
  let sY = 0;

  if ('detail' in ev && typeof ev.detail === 'number') sY = ev.detail;
  if ('wheelDelta' in ev && typeof ev.wheelDelta === 'number') sY = -ev.wheelDelta / 120;
  if ('wheelDeltaY' in ev && typeof ev.wheelDeltaY === 'number') sY = -ev.wheelDeltaY / 120;
  if ('wheelDeltaX' in ev && typeof ev.wheelDeltaX === 'number') sX = -ev.wheelDeltaX / 120;

  let pX = sX * PIXEL_STEP;
  let pY = sY * PIXEL_STEP;

  if ('deltaY' in event) pY = event.deltaY;
  if ('deltaX' in event) pX = event.deltaX;

  if ((pX || pY) && event.deltaMode) {
    if (event.deltaMode === 1) {
      pX *= LINE_HEIGHT;
      pY *= LINE_HEIGHT;
    } else {
      pX *= PAGE_HEIGHT;
      pY *= PAGE_HEIGHT;
    }
  }

  if (pX && !sX) sX = pX < 1 ? -1 : 1;
  if (pY && !sY) sY = pY < 1 ? -1 : 1;

  return { pixelX: pX, pixelY: pY };
}

const WHEEL_ZOOM_SOFT_CAP = 22;
const WHEEL_ZOOM_SENSITIVITY = 0.01;

/**
 * Convert a normalized wheel zoom delta into a smooth multiplicative `zoomFactor`.
 * Fine continuous trackpad pinch deltas (`|pixelY| <= 10`) stay virtually 1:1 with
 * `exp(-pixelY * 0.01)`, while discrete 100–120px mouse-wheel detents compress smoothly
 * to ~1.22x–1.25x per notch instead of saturating to 2.23x.
 */
export function wheelDeltaToZoomFactor(pixelY: number, deltaMode = 0): number {
  if (!Number.isFinite(pixelY) || pixelY === 0) return 1;
  const compressed =
    deltaMode !== 0
      ? Math.sign(pixelY) * WHEEL_ZOOM_SOFT_CAP * Math.tanh(Math.abs(pixelY) / 36)
      : WHEEL_ZOOM_SOFT_CAP * Math.tanh(pixelY / WHEEL_ZOOM_SOFT_CAP);
  return Math.exp(-compressed * WHEEL_ZOOM_SENSITIVITY);
}
