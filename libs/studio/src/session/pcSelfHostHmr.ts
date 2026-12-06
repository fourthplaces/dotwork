// Hardened Paperclip Live CSS Overlay Controller (per-file atomic whole-sheet replacement).
//
// Design invariants (hardened against Claude + Codex adversarial review):
// 1. Whole-sheet per-file replacement (never additive/indexed overlays) — deletions always work.
// 2. Disables matching Vite `<style data-vite-dev-id>` while the live overlay owns `file`,
//    and drops the overlay once Vite confirms matching `styleHash`.
// 3. Monotonic `{ baseRev, rev, styleHash }` checks: returns `needsResync: true` on drift.
// 4. Last-known-good retention: `ok: false` envelopes keep the last valid sheet mounted.
// 5. External Safe Mode: `?pcSafe=1` + capture-phase `⌘⇧.` key chord on `document` +
//    Shadow DOM inline-styled reset pill (immune to broken host CSS). Never persists across reloads.

export interface LiveCssEnvelope {
  protocolVersion: number;
  target: string;
  file: string;
  baseRev: number;
  rev: number;
  actorId?: string | null;
  tier: 'noOp' | 'styleOnly' | 'structural';
  structuralFingerprint: string;
  styleHash: string;
  stylePayload?: string | null;
  ok: boolean;
  error?: string | null;
}

export interface LiveApplyResult {
  applied: boolean;
  needsResync?: boolean;
  reason?: 'safe_mode' | 'compile_error' | 'noop' | 'base_rev_mismatch' | 'no_payload' | 'no_dom';
}

interface MountedFileOverlay {
  file: string;
  rev: number;
  styleHash: string;
  styleEl: HTMLStyleElement;
  disabledViteEls: HTMLStyleElement[];
}

export interface LiveCssOverlayController {
  /** Apply a per-file whole-sheet envelope from `paperclip-live`. */
  applyEnvelope(env: LiveCssEnvelope): LiveApplyResult;
  /** Drop the live overlay for `file` once the bundler confirms it applied `styleHash`. */
  confirmBundlerHash(file: string, styleHash: string): boolean;
  /** Immediately clear all live overlays and re-enable Vite sheets; suppresses further overlays. */
  enterSafeMode(): void;
  /** Re-enable live overlays after exiting Safe Mode. */
  exitSafeMode(): void;
  isSafeMode(): boolean;
  activeFileCount(): number;
  /** Remove all overlays, restore Vite sheets, and detach listeners. */
  dispose(): void;
}

