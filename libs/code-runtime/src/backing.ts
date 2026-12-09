// Error-isolated backing component host and live ESM module loader.

import type {
  BackingComponentContext,
  BackingComponentInstance,
  BackingComponentModule,
  BehaviorInput,
  CodeRuntimeError,
  RenderMode,
} from './types.ts';

export interface GuardedBackingMountOptions {
  moduleName: string;
  module: BackingComponentModule;
  ctx: BackingComponentContext;
  initialProps: Record<string, unknown>;
  initialVariants: Record<string, boolean>;
  onError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
}

export interface GuardedBackingHandle {
  update: (
    nextProps: Record<string, unknown>,
    nextVariants: Record<string, boolean>,
    renderMode: RenderMode,
  ) => void;
  tick: (dt: number, input: BehaviorInput) => void;
  /** Capture optional ephemeral UI state (e.g. open dropdown) safely before a script swap. */
  snapshot: () => unknown;
  /** Restore optional state safely after a script swap (swallows schema-mismatch throws). */
  restore: (state: unknown) => void;
  unmount: () => void;
  getError: () => CodeRuntimeError | null;
}

export function parseErrorLocation(stack?: string): { file?: string; line?: number; column?: number } {
  if (!stack) return {};
  for (const rawLine of stack.split('\n')) {
    // Match V8 / JSC / Firefox frames: `(file:line:col)` or `at file:line:col` or `fn@file:line:col`
    const m =
      rawLine.match(/\(([^()\s]+):(\d+):(\d+)\)/) ??
      rawLine.match(/(?:at\s+|@)([^\s()]+):(\d+):(\d+)/);
    if (m) {
      const file = m[1];
      const line = Number.parseInt(m[2], 10);
      const column = Number.parseInt(m[3], 10);
      if (Number.isFinite(line)) {
        return { file, line, column: Number.isFinite(column) ? column : undefined };
      }
    }
  }
  return {};
}

function toErrorObject(
  moduleName: string,
  phase: CodeRuntimeError['phase'],
  err: unknown,
): CodeRuntimeError {
  if (err instanceof Error) {
    const loc = parseErrorLocation(err.stack);
    return { moduleName, phase, message: err.message, stack: err.stack, ...loc };
  }
  return { moduleName, phase, message: String(err) };
}

/** Render an inline, scoped error card inside the failed mount container only. */
export function renderCodeErrorCard(
  container: HTMLElement,
  err: CodeRuntimeError,
  onRequestAiFix?: (err: CodeRuntimeError) => void,
): void {
  const doc = container.ownerDocument;
  container.textContent = '';
  const card = doc.createElement('div');
  card.setAttribute('data-dotwork-code-error', 'true');
  card.style.padding = '12px 14px';
  card.style.borderRadius = '10px';
  card.style.background = 'rgba(32, 12, 18, 0.94)';
  card.style.border = '1px solid rgba(255, 92, 114, 0.55)';
  card.style.color = '#ffd5da';
  card.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
  card.style.fontSize = '12px';
  card.style.lineHeight = '1.45';
  card.style.display = 'flex';
  card.style.flexDirection = 'column';
  card.style.gap = '6px';

  const loc = err.file ? { file: err.file, line: err.line, column: err.column } : parseErrorLocation(err.stack);
  const locStr =
    loc.file && loc.line !== undefined
      ? loc.column !== undefined
        ? `${loc.file}:${loc.line}:${loc.column}`
        : `${loc.file}:${loc.line}`
      : '';

  const heading = doc.createElement('div');
  heading.style.fontWeight = '600';
  if (locStr) {
    heading.setAttribute('data-dotwork-error-location', locStr);
    heading.textContent = `Code Error in ${err.moduleName} (${err.phase}) — ${locStr}`;
  } else {
    heading.textContent = `Code Error in ${err.moduleName} (${err.phase})`;
  }
  card.appendChild(heading);

  const msg = doc.createElement('div');
  msg.textContent = err.message;
  card.appendChild(msg);

  if (onRequestAiFix) {
    const btn = doc.createElement('button');
    btn.type = 'button';
    btn.textContent = 'Fix with AI';
    btn.style.alignSelf = 'flex-start';
    btn.style.padding = '4px 10px';
    btn.style.borderRadius = '999px';
    btn.style.border = '1px solid rgba(255, 160, 174, 0.45)';
    btn.style.background = 'rgba(255, 92, 114, 0.18)';
    btn.style.color = '#fff';
    btn.style.cursor = 'pointer';
    btn.addEventListener('click', () => onRequestAiFix(err));
    card.appendChild(btn);
  }

  container.appendChild(card);
}

