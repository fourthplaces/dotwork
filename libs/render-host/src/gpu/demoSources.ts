// Explicit procedural demo-source media generator for Studio shader skins that accept image/mask slots.

import { markStaticMedia, type LiveMedia } from './types.ts';

export type DemoSourceSample = 'portrait' | 'still-life' | 'poster-grid';

/**
 * Generates an offscreen Canvas2D demo texture (color + optional cutout mask) so image-filter
 * skins like `riso-print` and `omono-icon-wgsl` render rich pixels immediately in Studio.
 */
export function createDemoSourceMedia(
  sample: DemoSourceSample = 'portrait',
  width = 512,
  height = 512,
): { source: LiveMedia; mask: LiveMedia } | null {
  if (typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined') {
    return null;
  }
  const makeCanvas = () => {
    if (typeof document !== 'undefined') {
      const c = document.createElement('canvas');
      c.width = width;
      c.height = height;
      return c;
    }
    return new OffscreenCanvas(width, height);
  };

  const src = makeCanvas();
  const sctx = src.getContext('2d') as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
  if (!sctx) return null;

  const grad = sctx.createLinearGradient(0, 0, width, height);
  if (sample === 'still-life') {
    grad.addColorStop(0, '#f3e7d3');
    grad.addColorStop(0.55, '#d67a54');
    grad.addColorStop(1, '#26344a');
  } else if (sample === 'poster-grid') {
    grad.addColorStop(0, '#161b26');
    grad.addColorStop(0.5, '#3b5bd9');
    grad.addColorStop(1, '#f05a3e');
  } else {
    grad.addColorStop(0, '#f4efe4');
    grad.addColorStop(0.5, '#e28858');
    grad.addColorStop(1, '#1f2c52');
  }
  sctx.fillStyle = grad;
  sctx.fillRect(0, 0, width, height);

  sctx.fillStyle = '#182442';
  sctx.beginPath();
  sctx.arc(width * 0.5, height * 0.44, width * 0.24, 0, Math.PI * 2);
  sctx.fill();

  sctx.fillStyle = '#f5ede0';
  sctx.beginPath();
  sctx.arc(width * 0.44, height * 0.38, width * 0.09, 0, Math.PI * 2);
  sctx.fill();

  sctx.fillStyle = '#e8452c';
  sctx.fillRect(width * 0.22, height * 0.72, width * 0.56, height * 0.12);

  const mask = makeCanvas();
  const mctx = mask.getContext('2d') as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
  if (mctx) {
    mctx.fillStyle = '#000000';
    mctx.fillRect(0, 0, width, height);
    mctx.fillStyle = '#ffffff';
    mctx.beginPath();
    mctx.arc(width * 0.5, height * 0.46, width * 0.34, 0, Math.PI * 2);
    mctx.fill();
  }

  return { source: markStaticMedia(src), mask: markStaticMedia(mask) };
}
