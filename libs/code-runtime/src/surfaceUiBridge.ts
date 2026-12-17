// Zero-boilerplate mixed-media DOM sandwich + live UI geometry/interaction/token bridge (`frame.ui`).
// Shared between Dotwork Studio (`@dotwork/html-host`) and consumer apps (`@dotwork/player`) so
// custom WebGL2/WebGPU/2D/DOM engines can wrap real semantic HTML children without ever breaking
// accessibility, keyboard focus, text selection, or click targets.

import type { Box } from '@dotwork/stage-protocol';

export interface SurfaceUiBox {
  width: number;
  height: number;
  bleed: number;
  dpr: number;
}

export interface SurfaceUiChildRect {
  id: string;
  tag: string;
  bounds: Box;
  borderRadius: number;
  hovered: boolean;
  focused: boolean;
  pressed: boolean;
}

export interface SurfaceUiPointer {
  /** Surface-local X in CSS pixels (relative to content box top-left). */
  x: number;
  /** Surface-local Y in CSS pixels (relative to content box top-left). */
  y: number;
  /** Normalized X (`0..1` inside content box). */
  nx: number;
  /** Normalized Y (`0..1` inside content box). */
  ny: number;
  /** Smoothed pointer X velocity in CSS px/sec. */
  vx: number;
  /** Smoothed pointer Y velocity in CSS px/sec. */
  vy: number;
  down: boolean;
  inside: boolean;
}

export interface SurfaceUiInteraction {
  hovered: boolean;
  focused: boolean;
  focusVisible: boolean;
  pressed: boolean;
  disabled: boolean;
  reducedMotion: boolean;
}

export interface SurfaceUiSnapshot {
  readonly box: SurfaceUiBox;
  readonly children: readonly SurfaceUiChildRect[];
  readonly pointer: SurfaceUiPointer;
  readonly interaction: SurfaceUiInteraction;
  readonly tokens: Readonly<Record<string, string>>;
  /** Scoped per-instance event emitter wired to host app / `.pc` callbacks (zero global `window` glue). */
  readonly emit: (event: string, detail?: unknown) => void;
}

export interface WrapperLayers {
  hostEl: HTMLElement;
  underlayEl: HTMLElement;
  contentEl: HTMLElement;
  overlayEl: HTMLElement;
  createdUnderlay: boolean;
  createdContent: boolean;
  createdOverlay: boolean;
}

export interface SurfaceUiBridgeOptions {
  hostEl: HTMLElement;
  contentEl?: HTMLElement | null;
  bleed?: number;
  mode?: 'design' | 'preview';
  /** Optional map of logical token name -> CSS var name or literal (e.g. `{ accent: 'var(--dw-accent)' }`). */
  tokenBindings?: Record<string, unknown>;
  onEvent?: (event: string, detail?: unknown) => void;
  onDirty?: () => void;
}

export interface SurfaceUiBridge {
  getSnapshot(): SurfaceUiSnapshot;
  setMode(mode: 'design' | 'preview', silent?: boolean): void;
  setBleed(bleed: number, silent?: boolean): void;
  setTokenBindings(bindings: Record<string, unknown>, silent?: boolean): void;
  setOnEvent(handler?: (event: string, detail?: unknown) => void): void;
  markDirty(silent?: boolean): void;
  dispose(): void;
}

function createDefaultPointer(): SurfaceUiPointer {
  return { x: 0, y: 0, nx: 0.5, ny: 0.5, vx: 0, vy: 0, down: false, inside: false };
}

export function createStaticSurfaceUiSnapshot(opts?: {
  width?: number;
  height?: number;
  bleed?: number;
  dpr?: number;
  tokens?: Record<string, unknown>;
  onEvent?: (event: string, detail?: unknown) => void;
}): SurfaceUiSnapshot {
  const stringTokens: Record<string, string> = {};
  if (opts?.tokens) {
    for (const [k, v] of Object.entries(opts.tokens)) {
      if (typeof v === 'string') stringTokens[k] = v;
    }
  }
  const reducedMotion =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)').matches
      : false;
  return {
    box: {
      width: opts?.width ?? 0,
      height: opts?.height ?? 0,
      bleed: opts?.bleed ?? 0,
      dpr: opts?.dpr ?? 1,
    },
    children: [],
    pointer: createDefaultPointer(),
    interaction: {
      hovered: false,
      focused: false,
      focusVisible: false,
      pressed: false,
      disabled: false,
      reducedMotion,
    },
    tokens: stringTokens,
    emit: (event: string, detail?: unknown) => {
      opts?.onEvent?.(event, detail);
    },
  };
}

