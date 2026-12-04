// Markup and sizing shared by the player, the custom element and the React component, so a server
// render and the client agree byte for byte (no hydration mismatch) and the box has its final size
// before any script runs (zero layout shift).

import type { Fit } from './types.ts';

export type StyleMap = Record<string, string>;

/** `16/9`, `16:9`, `1.7778` or a number to width / height; `null` when unknown. */
export function parseAspect(value: number | string | null | undefined): number | null {
  if (typeof value === 'number') return Number.isFinite(value) && value > 0 ? value : null;
  if (typeof value !== 'string' || !value.trim()) return null;
  const m = /^\s*([\d.]+)\s*[/:x]\s*([\d.]+)\s*$/.exec(value);
  const n = m ? Number(m[1]) / Number(m[2]) : Number(value);
  return Number.isFinite(n) && n > 0 ? n : null;
}

/** The container: block, clipped, positioned, with `aspect-ratio` when the artwork's shape is known. */
export function containerStyle(aspect: number | null): StyleMap {
  const style: StyleMap = { position: 'relative', display: 'block', overflow: 'hidden', width: '100%' };
  if (aspect) style.aspectRatio = String(Math.round(aspect * 1e6) / 1e6);
  return style;
}

const objectFit = (fit: Fit) => (fit === 'fill' ? 'fill' : fit);

export function posterStyle(fit: Fit): StyleMap {
  return {
    position: 'absolute', inset: '0', width: '100%', height: '100%', objectFit: objectFit(fit),
    transition: 'opacity 240ms ease', pointerEvents: 'none', userSelect: 'none',
  };
}

export const SURFACE_STYLE: StyleMap = { position: 'absolute', inset: '0' };

/** Where the frame sits in a `width` x `height` box: `cover` fills and crops, `contain` letterboxes. */
export function fitBox(width: number, height: number, aspect: number | null, fit: Fit) {
  if (!aspect || fit === 'fill' || width <= 0 || height <= 0) return { x: 0, y: 0, width, height };
  const wide = width / height > aspect;
  const byHeight = fit === 'contain' ? wide : !wide;
  const w = byHeight ? height * aspect : width;
  const h = byHeight ? height : width / aspect;
  return { x: (width - w) / 2, y: (height - h) / 2, width: w, height: h };
}

/** Backing pixels for a CSS box, capped by `maxDpr` and 8192 per side. */
export function backingSize(cssWidth: number, cssHeight: number, devicePixelRatio: number, maxDpr = 2) {
  const dpr = Math.max(0.5, Math.min(maxDpr, devicePixelRatio || 1));
  const cap = (v: number) => Math.max(1, Math.min(8192, Math.round(v * dpr)));
  return { width: cap(cssWidth), height: cap(cssHeight), dpr };
}

/** Millimetres per backing pixel: `physicalScale` is mm per CSS pixel, or `auto` for CSS's 1/96 inch. */
export function mmPerPx(physicalScale: number | 'auto' | undefined, dpr: number): number | null {
  if (physicalScale === undefined) return null;
  const perCss = physicalScale === 'auto' ? 25.4 / 96 : physicalScale;
  return perCss > 0 ? perCss / dpr : null;
}

/** Apply a camelCase style map to an element. */
export function applyStyle(el: HTMLElement, style: StyleMap): void {
  for (const [k, v] of Object.entries(style)) el.style.setProperty(k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`), v);
}