function normalizeFileSuffix(file: string): string {
  const clean = file.replace(/\\/g, '/').replace(/^\.\//, '');
  return clean.endsWith('.css') ? clean : `${clean}.css`;
}

function queryViteStyleElements(doc: Document, file: string): HTMLStyleElement[] {
  if (typeof doc.querySelectorAll !== 'function') return [];
  const suffix = normalizeFileSuffix(file);
  const found: HTMLStyleElement[] = [];
  const styles = doc.querySelectorAll('style[data-vite-dev-id]');
  for (let i = 0; i < styles.length; i += 1) {
    const el = styles[i] as HTMLStyleElement;
    const devId = (el.getAttribute('data-vite-dev-id') ?? '').replace(/\\/g, '/');
    if (devId.endsWith(`/${suffix}`) || devId === suffix || devId.endsWith(suffix)) {
      found.push(el);
    }
  }
  return found;
}

function isUrlSafeModeEnabled(): boolean {
  if (typeof window === 'undefined' || !window.location?.search) return false;
  try {
    const params = new URLSearchParams(window.location.search);
    return params.get('pcSafe') === '1' || params.get('pcSafe') === 'true';
  } catch {
    return false;
  }
}

export interface PickedPcSource {
  file: string;
  component: string;
  sourceId: string;
}

export function parsePcSourceAttr(raw: string | null | undefined): PickedPcSource | null {
  if (!raw) return null;
  const parts = raw.split(':');
  if (parts.length < 3) return null;
  const file = parts[0]?.trim() ?? '';
  const component = parts[1]?.trim() ?? '';
  const sourceId = parts.slice(2).join(':').trim();
  if (!file || !component || !sourceId) return null;
  // Reject path traversal outside workspace
  if (file.includes('..') || file.startsWith('/')) return null;
  return { file, component, sourceId };
}

export function createLiveCssOverlayController(options?: {
  doc?: Document;
  initialSafeMode?: boolean;
  showSafeModePill?: boolean;
  onSafeModeChanged?: (safe: boolean) => void;
  /** Optional `⌥`-click reverse element picker callback for elements carrying `data-pc-source`. */
  onPickSource?: (picked: PickedPcSource) => void;
}): LiveCssOverlayController {
  const doc = options?.doc ?? (typeof document !== 'undefined' ? document : null);
  let safeMode = options?.initialSafeMode ?? isUrlSafeModeEnabled();
  const overlays = new Map<string, MountedFileOverlay>();
  let pillHost: HTMLElement | null = null;
  let disposed = false;

  const updateSafePill = () => {
    if (!doc?.body || options?.showSafeModePill === false) return;
    const count = overlays.size;
    if (count === 0) {
      pillHost?.remove();
      pillHost = null;
      return;
    }
    if (!pillHost) {
      pillHost = doc.createElement('div');
      pillHost.setAttribute('data-pc-live-safe-pill', 'true');
      pillHost.style.position = 'fixed';
      pillHost.style.left = '12px';
      pillHost.style.bottom = '12px';
      pillHost.style.zIndex = '2147483647';
      pillHost.style.pointerEvents = 'auto';

      const container: ShadowRoot | HTMLElement =
        typeof pillHost.attachShadow === 'function'
          ? pillHost.attachShadow({ mode: 'open' })
          : pillHost;
      const btn = doc.createElement('button');
      btn.type = 'button';
      btn.setAttribute('data-testid', 'pc-live-safe-reset');
      btn.setAttribute(
        'style',
        'all:initial;font-family:-apple-system,BlinkMacSystemFont,Inter,sans-serif;font-size:11px;font-weight:600;color:#f3f2ed;background:rgba(15,15,20,0.92);border:1px solid rgba(110,231,183,0.45);border-radius:999px;padding:5px 10px;cursor:pointer;box-shadow:0 4px 16px rgba(0,0,0,0.4);display:inline-flex;align-items:center;gap:6px;',
      );
      btn.textContent = `Paperclip Live (${count}) · Reset ⌘⇧.`;
      btn.addEventListener('click', () => enterSafeMode());
      container.appendChild(btn);
      doc.body.appendChild(pillHost);
    } else {
      const root = pillHost.shadowRoot ?? pillHost;
      const btn = root.querySelector('button');
      if (btn) btn.textContent = `Paperclip Live (${count}) · Reset ⌘⇧.`;
    }
  };

  const dropFileOverlay = (file: string) => {
    const existing = overlays.get(file);
    if (!existing) return;
    for (const el of existing.disabledViteEls) {
      el.disabled = false;
    }
    existing.styleEl.remove();
    overlays.delete(file);
    updateSafePill();
  };

  const clearAllOverlays = () => {
    for (const key of Array.from(overlays.keys())) {
      dropFileOverlay(key);
    }
  };

  const enterSafeMode = () => {
    safeMode = true;
    clearAllOverlays();
    options?.onSafeModeChanged?.(true);
  };

  const exitSafeMode = () => {
    safeMode = false;
    options?.onSafeModeChanged?.(false);
  };

  // Capture-phase escape hatch on `document`: works even if broken CSS hides all panels.
  const onKeyDown = (e: KeyboardEvent) => {
    if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key === '.') {
      e.preventDefault();
      e.stopPropagation();
      enterSafeMode();
    }
  };
  if (doc && typeof doc.addEventListener === 'function') {
    doc.addEventListener('keydown', onKeyDown, true);
  }

  // Optional `⌥`-click reverse element picker for dev builds carrying `data-pc-source`.
  const onAltClick = (e: MouseEvent) => {
    if (!options?.onPickSource || !e.altKey) return;
    const target = e.target as HTMLElement | null;
    const matchedEl =
      target && typeof target.closest === 'function'
        ? (target.closest('[data-pc-source]') as HTMLElement | null)
        : null;
    const parsed = parsePcSourceAttr(matchedEl?.getAttribute('data-pc-source'));
    if (parsed) {
      e.preventDefault();
      e.stopPropagation();
      options.onPickSource(parsed);
    }
  };
  if (doc && options?.onPickSource && typeof doc.addEventListener === 'function') {
    doc.addEventListener('click', onAltClick, true);
  }

  return {
    applyEnvelope(env: LiveCssEnvelope): LiveApplyResult {
      if (disposed || !doc?.head) return { applied: false, reason: 'no_dom' };
      if (safeMode) return { applied: false, reason: 'safe_mode' };
      if (!env.ok) {
        // Keep last-known-good sheet mounted — never blank the UI on parse/compile error.
        return { applied: false, reason: 'compile_error' };
      }
      if (env.tier === 'noOp') return { applied: false, reason: 'noop' };
      if (env.stylePayload == null) return { applied: false, reason: 'no_payload' };

      const existing = overlays.get(env.file);
      if (env.baseRev !== 0 && existing && existing.rev !== env.baseRev) {
        return { applied: false, needsResync: true, reason: 'base_rev_mismatch' };
      }

      if (existing) {
        existing.styleEl.textContent = env.stylePayload;
        existing.rev = env.rev;
        existing.styleHash = env.styleHash;
        return { applied: true };
      }

      const viteEls = queryViteStyleElements(doc, env.file);
      for (const el of viteEls) {
        el.disabled = true;
      }

      const styleEl = doc.createElement('style');
      styleEl.setAttribute('data-pc-live-file', env.file);
      styleEl.setAttribute('data-pc-live-rev', String(env.rev));
      styleEl.textContent = env.stylePayload;
      doc.head.appendChild(styleEl);

      overlays.set(env.file, {
        file: env.file,
        rev: env.rev,
        styleHash: env.styleHash,
        styleEl,
        disabledViteEls: viteEls,
      });
      updateSafePill();
      return { applied: true };
    },

    confirmBundlerHash(file: string, styleHash: string): boolean {
      const existing = overlays.get(file);
      if (!existing || existing.styleHash !== styleHash) return false;
      dropFileOverlay(file);
      return true;
    },

    enterSafeMode,
    exitSafeMode,
    isSafeMode: () => safeMode,
    activeFileCount: () => overlays.size,

    dispose() {
      if (disposed) return;
      disposed = true;
      clearAllOverlays();
      if (doc && typeof doc.removeEventListener === 'function') {
        doc.removeEventListener('keydown', onKeyDown, true);
        if (options?.onPickSource) {
          doc.removeEventListener('click', onAltClick, true);
        }
      }
    },
  };
}

