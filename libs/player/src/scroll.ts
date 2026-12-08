// Critically damped scroll spring, viewport/element scroll measurement, and CSS custom-property
// color resolution for @dotwork/player. Runs entirely outside React's render loop (zero re-renders).

import { normalizeColor } from './bundle.ts';

/** Analytic critically damped spring follower (no overshoot, frame-rate independent). */
export class ScrollSpring {
  value: number;
  velocity = 0;
  target: number;
  /** Time constant in seconds (e.g. `0.14`). `<= 0` snaps immediately. */
  smooth: number;

  constructor(initial = 0, smooth = 0.14) {
    this.value = initial;
    this.target = initial;
    this.smooth = smooth;
  }

  setTarget(next: number, snap = false): void {
    const clamped = Math.max(0, Math.min(1, Number.isFinite(next) ? next : 0));
    this.target = clamped;
    if (snap || this.smooth <= 0) {
      this.value = clamped;
      this.velocity = 0;
    }
  }

  /** Advance by `dt` seconds. Returns `true` if still moving. */
  step(dt: number, snap = false): boolean {
    if (snap || this.smooth <= 0) {
      this.value = this.target;
      this.velocity = 0;
      return false;
    }
    const h = Math.max(0, Math.min(dt, 0.1));
    const omega = 2 / Math.max(0.001, this.smooth);
    const x = this.value - this.target;
    const exp = Math.exp(-omega * h);
    const nextX = (x + (this.velocity + omega * x) * h) * exp;
    const nextV = (this.velocity - (this.velocity + omega * x) * omega * h) * exp;
    if (Math.abs(nextX) < 1e-4 && Math.abs(nextV) < 1e-4) {
      this.value = this.target;
      this.velocity = 0;
      return false;
    }
    this.value = Math.max(0, Math.min(1, this.target + nextX));
    this.velocity = nextV;
    return true;
  }
}

/**
 * Resolve a color string that may use CSS custom properties (`var(--name)` or `var(--name, #fallback)`)
 * against `element` (falling back to `document.documentElement`), returning normalized `#rrggbb`.
 */
export function resolveCssColor(
  input: string,
  element?: Element | null,
  seen: Set<string> = new Set(),
  depth = 0,
): string {
  if (depth > 16) {
    throw new RangeError(`CSS custom property resolution exceeded max depth for "${input}".`);
  }
  const trimmed = input.trim();
  const varMatch = /^var\(\s*(--[^,\s)]+)\s*(?:,\s*(.+))?\)$/.exec(trimmed);
  if (!varMatch) return normalizeColor(trimmed);

  const prop = varMatch[1]!;
  if (seen.has(prop)) {
    throw new RangeError(`Circular CSS custom property reference detected for "${prop}".`);
  }
  const nextSeen = new Set(seen);
  nextSeen.add(prop);
  const fallback = varMatch[2]?.trim();
  let resolved = '';
  if (typeof getComputedStyle === 'function') {
    if (element) {
      resolved = getComputedStyle(element).getPropertyValue(prop).trim();
    }
    if (!resolved && typeof document !== 'undefined' && document.documentElement) {
      resolved = getComputedStyle(document.documentElement).getPropertyValue(prop).trim();
    }
  }
  if (resolved) {
    // Support nested var(--a) -> var(--b)
    return resolved.startsWith('var(')
      ? resolveCssColor(resolved, element, nextSeen, depth + 1)
      : normalizeColor(resolved);
  }
  if (fallback) {
    return fallback.startsWith('var(')
      ? resolveCssColor(fallback, element, nextSeen, depth + 1)
      : normalizeColor(fallback);
  }
  throw new RangeError(`CSS custom property "${prop}" resolved to empty and has no fallback.`);
}