function applyBleedLayerStyle(el: HTMLElement, bleed: number, zIndex: number): void {
  const inset = bleed > 0 ? `-${bleed}px` : '0';
  el.style.position = 'absolute';
  el.style.top = inset;
  el.style.right = inset;
  el.style.bottom = inset;
  el.style.left = inset;
  el.style.zIndex = String(zIndex);
  el.style.pointerEvents = 'none';
}

/**
 * Ensures the sacred 3-layer mixed-media DOM sandwich inside `hostEl` without ever destroying
 * existing semantic HTML children:
 * - Layer 0 (`underlay`): `position: absolute; pointer-events: none; z-index: 0`
 * - Layer 1 (`content`):  `position: relative; z-index: 1` (untouched real HTML children)
 * - Layer 2 (`overlay`):  `position: absolute; pointer-events: none; z-index: 2`
 */
export function ensureWrapperLayers(hostEl: HTMLElement, bleed = 0): WrapperLayers {
  const doc = hostEl.ownerDocument;
  const safeBleed = Number.isFinite(bleed) && bleed > 0 ? Math.round(bleed) : 0;

  if (!hostEl.style.position || hostEl.style.position === 'static') {
    hostEl.style.position = 'relative';
  }
  if (safeBleed > 0 && !hostEl.style.overflow) {
    hostEl.style.overflow = 'visible';
  }

  let underlayEl: HTMLElement | null = null;
  let contentEl: HTMLElement | null = null;
  let overlayEl: HTMLElement | null = null;
  const existingNodes: Node[] = [];

  for (const child of Array.from(hostEl.childNodes)) {
    if (child.nodeType === 1) {
      const el = child as HTMLElement;
      const role = el.getAttribute?.('data-dw-layer');
      if (role === 'underlay' && !underlayEl) {
        underlayEl = el;
        continue;
      }
      if (role === 'content' && !contentEl) {
        contentEl = el;
        continue;
      }
      if (role === 'overlay' && !overlayEl) {
        overlayEl = el;
        continue;
      }
    }
    existingNodes.push(child);
  }

  let createdUnderlay = false;
  let createdContent = false;
  let createdOverlay = false;

  if (!underlayEl) {
    underlayEl = doc.createElement('div');
    underlayEl.setAttribute('data-dw-layer', 'underlay');
    underlayEl.setAttribute('aria-hidden', 'true');
    createdUnderlay = true;
  }
  applyBleedLayerStyle(underlayEl, safeBleed, 0);

  if (!contentEl) {
    contentEl = doc.createElement('div');
    contentEl.setAttribute('data-dw-layer', 'content');
    contentEl.style.position = 'relative';
    contentEl.style.zIndex = '1';
    for (const node of existingNodes) {
      contentEl.appendChild(node);
    }
    createdContent = true;
  } else {
    if (!contentEl.style.position || contentEl.style.position === 'static') {
      contentEl.style.position = 'relative';
    }
    contentEl.style.zIndex = '1';
  }

  if (!overlayEl) {
    overlayEl = doc.createElement('div');
    overlayEl.setAttribute('data-dw-layer', 'overlay');
    overlayEl.setAttribute('aria-hidden', 'true');
    createdOverlay = true;
  }
  applyBleedLayerStyle(overlayEl, safeBleed, 2);

  // Maintain deterministic DOM order: underlay -> content -> overlay
  if (createdUnderlay || underlayEl.parentNode !== hostEl) {
    hostEl.insertBefore(underlayEl, hostEl.firstChild);
  }
  if (createdContent || contentEl.parentNode !== hostEl) {
    hostEl.insertBefore(contentEl, underlayEl.nextSibling);
  }
  if (createdOverlay || overlayEl.parentNode !== hostEl) {
    hostEl.appendChild(overlayEl);
  }

  return {
    hostEl,
    underlayEl,
    contentEl,
    overlayEl,
    createdUnderlay,
    createdContent,
    createdOverlay,
  };
}

