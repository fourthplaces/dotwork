import type {
  BackingComponentContext,
  BackingComponentInstance,
  RenderMode,
} from '../../../libs/code-runtime/src/types.ts';

/**
 * Interactive Map backing component (`target: "web"`).
 * Renders a crisp vector grid map, respects `renderMode` (calm on `'canvas'`, interactive
 * pan/zoom in `'preview'`/`'export'`), and projects Paperclip's `slot pin` directly onto coordinates.
 */
export function mount(
  ctx: BackingComponentContext,
  initialProps: Record<string, unknown>,
): BackingComponentInstance {
  let zoom = Number(initialProps.zoom ?? 12);
  let panX = 0;
  let panY = 0;
  let dragging = false;
  let lastX = 0;
  let lastY = 0;

  const doc = ctx.el.ownerDocument;
  ctx.el.style.position = 'relative';
  ctx.el.style.overflow = 'hidden';
  ctx.el.style.background = 'radial-gradient(circle at 40% 35%, #1a2438 0%, #0d121e 100%)';

  const grid = doc.createElement('div');
  grid.style.position = 'absolute';
  grid.style.inset = '0';
  grid.style.pointerEvents = 'none';
  ctx.el.appendChild(grid);

  const pinOutlet = doc.createElement('div');
  pinOutlet.style.position = 'absolute';
  pinOutlet.style.left = '50%';
  pinOutlet.style.top = '50%';
  pinOutlet.style.transform = 'translate(-50%, -50%)';
  ctx.el.appendChild(pinOutlet);
  const unmountPin = ctx.mountSlot('pin', pinOutlet);

  const badge = doc.createElement('div');
  badge.style.position = 'absolute';
  badge.style.right = '10px';
  badge.style.bottom = '10px';
  badge.style.fontSize = '11px';
  badge.style.opacity = '0.75';
  badge.style.fontFamily = 'ui-monospace, monospace';
  ctx.el.appendChild(badge);

  const redraw = (mode: RenderMode) => {
    const step = Math.max(12, Math.min(48, zoom * 2));
    grid.style.backgroundImage =
      'linear-gradient(rgba(255,255,255,0.06) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.06) 1px, transparent 1px)';
    grid.style.backgroundSize = `${step}px ${step}px`;
    grid.style.backgroundPosition = `${panX}px ${panY}px`;
    pinOutlet.style.transform = `translate(calc(-50% + ${panX}px), calc(-50% + ${panY}px))`;
    badge.textContent = mode === 'canvas' ? `z${zoom} (canvas)` : `z${zoom} · drag to pan`;
    ctx.el.style.cursor = mode === 'canvas' ? 'default' : dragging ? 'grabbing' : 'grab';
  };

  const onDown = (e: PointerEvent) => {
    if (ctx.renderMode === 'canvas') return;
    dragging = true;
    lastX = e.clientX;
    lastY = e.clientY;
    redraw(ctx.renderMode);
  };
  const onMove = (e: PointerEvent) => {
    if (!dragging || ctx.renderMode === 'canvas') return;
    panX += e.clientX - lastX;
    panY += e.clientY - lastY;
    lastX = e.clientX;
    lastY = e.clientY;
    redraw(ctx.renderMode);
  };
  const onUp = () => {
    if (!dragging) return;
    dragging = false;
    ctx.emit('mapPanned', { panX, panY, zoom });
    redraw(ctx.renderMode);
  };

  ctx.el.addEventListener('pointerdown', onDown);
  ctx.el.addEventListener('pointermove', onMove);
  ctx.el.addEventListener('pointerup', onUp);
  redraw(ctx.renderMode);

  return {
    update(nextProps, _nextVariants, mode) {
      if (nextProps.zoom !== undefined) zoom = Number(nextProps.zoom);
      redraw(mode);
    },
    unmount() {
      ctx.el.removeEventListener('pointerdown', onDown);
      ctx.el.removeEventListener('pointermove', onMove);
      ctx.el.removeEventListener('pointerup', onUp);
      unmountPin();
    },
  };
}