export function isCssVarColor(input: string): boolean {
  return /^\s*var\(\s*--/.test(input);
}

/** Measure normalized scroll progress in `[0, 1]` for the viewport or a target container element. */
export function measureScrollProgress(mode: 'viewport' | 'element', targetEl?: Element | null): number {
  if (typeof window === 'undefined' || typeof document === 'undefined') return 0;

  if (mode === 'element' && targetEl) {
    const rect = targetEl.getBoundingClientRect();
    const vh = window.innerHeight || document.documentElement.clientHeight || 1;
    const travel = rect.height - vh;
    if (travel > 1) {
      return Math.max(0, Math.min(1, -rect.top / travel));
    }
    // Short element: progress from entering bottom of viewport to leaving top.
    const span = vh + rect.height;
    return span > 0 ? Math.max(0, Math.min(1, (vh - rect.top) / span)) : 0;
  }

  const doc = document.documentElement;
  const maxScroll = Math.max(0, (doc.scrollHeight || 0) - (window.innerHeight || doc.clientHeight || 0));
  if (maxScroll <= 0) return 0;
  const y = window.scrollY ?? window.pageYOffset ?? doc.scrollTop ?? 0;
  return Math.max(0, Math.min(1, y / maxScroll));
}

export interface ScrollBindOptions {
  /** `'viewport'` tracks whole-page scroll; `'element'` tracks `target` traversal. */
  mode?: 'viewport' | 'element';
  /** Target element or CSS selector when `mode` is `'element'` (or omitted with a target). */
  target?: Element | string | null;
  /** Driver id to feed (default `'scroll'`). */
  driver?: string;
  /** Critically damped spring smoothing time constant in seconds (default `0.24`, `0` snaps). */
  smooth?: number;
  /** Optional callback whenever the smoothed value changes (with instantaneous spring velocity). */
  onProgress?: (value: number, velocity: number) => void;
}

export interface ScrollDriverSink {
  setDriver(id: string, value: number | (() => number)): void;
  /** Optional wake hook so a single player rAF renders in-phase with the spring. */
  requestFrame?(): void;
}

/**
 * Bind page or element scroll progress (`0..1`) through a critically damped spring into a player's
 * driver (default `'scroll'`) using passive listeners and in-phase vsync stepping (zero extra rAF
 * latency and zero DOM/React re-renders).
 */
export function bindScrollDriver(player: ScrollDriverSink, opts: ScrollBindOptions = {}): () => void {
  if (typeof window === 'undefined' || typeof document === 'undefined') return () => {};

  const driver = opts.driver ?? 'scroll';
  const smooth = opts.smooth ?? 0.24;
  const resolveTarget = (): Element | null => {
    if (!opts.target) return null;
    if (typeof opts.target === 'string') return document.querySelector(opts.target);
    return opts.target;
  };
  const mode: 'viewport' | 'element' = opts.mode ?? (opts.target ? 'element' : 'viewport');

  const reducedMotion = () =>
    typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  const initial = measureScrollProgress(mode, resolveTarget());
  const spring = new ScrollSpring(initial, smooth);
  let lastNow: number | null = null;
  let lastReported = -1;
  let stopped = false;

  const report = (value: number, velocity: number) => {
    if (Math.abs(value - lastReported) > 1e-5 || Math.abs(velocity) > 1e-4) {
      lastReported = value;
      opts.onProgress?.(value, velocity);
    }
  };

  // In-phase poller: called by PlayerImpl.tick right before session.frame() on the exact same vsync.
  const poll = (): number => {
    if (stopped) return spring.value;
    const now = performance.now();
    const dt = lastNow === null ? 1 / 60 : Math.min((now - lastNow) / 1000, 0.1);
    lastNow = now;
    const snap = reducedMotion() || smooth <= 0;
    const moving = spring.step(dt, snap);
    report(spring.value, spring.velocity);
    if (moving) {
      player.requestFrame?.();
    } else {
      lastNow = null;
    }
    return spring.value;
  };

  // Seed the initial value and register the in-phase poller.
  player.setDriver(driver, spring.value);
  report(spring.value, 0);
  if (typeof player.requestFrame === 'function') {
    player.setDriver(driver, poll);
  }

  let fallbackRafId = 0;
  const fallbackTick = () => {
    fallbackRafId = 0;
    if (stopped) return;
    const now = performance.now();
    const dt = lastNow === null ? 1 / 60 : Math.min((now - lastNow) / 1000, 0.1);
    lastNow = now;
    const snap = reducedMotion() || smooth <= 0;
    const moving = spring.step(dt, snap);
    player.setDriver(driver, spring.value);
    report(spring.value, spring.velocity);
    if (moving) {
      fallbackRafId = requestAnimationFrame(fallbackTick);
    } else {
      lastNow = null;
    }
  };

  const onScrollOrResize = () => {
    if (stopped) return;
    const target = measureScrollProgress(mode, resolveTarget());
    const snap = reducedMotion() || smooth <= 0;
    spring.setTarget(target, snap);
    if (snap) {
      if (typeof player.requestFrame === 'function') {
        player.requestFrame();
      } else {
        player.setDriver(driver, spring.value);
      }
      report(spring.value, 0);
      return;
    }
    if (typeof player.requestFrame === 'function') {
      player.requestFrame();
    } else if (!fallbackRafId) {
      lastNow = null;
      fallbackRafId = requestAnimationFrame(fallbackTick);
    }
  };

  window.addEventListener('scroll', onScrollOrResize, { passive: true });
  window.addEventListener('resize', onScrollOrResize, { passive: true });

  return () => {
    stopped = true;
    if (fallbackRafId) cancelAnimationFrame(fallbackRafId);
    window.removeEventListener('scroll', onScrollOrResize);
    window.removeEventListener('resize', onScrollOrResize);
  };
}