function parsePixelRadius(el: HTMLElement): number {
  if (typeof window === 'undefined' || typeof window.getComputedStyle !== 'function') return 0;
  try {
    const raw = window.getComputedStyle(el).borderTopLeftRadius;
    const n = Number.parseFloat(raw || '0');
    return Number.isFinite(n) ? n : 0;
  } catch {
    return 0;
  }
}

function extractCssVarName(raw: string): string | null {
  const m = /^var\(\s*(--[A-Za-z0-9_-]+)\s*(?:,[^)]+)?\)$/.exec(raw.trim());
  return m ? (m[1] ?? null) : null;
}

function resolveCssTokenMap(
  hostEl: HTMLElement,
  bindings: Record<string, unknown>,
): Record<string, string> {
  const out: Record<string, string> = {};
  const computed =
    typeof window !== 'undefined' && typeof window.getComputedStyle === 'function'
      ? window.getComputedStyle(hostEl)
      : null;

  for (const [key, val] of Object.entries(bindings)) {
    if (typeof val !== 'string') continue;
    const varName = extractCssVarName(val);
    if (varName && computed) {
      const resolved = computed.getPropertyValue(varName).trim();
      out[key] = resolved || val;
    } else if (val.startsWith('--') && computed) {
      const resolved = computed.getPropertyValue(val).trim();
      out[key] = resolved || val;
    } else {
      out[key] = val;
    }
  }
  return out;
}

/**
 * Passive, dirty-flagged observer bridging real HTML children, pointer velocity, interaction state,
 * and live CSS/Paperclip tokens into a custom engine's `frame.ui` snapshot.
 */
