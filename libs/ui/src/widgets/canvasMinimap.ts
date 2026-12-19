// Pure, zero-React Wall-25b DOM/SVG Canvas Minimap widget (`@dotwork/ui/CanvasMinimap`).
// Interactive click/drag-to-pan minimap with viewport indicator and double-click Fit-all.
// Zero React, zero `.machine` imports, zero Studio state sidecars.

import type { CanvasMinimapProps } from '../models.ts';

const SVG_NS = 'http://www.w3.org/2000/svg';

export interface CanvasMinimapStandaloneCtx {
  getProps(): CanvasMinimapProps;
  subscribe(fn: () => void): () => void;
}

export function createCanvasMinimapWidget(initialProps: CanvasMinimapProps) {
  let props = initialProps;
  let dragging = false;

  const root = document.createElement('div');
  root.setAttribute('data-testid', 'canvas-minimap');
  root.setAttribute('role', 'region');
  root.setAttribute('aria-label', 'Canvas minimap — click or drag to pan, double-click to fit');
  root.setAttribute('title', 'Click or drag to pan · Double-click to fit');

  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('class', 'dw-canvas-minimap-svg');
  const framesGroup = document.createElementNS(SVG_NS, 'g');
  framesGroup.setAttribute('class', 'dw-canvas-minimap-frames');
  const vpRect = document.createElementNS(SVG_NS, 'rect');
  vpRect.setAttribute('class', 'dw-canvas-minimap-viewport');
  vpRect.setAttribute('rx', '3');
  vpRect.setAttribute('ry', '3');
  svg.append(framesGroup, vpRect);
  root.appendChild(svg);

  let currentLayout: {
    minX: number;
    minY: number;
    scale: number;
    offX: number;
    offY: number;
    mapW: number;
    mapH: number;
  } | null = null;
  let lastFramesRef: readonly CanvasMinimapProps['frames'][number][] | null = null;
  let lastMapW = 0;
  let lastMapH = 0;
  let lastVariant = '';

  const navigateFromEvent = (e: PointerEvent) => {
    if (!currentLayout) return;
    const rect = root.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const mx = ((e.clientX - rect.left) / rect.width) * currentLayout.mapW;
    const my = ((e.clientY - rect.top) / rect.height) * currentLayout.mapH;
    const wx = currentLayout.minX + (mx - currentLayout.offX) / currentLayout.scale;
    const wy = currentLayout.minY + (my - currentLayout.offY) / currentLayout.scale;
    props.onNavigate({ x: wx, y: wy });
  };

  root.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    dragging = true;
    try {
      root.setPointerCapture(e.pointerId);
    } catch {
      // Ignore synthetic events without pointer capture support.
    }
    navigateFromEvent(e);
  });

  root.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    e.stopPropagation();
    navigateFromEvent(e);
  });

  const endDrag = (e: PointerEvent) => {
    if (!dragging) return;
    e.stopPropagation();
    dragging = false;
    try {
      if (root.hasPointerCapture(e.pointerId)) root.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore synthetic capture errors.
    }
  };
  root.addEventListener('pointerup', endDrag);
  root.addEventListener('pointercancel', () => {
    dragging = false;
  });
  root.addEventListener('dblclick', (e) => {
    e.stopPropagation();
    props.onFitAll?.();
  });
  root.addEventListener('wheel', (e) => {
    e.stopPropagation();
  });

  const render = () => {
    const { frames, transform, stageSize } = props;
    const variant = props.variant ?? 'panel';
    const mapW = Math.max(120, Math.round(props.width ?? (variant === 'panel' ? 280 : 184)));
    const mapH = Math.max(72, Math.round(props.height ?? (variant === 'panel' ? 116 : 104)));
    const pad = variant === 'panel' ? 12 : 10;

    if (frames.length === 0 || stageSize.width <= 0 || stageSize.height <= 0) {
      root.style.display = 'none';
      currentLayout = null;
      return;
    }

    const framesChanged =
      frames !== lastFramesRef || mapW !== lastMapW || mapH !== lastMapH || variant !== lastVariant;

    if (framesChanged || !currentLayout) {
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
        root.style.display = 'none';
        currentLayout = null;
        lastFramesRef = frames;
        return;
      }

      root.style.display = '';
      root.className = `dw-canvas-minimap dw-canvas-minimap--${variant}`;
      root.setAttribute('data-minimap-variant', variant);
      root.style.width = `${mapW}px`;
      root.style.height = `${mapH}px`;

      const contentW = Math.max(1, maxX - minX);
      const contentH = Math.max(1, maxY - minY);
      const innerW = mapW - pad * 2;
      const innerH = mapH - pad * 2;
      const scale = Math.min(innerW / contentW, innerH / contentH);
      const offX = pad + (innerW - contentW * scale) / 2;
      const offY = pad + (innerH - contentH * scale) / 2;
      currentLayout = { minX, minY, scale, offX, offY, mapW, mapH };

      svg.setAttribute('width', String(mapW));
      svg.setAttribute('height', String(mapH));
      svg.setAttribute('viewBox', `0 0 ${mapW} ${mapH}`);

      const frag = document.createDocumentFragment();
      for (const f of frames) {
        if (f.box.width <= 0 || f.box.height <= 0) continue;
        const r = document.createElementNS(SVG_NS, 'rect');
        r.setAttribute(
          'class',
          f.selected
            ? 'dw-canvas-minimap-frame dw-canvas-minimap-frame--selected'
            : 'dw-canvas-minimap-frame',
        );
        r.setAttribute('x', String(offX + (f.box.x - minX) * scale));
        r.setAttribute('y', String(offY + (f.box.y - minY) * scale));
        r.setAttribute('width', String(Math.max(3, f.box.width * scale)));
        r.setAttribute('height', String(Math.max(3, f.box.height * scale)));
        r.setAttribute('rx', '2');
        r.setAttribute('ry', '2');
        frag.appendChild(r);
      }
      framesGroup.replaceChildren(frag);
      lastFramesRef = frames;
      lastMapW = mapW;
      lastMapH = mapH;
      lastVariant = variant;
    }

    const { minX, minY, scale, offX, offY } = currentLayout;
    const z = Math.max(0.05, transform.z || 1);
    const leftInset = props.leftInset ?? 0;
    const rightInset = props.rightInset ?? 0;
    const visLeft = leftInset;
    const visRight = Math.max(visLeft + 80, stageSize.width - rightInset);
    const vpWorldX = (visLeft - transform.x) / z;
    const vpWorldY = -transform.y / z;
    const vpWorldW = (visRight - visLeft) / z;
    const vpWorldH = stageSize.height / z;

    const rawVpX = offX + (vpWorldX - minX) * scale;
    const rawVpY = offY + (vpWorldY - minY) * scale;
    const rawVpW = vpWorldW * scale;
    const rawVpH = vpWorldH * scale;
    const vpW = Math.max(10, rawVpW);
    const vpH = Math.max(8, rawVpH);
    const vpX = rawVpX - (vpW - rawVpW) / 2;
    const vpY = rawVpY - (vpH - rawVpH) / 2;

    vpRect.setAttribute('x', String(vpX));
    vpRect.setAttribute('y', String(vpY));
    vpRect.setAttribute('width', String(vpW));
    vpRect.setAttribute('height', String(vpH));
  };

  render();

  return {
    root,
    update(nextProps: CanvasMinimapProps) {
      props = nextProps;
      render();
    },
    destroy() {
      root.remove();
    },
  };
}

export function mountCanvasMinimapStandalone(
  rootEl: Element,
  ctx: CanvasMinimapStandaloneCtx,
): { destroy(): void } {
  const w = createCanvasMinimapWidget(ctx.getProps());
  rootEl.appendChild(w.root);
  const unsub = ctx.subscribe(() => w.update(ctx.getProps()));
  return {
    destroy() {
      unsub();
      w.destroy();
    },
  };
}