export interface LivePcScreenNode {
  region: string;
  role: string;
  label: string;
  iconHint?: string;
  state?: string;
  pcFile: string;
  pcComponent: string;
  pcSourceId: string;
  rect?: [number, number, number, number];
}

function classifyViewportRegion(
  rect: { left: number; top: number; width: number; height: number },
  vw: number,
  vh: number,
  role: string,
): string {
  if (role === 'dialog' || role === 'menu' || role === 'listbox') return 'overlay';
  const cx = (rect.left + rect.width * 0.5) / Math.max(vw, 1);
  const cy = (rect.top + rect.height * 0.5) / Math.max(vh, 1);
  if (cy <= 0.11) {
    if (cx <= 0.24) return 'top-left';
    if (cx >= 0.72) return 'top-right';
    return 'top-bar';
  }
  if (cy >= 0.86) {
    if (cx <= 0.24) return 'bottom-left';
    if (cx >= 0.76) return 'bottom-right';
    return 'bottom-toolbar';
  }
  if (cx <= 0.22) return 'left-panel';
  if (cx >= 0.76) return 'right-panel';
  return 'center-stage';
}

function inferDomRole(el: Element): string {
  const explicit = el.getAttribute('role')?.trim();
  if (explicit) return explicit;
  const tag = el.tagName.toLowerCase();
  if (tag === 'button') return 'button';
  if (tag === 'a') return 'link';
  if (tag === 'input' || tag === 'textarea') return 'textbox';
  if (tag === 'aside') return 'complementary';
  if (tag === 'nav') return 'navigation';
  if (tag === 'dialog') return 'dialog';
  return 'region';
}

