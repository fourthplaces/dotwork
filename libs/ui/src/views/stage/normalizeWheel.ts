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