/** Remove any non-destructive canvas fault overlay without disturbing the sibling `<canvas>`. */
export function clearCanvasErrorOverlay(container: HTMLElement | null | undefined): void {
  if (!container) return;
  const existing = container.querySelectorAll?.('[data-dotwork-code-error-overlay="true"]');
  if (!existing) return;
  for (const el of Array.from(existing)) {
    el.remove();
  }
}

/**
 * Render a non-destructive floating fault overlay above a `<canvas>` engine without clearing
 * or unmounting the underlying `<canvas>` node (preserving HMR & Retry recovery).
 */
export function renderCanvasErrorOverlay(
  container: HTMLElement,
  err: CodeRuntimeError,
  opts?: {
    onRequestAiFix?: (err: CodeRuntimeError) => void;
    onRetry?: () => void;
  },
): void {
  const doc = container.ownerDocument;
  clearCanvasErrorOverlay(container);

  const backdrop = doc.createElement('div');
  backdrop.setAttribute('data-dotwork-code-error-overlay', 'true');
  backdrop.style.position = 'absolute';
  backdrop.style.inset = '0';
  backdrop.style.zIndex = '25';
  backdrop.style.display = 'flex';
  backdrop.style.alignItems = 'center';
  backdrop.style.justifyContent = 'center';
  backdrop.style.padding = '24px';
  backdrop.style.background = 'rgba(10, 10, 14, 0.72)';
  backdrop.style.backdropFilter = 'blur(8px)';
  backdrop.style.pointerEvents = 'auto';

  const card = doc.createElement('div');
  card.setAttribute('data-dotwork-code-error', 'true');
  card.style.maxWidth = '460px';
  card.style.width = '100%';
  card.style.padding = '16px 18px';
  card.style.borderRadius = '12px';
  card.style.background = 'rgba(26, 14, 20, 0.96)';
  card.style.border = '1px solid rgba(248, 113, 113, 0.45)';
  card.style.boxShadow = '0 18px 48px rgba(0, 0, 0, 0.55)';
  card.style.color = '#ffe4e6';
  card.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
  card.style.fontSize = '12px';
  card.style.lineHeight = '1.5';
  card.style.display = 'flex';
  card.style.flexDirection = 'column';
  card.style.gap = '10px';

  const loc = err.file ? { file: err.file, line: err.line, column: err.column } : parseErrorLocation(err.stack);
  const locStr =
    loc.file && loc.line !== undefined
      ? loc.column !== undefined
        ? `${loc.file}:${loc.line}:${loc.column}`
        : `${loc.file}:${loc.line}`
      : loc.file ?? '';

  const heading = doc.createElement('div');
  heading.style.fontWeight = '600';
  heading.style.fontSize = '12.5px';
  if (locStr) {
    heading.setAttribute('data-dotwork-error-location', locStr);
    heading.textContent = `Engine Error · ${err.moduleName} (${err.phase}) — ${locStr}`;
  } else {
    heading.textContent = `Engine Error · ${err.moduleName} (${err.phase})`;
  }
  card.appendChild(heading);

  const msg = doc.createElement('div');
  msg.style.wordBreak = 'break-word';
  msg.style.opacity = '0.92';
  msg.textContent = err.message;
  card.appendChild(msg);

  if (opts?.onRequestAiFix || opts?.onRetry) {
    const actions = doc.createElement('div');
    actions.style.display = 'flex';
    actions.style.alignItems = 'center';
    actions.style.gap = '8px';
    actions.style.marginTop = '2px';

    if (opts.onRequestAiFix) {
      const fixBtn = doc.createElement('button');
      fixBtn.type = 'button';
      fixBtn.setAttribute('data-testid', 'engine-error-fix-ai');
      fixBtn.textContent = '✦ Fix with AI';
      fixBtn.style.height = '30px';
      fixBtn.style.padding = '0 12px';
      fixBtn.style.borderRadius = '7px';
      fixBtn.style.border = '1px solid rgba(251, 113, 133, 0.55)';
      fixBtn.style.background = 'rgba(244, 63, 94, 0.24)';
      fixBtn.style.color = '#ffffff';
      fixBtn.style.fontFamily = 'inherit';
      fixBtn.style.fontSize = '11.5px';
      fixBtn.style.fontWeight = '600';
      fixBtn.style.cursor = 'pointer';
      fixBtn.addEventListener('click', () => opts.onRequestAiFix?.(err));
      actions.appendChild(fixBtn);
    }

    if (opts.onRetry) {
      const retryBtn = doc.createElement('button');
      retryBtn.type = 'button';
      retryBtn.setAttribute('data-testid', 'engine-error-retry');
      retryBtn.textContent = 'Retry';
      retryBtn.style.height = '30px';
      retryBtn.style.padding = '0 12px';
      retryBtn.style.borderRadius = '7px';
      retryBtn.style.border = '1px solid rgba(255, 255, 255, 0.16)';
      retryBtn.style.background = 'rgba(255, 255, 255, 0.08)';
      retryBtn.style.color = '#f8fafc';
      retryBtn.style.fontFamily = 'inherit';
      retryBtn.style.fontSize = '11.5px';
      retryBtn.style.fontWeight = '500';
      retryBtn.style.cursor = 'pointer';
      retryBtn.addEventListener('click', () => opts.onRetry?.());
      actions.appendChild(retryBtn);
    }

    card.appendChild(actions);
  }

  backdrop.appendChild(card);
  container.appendChild(backdrop);
}