/**
 * Walk visible `[data-pc-source]` elements in the live DOM to produce an ultra-compact
 * spatial ARIA + Paperclip source map (~250 tokens) for 1-hop LLM visual grounding.
 */
export function captureLivePcScreenMap(
  docOverride?: Document | null,
  maxNodes = 72,
): LivePcScreenNode[] {
  const doc = docOverride ?? (typeof document !== 'undefined' ? document : null);
  if (!doc || typeof doc.querySelectorAll !== 'function') return [];
  const vw = typeof window !== 'undefined' ? window.innerWidth || 1280 : 1280;
  const vh = typeof window !== 'undefined' ? window.innerHeight || 800 : 800;

  const els = doc.querySelectorAll('[data-pc-source]');
  const out: LivePcScreenNode[] = [];
  const seen = new Set<string>();

  for (let i = 0; i < els.length && out.length < maxNodes; i += 1) {
    const el = els[i];
    if (!el || typeof el.getBoundingClientRect !== 'function') continue;
    const picked = parsePcSourceAttr(el.getAttribute('data-pc-source'));
    if (!picked) continue;

    const r = el.getBoundingClientRect();
    if (r.width <= 1 || r.height <= 1) continue;
    if (r.right < 0 || r.bottom < 0 || r.left > vw || r.top > vh) continue;

    const role = inferDomRole(el);
    const ariaLabel = el.getAttribute('aria-label')?.trim() ?? '';
    const title = el.getAttribute('title')?.trim() ?? '';
    const placeholder = el.getAttribute('placeholder')?.trim() ?? '';
    const text = (el.textContent ?? '').replace(/\s+/g, ' ').trim();
    const label = (ariaLabel || title || placeholder || text).slice(0, 64);

    const iconEl = el.hasAttribute('data-icon') ? el : el.querySelector('[data-icon]');
    const iconHint =
      iconEl?.getAttribute('data-icon')?.trim() ||
      el.getAttribute('data-testid')?.trim() ||
      undefined;

    // Skip generic container wrappers that carry no label, no icon, and no interactive role
    const interactive =
      role === 'button' ||
      role === 'tab' ||
      role === 'toolbar' ||
      role === 'textbox' ||
      role === 'dialog' ||
      role === 'menu' ||
      role === 'status' ||
      role === 'link';
    if (!interactive && !label && !iconHint) continue;

    const states: string[] = [];
    if (el.getAttribute('aria-pressed') === 'true') states.push('pressed');
    if (el.getAttribute('aria-selected') === 'true') states.push('selected');
    if (el.hasAttribute('disabled') || el.getAttribute('aria-disabled') === 'true') {
      states.push('disabled');
    }
    const state = states.length > 0 ? states.join(',') : undefined;
    const region = classifyViewportRegion(r, vw, vh, role);

    const dedupeKey = `${region}|${role}|${label}|${iconHint ?? ''}|${picked.file}:${picked.component}`;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);

    const round3 = (n: number) => Math.round(n * 1000) / 1000;
    out.push({
      region,
      role,
      label,
      ...(iconHint ? { iconHint } : {}),
      ...(state ? { state } : {}),
      pcFile: picked.file,
      pcComponent: picked.component,
      pcSourceId: picked.sourceId,
      rect: [
        round3(Math.max(0, r.left / Math.max(vw, 1))),
        round3(Math.max(0, r.top / Math.max(vh, 1))),
        round3(Math.min(1, r.width / Math.max(vw, 1))),
        round3(Math.min(1, r.height / Math.max(vh, 1))),
      ],
    });
  }

  return out;
}
