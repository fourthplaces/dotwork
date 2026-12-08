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

/**
 * Load a live ESM backing component from a bundled server URL (`code-esm/<path>`)
 * with cache-busting revision tag and structured diagnostic errors.
 */
export async function loadCodeModule(
  esmUrl: string,
  cacheBust?: string | number,
): Promise<BackingComponentModule> {
  const sep = esmUrl.includes('?') ? '&' : '?';
  const finalUrl = cacheBust !== undefined ? `${esmUrl}${sep}v=${encodeURIComponent(String(cacheBust))}` : esmUrl;
  const resp = await fetch(finalUrl, { cache: 'no-store' });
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
    return { mount: resolved.mount };
  } finally {
    URL.revokeObjectURL(blobUrl);
  }
}