/**
 * Mount a backing widget inside a fault-isolated boundary so a broken script
 * renders an inline error card on its own node without crashing the Designer.
 */
export function mountGuardedBackingComponent(
  options: GuardedBackingMountOptions,
): GuardedBackingHandle {
  let instance: BackingComponentInstance | null = null;
  let currentError: CodeRuntimeError | null = null;
  let disposed = false;

  const fail = (phase: CodeRuntimeError['phase'], err: unknown) => {
    currentError = toErrorObject(options.moduleName, phase, err);
    instance = null;
    renderCodeErrorCard(options.ctx.el, currentError, options.onRequestAiFix);
    options.onError?.(currentError);
  };

  try {
    const mounted = options.module.mount(
      options.ctx,
      options.initialProps,
      options.initialVariants,
    );
    instance = mounted ?? {};
  } catch (err) {
    fail('mount', err);
  }

  return {
    update(nextProps, nextVariants, renderMode) {
      if (disposed || currentError) return;
      options.ctx.renderMode = renderMode;
      try {
        instance?.update?.(nextProps, nextVariants, renderMode);
      } catch (err) {
        fail('update', err);
      }
    },
    tick(dt, input) {
      if (disposed || currentError) return;
      try {
        instance?.tick?.(dt, input);
      } catch (err) {
        fail('tick', err);
      }
    },
    snapshot() {
      if (disposed || currentError) return undefined;
      try {
        return instance?.snapshot?.();
      } catch {
        return undefined;
      }
    },
    restore(state) {
      if (disposed || currentError || state === undefined) return;
      try {
        instance?.restore?.(state);
      } catch {
        // Ignore state-shape drift across historical script versions; keep clean default state.
      }
    },
    unmount() {
      if (disposed) return;
      disposed = true;
      try {
        instance?.unmount?.();
      } catch (err) {
        options.onError?.(toErrorObject(options.moduleName, 'unmount', err));
      } finally {
        instance = null;
      }
    },
    getError: () => currentError,
  };
}