export function createSurfaceUiBridge(options: SurfaceUiBridgeOptions): SurfaceUiBridge {
  const { hostEl } = options;
  const contentEl = options.contentEl ?? hostEl;
  let bleed = Math.max(0, Math.round(options.bleed ?? 0));
  let mode: 'design' | 'preview' = options.mode ?? 'preview';
  let tokenBindings: Record<string, unknown> = { ...(options.tokenBindings ?? {}) };
  let onEvent = options.onEvent;
  const onDirty = options.onDirty;

  let disposed = false;
  let layoutDirty = true;
  let tokensDirty = true;

  let cachedBox: SurfaceUiBox = { width: 0, height: 0, bleed, dpr: 1 };
  let cachedChildren: SurfaceUiChildRect[] = [];
  let cachedTokens: Record<string, string> = {};

  const pointer: SurfaceUiPointer = createDefaultPointer();
  let lastPointerMs = 0;

  let hovered = false;
  let focused = false;
  let focusVisible = false;
  let pressed = false;
  let disabled = false;
  let reducedMotion =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)').matches
      : false;

  const hoveredEls = new WeakSet<Element>();
  const pressedEls = new WeakSet<Element>();

  const notifyDirty = () => {
    if (!disposed) onDirty?.();
  };

  const recomputeDisabled = () => {
    if (
      hostEl.hasAttribute?.('disabled') ||
      hostEl.getAttribute?.('aria-disabled') === 'true'
    ) {
      disabled = true;
      return;
    }
    const firstCtrl = contentEl.querySelector?.('button, input, select, textarea, [aria-disabled]');
    if (firstCtrl) {
      disabled =
        firstCtrl.hasAttribute('disabled') || firstCtrl.getAttribute('aria-disabled') === 'true';
    } else {
      disabled = false;
    }
  };

  const measureLayout = () => {
    const dpr = typeof window !== 'undefined' ? Math.min(2, window.devicePixelRatio || 1) : 1;
    const hostRect = hostEl.getBoundingClientRect?.();
    // Always store untransformed logical CSS dimensions in `cachedBox` so `childRects`
    // (which divide out ancestor zoom scale) and `ui.box` stay in the exact same space.
    const localW = hostEl.offsetWidth || hostEl.clientWidth || 0;
    const localH = hostEl.offsetHeight || hostEl.clientHeight || 0;
    const width = Math.max(0, localW > 0 ? localW : (hostRect?.width ?? 0));
    const height = Math.max(0, localH > 0 ? localH : (hostRect?.height ?? 0));
    cachedBox = { width, height, bleed, dpr };

    const activeEl = hostEl.ownerDocument?.activeElement ?? null;
    const childRects: SurfaceUiChildRect[] = [];
    const seen = new Set<Element>();

    const collectEl = (el: Element, idx: number) => {
      if (seen.has(el)) return;
      seen.add(el);
      const htmlEl = el as HTMLElement;
      const role = htmlEl.getAttribute?.('data-dw-layer');
      if (role === 'underlay' || role === 'overlay') return;
      const rect = htmlEl.getBoundingClientRect?.();
      if (!rect) return;
      const scaleX = hostRect && hostRect.width > 0 && hostEl.offsetWidth > 0
        ? hostRect.width / hostEl.offsetWidth
        : 1;
      const scaleY = hostRect && hostRect.height > 0 && hostEl.offsetHeight > 0
        ? hostRect.height / hostEl.offsetHeight
        : 1;
      const invX = scaleX > 0 ? 1 / scaleX : 1;
      const invY = scaleY > 0 ? 1 / scaleY : 1;
      const id =
        htmlEl.getAttribute?.('data-pc-name') ||
        htmlEl.getAttribute?.('data-pc-id') ||
        htmlEl.id ||
        `${htmlEl.tagName.toLowerCase()}-${idx}`;
      childRects.push({
        id,
        tag: htmlEl.tagName.toLowerCase(),
        bounds: {
          x: hostRect ? (rect.left - hostRect.left) * invX : 0,
          y: hostRect ? (rect.top - hostRect.top) * invY : 0,
          width: rect.width * invX,
          height: rect.height * invY,
        },
        borderRadius: parsePixelRadius(htmlEl),
        hovered: hoveredEls.has(htmlEl),
        focused: activeEl === htmlEl,
        pressed: pressedEls.has(htmlEl),
      });
    };

    const directChildren = Array.from(contentEl.children ?? []);
    directChildren.forEach((el, idx) => collectEl(el, idx));
    const namedDescendants = contentEl.querySelectorAll?.('[data-pc-name], [data-pc-id], button, input, a') ?? [];
    Array.from(namedDescendants).forEach((el, idx) => collectEl(el, directChildren.length + idx));

    cachedChildren = childRects;
    recomputeDisabled();
    layoutDirty = false;
  };

  const abortController = new AbortController();
  const listenerOpts: AddEventListenerOptions = { passive: true, signal: abortController.signal };

  const updatePointerFromEvent = (ev: PointerEvent) => {
    if (mode === 'design') return;
    const rect = hostEl.getBoundingClientRect?.();
    if (!rect || rect.width <= 0 || rect.height <= 0) return;
    const nextX = ev.clientX - rect.left;
    const nextY = ev.clientY - rect.top;
    const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
    const dt = lastPointerMs > 0 ? Math.max(0.004, (now - lastPointerMs) / 1000) : 0;
    if (dt > 0 && pointer.inside) {
      const instVx = (nextX - pointer.x) / dt;
      const instVy = (nextY - pointer.y) / dt;
      pointer.vx = pointer.vx * 0.65 + instVx * 0.35;
      pointer.vy = pointer.vy * 0.65 + instVy * 0.35;
    } else {
      pointer.vx = 0;
      pointer.vy = 0;
    }
    lastPointerMs = now;
    pointer.x = nextX;
    pointer.y = nextY;
    pointer.nx = Math.max(0, Math.min(1, nextX / rect.width));
    pointer.ny = Math.max(0, Math.min(1, nextY / rect.height));
  };

  if (typeof hostEl.addEventListener === 'function') {
    hostEl.addEventListener(
      'pointerenter',
      (ev) => {
        if (mode === 'design') return;
        hovered = true;
        pointer.inside = true;
        updatePointerFromEvent(ev as PointerEvent);
        if (ev.target instanceof Element) hoveredEls.add(ev.target);
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'pointermove',
      (ev) => {
        if (mode === 'design') return;
        pointer.inside = true;
        hovered = true;
        updatePointerFromEvent(ev as PointerEvent);
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'pointerleave',
      (ev) => {
        hovered = false;
        pressed = false;
        pointer.inside = false;
        pointer.down = false;
        pointer.vx = 0;
        pointer.vy = 0;
        if (ev.target instanceof Element) {
          hoveredEls.delete(ev.target);
          pressedEls.delete(ev.target);
        }
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'pointerdown',
      (ev) => {
        if (mode === 'design') return;
        pressed = true;
        pointer.down = true;
        updatePointerFromEvent(ev as PointerEvent);
        if (ev.target instanceof Element) pressedEls.add(ev.target);
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'pointerup',
      (ev) => {
        pressed = false;
        pointer.down = false;
        if (ev.target instanceof Element) pressedEls.delete(ev.target);
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'focusin',
      (ev) => {
        focused = true;
        try {
          focusVisible =
            ev.target instanceof Element && typeof ev.target.matches === 'function'
              ? ev.target.matches(':focus-visible')
              : false;
        } catch {
          focusVisible = false;
        }
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
    hostEl.addEventListener(
      'focusout',
      () => {
        focused = false;
        focusVisible = false;
        layoutDirty = true;
        notifyDirty();
      },
      listenerOpts,
    );
  }

  let resizeObserver: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      layoutDirty = true;
      notifyDirty();
    });
    resizeObserver.observe(hostEl);
    if (contentEl !== hostEl) resizeObserver.observe(contentEl);
  }

  let mutationObserver: MutationObserver | null = null;
  if (typeof MutationObserver !== 'undefined') {
    mutationObserver = new MutationObserver(() => {
      layoutDirty = true;
      tokensDirty = true;
      notifyDirty();
    });
    mutationObserver.observe(contentEl, {
      childList: true,
      subtree: true,
      attributes: true,
      characterData: true,
      attributeFilter: ['class', 'style', 'disabled', 'aria-disabled', 'data-variant'],
    });
  }

  let mediaQuery: MediaQueryList | null = null;
  const onMediaChange = (ev: MediaQueryListEvent) => {
    reducedMotion = ev.matches;
    notifyDirty();
  };
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
    mediaQuery.addEventListener?.('change', onMediaChange);
  }

  const fontsReady = hostEl.ownerDocument?.fonts?.ready;
  if (fontsReady && typeof fontsReady.then === 'function') {
    void fontsReady.then(() => {
      if (!disposed) {
        layoutDirty = true;
        notifyDirty();
      }
    });
  }

  const emit = (event: string, detail?: unknown) => {
    if (!disposed) onEvent?.(event, detail);
  };

  return {
    getSnapshot(): SurfaceUiSnapshot {
      if (layoutDirty) measureLayout();
      if (tokensDirty) {
        cachedTokens = resolveCssTokenMap(hostEl, tokenBindings);
        tokensDirty = false;
      }
      return {
        box: cachedBox,
        children: cachedChildren,
        pointer: mode === 'design' ? createDefaultPointer() : { ...pointer },
        interaction:
          mode === 'design'
            ? {
                hovered: false,
                focused: false,
                focusVisible: false,
                pressed: false,
                disabled,
                reducedMotion,
              }
            : { hovered, focused, focusVisible, pressed, disabled, reducedMotion },
        tokens: cachedTokens,
        emit,
      };
    },
    setMode(nextMode, silent = false) {
      if (mode === nextMode) return;
      mode = nextMode;
      if (mode === 'design') {
        hovered = false;
        pressed = false;
        pointer.inside = false;
        pointer.down = false;
        pointer.vx = 0;
        pointer.vy = 0;
      }
      layoutDirty = true;
      if (!silent) notifyDirty();
    },
    setBleed(nextBleed, silent = false) {
      bleed = Math.max(0, Math.round(nextBleed));
      layoutDirty = true;
      if (!silent) notifyDirty();
    },
    setTokenBindings(bindings, silent = false) {
      tokenBindings = { ...bindings };
      tokensDirty = true;
      if (!silent) notifyDirty();
    },
    setOnEvent(handler) {
      onEvent = handler;
    },
    markDirty(silent = false) {
      layoutDirty = true;
      tokensDirty = true;
      if (!silent) notifyDirty();
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      abortController.abort();
      resizeObserver?.disconnect();
      resizeObserver = null;
      mutationObserver?.disconnect();
      mutationObserver = null;
      mediaQuery?.removeEventListener?.('change', onMediaChange);
      mediaQuery = null;
    },
  };
}