const MAX_CACHED_CODE_MODULES = 128;
const CODE_MODULE_BY_KEY = new Map<string, Promise<BackingComponentModule>>();
const CODE_MODULE_BY_SOURCE_HASH = new Map<string, BackingComponentModule>();

function hashSourceText(src: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x9e3779b9;
  for (let i = 0; i < src.length; i += 1) {
    const c = src.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 16777619) >>> 0;
    h2 = Math.imul(h2 ^ (c + i), 2246822519) >>> 0;
  }
  return `${src.length.toString(36)}:${h1.toString(36)}:${h2.toString(36)}`;
}

function cacheInsert<K, V>(map: Map<K, V>, key: K, value: V): void {
  if (map.size >= MAX_CACHED_CODE_MODULES) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
  map.set(key, value);
}

/**
 * Load a live or historical ESM backing component from a bundled server URL (`code-esm/<path>`).
 *
 * Deduplicates BOTH by content hash (`contentHash`) and by fetched JS source hash so scrubbing
 * across 1,000 beats never leaks duplicate V8/JSC `import(blobUrl)` module graphs!
 */
export async function loadCodeModule(
  esmUrl: string,
  contentHash?: string | number,
): Promise<BackingComponentModule> {
  const hashKey =
    typeof contentHash === 'string' && contentHash.trim().length > 0
      ? `${esmUrl}::${contentHash.trim()}`
      : null;
  if (hashKey) {
    const cached = CODE_MODULE_BY_KEY.get(hashKey);
    if (cached) return cached;
  }

  const loader = (async (): Promise<BackingComponentModule> => {
    const sep = esmUrl.includes('?') ? '&' : '?';
    const finalUrl =
      contentHash !== undefined
        ? `${esmUrl}${sep}h=${encodeURIComponent(String(contentHash))}`
        : esmUrl;
    const resp = await fetch(finalUrl, { cache: hashKey ? 'force-cache' : 'no-store' });
    if (!resp.ok) {
      let detail = `HTTP ${resp.status}`;
      try {
        const json = (await resp.json()) as { error?: string; diagnostics?: Array<{ message: string }> };
        if (json.diagnostics && json.diagnostics.length > 0) {
          detail = json.diagnostics.map((d) => d.message).join('; ');
        } else if (json.error) {
          detail = json.error;
        }
      } catch {
        // keep status fallback
      }
      throw new Error(`Failed to load ${esmUrl}: ${detail}`);
    }
    const source = await resp.text();
    const srcHash = hashSourceText(source);
    const existing = CODE_MODULE_BY_SOURCE_HASH.get(srcHash);
    if (existing) {
      return existing;
    }
    const blob = new Blob([source], { type: 'application/javascript' });
    const blobUrl = URL.createObjectURL(blob);
    try {
      const mod = (await import(/* @vite-ignore */ blobUrl)) as Partial<BackingComponentModule> & {
        default?: Partial<BackingComponentModule>;
      };
      const resolved = typeof mod.mount === 'function' ? mod : mod.default;
      if (!resolved || typeof resolved.mount !== 'function') {
        throw new Error(`Module ${esmUrl} does not export a mount(ctx, props, variants) function.`);
      }
      const wrapped: BackingComponentModule = { mount: resolved.mount };
      cacheInsert(CODE_MODULE_BY_SOURCE_HASH, srcHash, wrapped);
      return wrapped;
    } finally {
      URL.revokeObjectURL(blobUrl);
    }
  })();

  if (hashKey) {
    cacheInsert(CODE_MODULE_BY_KEY, hashKey, loader);
    loader.catch(() => {
      if (CODE_MODULE_BY_KEY.get(hashKey) === loader) {
        CODE_MODULE_BY_KEY.delete(hashKey);
      }
    });
  }
  return loader;
}
