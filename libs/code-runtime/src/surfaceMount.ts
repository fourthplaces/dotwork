// Canonical imperative custom-engine surface mounter for `@dotwork/code-runtime`.
// Shared by `<DotworkSurface />` (`@dotwork/player`), headless visual verification
// (`bootMatrixMounts`), and direct framework-agnostic (vanilla/Vue/Svelte/Solid) consumers.

import {
  RenderEngineRegistry,
  type RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import type { SnapshotCapableHost } from './defineWebEngine.ts';
import { guardEnginePlugin } from './engineLoader.ts';
import type { CodeRuntimeError } from './types.ts';

export type CustomEngineModuleExport =
  | RenderEnginePlugin
  | { default?: RenderEnginePlugin; plugin?: RenderEnginePlugin; engine?: RenderEnginePlugin };

export type CustomEngineModule =
  | CustomEngineModuleExport
  | (() => Promise<CustomEngineModuleExport>);

export interface MountCustomEngineSurfaceOptions {
  /** Component / design name reported to the engine host (defaults to `plugin.targetId`). */
  componentName?: string;
  /** Optional source file path for formatted shader/runtime error messages. */
  sourceFile?: string;
  /** Optional shared `RenderEngineRegistry` (defaults to a fresh registry). */
  registry?: RenderEngineRegistry;
  /** Surface slot identifier passed to `attachSurfaceElement` (default `'surface'`). */
  surfaceId?: string;
  /** Typed mount params forwarded to `scene.params`. */
  params?: Record<string, unknown>;
  /** Optional live CSS token map (e.g. `{ accent: 'var(--dw-accent)' }`). */
  tokens?: Record<string, string>;
  /** Active variant flags or values (`scene.variants`). */
  variants?: Record<string, boolean | string>;
  /** Continuous numeric driver inputs (`scene.drivers`). */
  drivers?: Record<string, number>;
  /** Runtime stage mode (default `'preview'`). */
  mode?: 'design' | 'preview';
  /** Whether continuous animation is playing (default `true`). */
  playing?: boolean;
  /** Optional deterministic initial seek time in seconds (e.g. for visual snapshots). */
  seekTimeSeconds?: number;
  /** Scoped per-instance semantic event callback invoked by `frame.ui.emit(event, detail)`. */
  onSurfaceEvent?: (event: string, detail?: unknown) => void;
  /** Optional error callback when engine loading, shader compile, or runtime throws. */
  onError?: (error: CodeRuntimeError | unknown) => void;
}

export interface CustomEngineSurfaceUpdate {
  params?: Record<string, unknown>;
  tokens?: Record<string, string>;
  variants?: Record<string, boolean | string>;
  drivers?: Record<string, number>;
  mode?: 'design' | 'preview';
  playing?: boolean;
  onSurfaceEvent?: (event: string, detail?: unknown) => void;
  onError?: (error: CodeRuntimeError | unknown) => void;
}

export interface MountedCustomEngineSurface {
  /** Resolves once the engine module has loaded and attached (or `null` if disposed/failed). */
  readonly ready: Promise<SnapshotCapableHost | null>;
  /** Live host once attached (`null` while an async loader is pending or after `dispose()`). */
  readonly host: SnapshotCapableHost | null;
  /** Shallow-diff update params, tokens, variants, drivers, mode, playing, or callbacks. */
  update(patch: CustomEngineSurfaceUpdate): void;
  /** Tear down the engine host, observers, listeners, and GPU resources. */
  dispose(): void;
}

/** Extract a `RenderEnginePlugin` from a direct plugin value or an ESM module namespace. */
export function unwrapEnginePlugin(
  raw: CustomEngineModuleExport | null | undefined,
): RenderEnginePlugin | null {
  if (!raw || typeof raw !== 'object') return null;
  if ('createHost' in raw && typeof raw.createHost === 'function') {
    return raw as RenderEnginePlugin;
  }
  const mod = raw as {
    default?: RenderEnginePlugin;
    plugin?: RenderEnginePlugin;
    engine?: RenderEnginePlugin;
  };
  if (mod.default && typeof mod.default.createHost === 'function') return mod.default;
  if (mod.plugin && typeof mod.plugin.createHost === 'function') return mod.plugin;
  if (mod.engine && typeof mod.engine.createHost === 'function') return mod.engine;
  return null;
}

function stableKey(v: unknown): string {
  if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean' || v == null) {
    return `${typeof v}:${String(v)}`;
  }
  try {
    return JSON.stringify(v);
  } catch {
    return String(v);
  }
}

function toBoolVariants(
  variants?: Record<string, boolean | string>,
): Record<string, boolean> {
  if (!variants) return {};
  const out: Record<string, boolean> = {};
  for (const [k, v] of Object.entries(variants)) {
    out[k] = Boolean(v);
  }
  return out;
}

/**
 * Mount any `defineWebEngine()` or `defineShaderEngine()` plugin onto a DOM container with
 * crash-boundary guarding, shallow-diffed updates, and leak-free disposal.
 *
 * Synchronous engine objects attach immediately before returning; lazy `() => import(...)`
 * loaders resolve asynchronously and apply any `update()` calls queued while loading.
 */
export function mountCustomEngineSurface(
  container: HTMLElement,
  engine: CustomEngineModule,
  options: MountCustomEngineSurfaceOptions = {},
): MountedCustomEngineSurface {
  let disposed = false;
  let activeHost: SnapshotCapableHost | null = null;

  let currentParams: Record<string, unknown> | undefined = options.params;
  let currentTokens: Record<string, string> | undefined = options.tokens;
  let currentVariants: Record<string, boolean | string> | undefined = options.variants;
  let currentDrivers: Record<string, number> | undefined = options.drivers;
  let currentMode: 'design' | 'preview' = options.mode ?? 'preview';
  let currentPlaying: boolean = options.playing ?? true;
  let onSurfaceEvent = options.onSurfaceEvent;
  let onError = options.onError;

  const lastParams = new Map<string, string>();
  let lastVariantsSig = '';
  const lastDrivers = new Map<string, number>();

  const reportError = (err: unknown) => {
    if (onError) onError(err);
    else console.error('[dotwork/surface]', err);
  };

  const attachResolved = (raw: CustomEngineModuleExport): SnapshotCapableHost | null => {
    if (disposed) return null;
    const plugin = unwrapEnginePlugin(raw);
    if (!plugin) {
      throw new Error('mountCustomEngineSurface: `engine` did not resolve to a valid RenderEnginePlugin.');
    }

    const guarded = guardEnginePlugin(plugin, {
      sourceFile: options.sourceFile,
      onError: (err) => reportError(err),
    });

    const mergedParams: Record<string, unknown> = {
      ...(currentTokens ?? {}),
      ...(currentParams ?? {}),
    };
    const boolVariants = toBoolVariants(currentVariants);

    const host = guarded.createHost({
      registry: options.registry ?? new RenderEngineRegistry(),
      mount: {
        componentName: options.componentName ?? plugin.targetId,
        sourceFile: options.sourceFile ?? '',
        params: mergedParams,
        variants: boolVariants,
      },
    }) as SnapshotCapableHost;

    if (disposed) {
      host.dispose();
      return null;
    }

    activeHost = host;
    lastParams.clear();
    for (const [k, v] of Object.entries(mergedParams)) {
      lastParams.set(k, stableKey(v));
    }
    lastVariantsSig = JSON.stringify(boolVariants);
    lastDrivers.clear();

    host.setSurfaceEventHandler?.((event, detail) => {
      onSurfaceEvent?.(event, detail);
    });
    host.send({ kind: 'setMode', mode: currentMode });
    host.send({ kind: 'setPlaying', playing: currentPlaying });

    if (currentDrivers) {
      for (const [driver, value] of Object.entries(currentDrivers)) {
        if (typeof value === 'number' && Number.isFinite(value)) {
          lastDrivers.set(driver, value);
          host.send({ kind: 'setDriver', driver, value });
        }
      }
    }

    host.authoring?.attachSurfaceElement?.(options.surfaceId ?? 'surface', container);

    if (typeof options.seekTimeSeconds === 'number' && Number.isFinite(options.seekTimeSeconds)) {
      host.send({ kind: 'seek', timeSeconds: options.seekTimeSeconds });
    }

    return host;
  };

  let ready: Promise<SnapshotCapableHost | null>;
  if (typeof engine === 'function') {
    ready = Promise.resolve()
      .then(() => engine())
      .then((resolved) => attachResolved(resolved))
      .catch((err) => {
        if (!disposed) reportError(err);
        return null;
      });
  } else {
    try {
      ready = Promise.resolve(attachResolved(engine));
    } catch (err) {
      if (!disposed) reportError(err);
      ready = Promise.resolve(null);
    }
  }

  return {
    get ready() {
      return ready;
    },
    get host() {
      return activeHost;
    },
    update(patch: CustomEngineSurfaceUpdate) {
      if (disposed) return;

      if ('onSurfaceEvent' in patch) onSurfaceEvent = patch.onSurfaceEvent;
      if ('onError' in patch) onError = patch.onError;
      if ('params' in patch) currentParams = patch.params;
      if ('tokens' in patch) currentTokens = patch.tokens;
      if ('variants' in patch) currentVariants = patch.variants;
      if ('drivers' in patch) currentDrivers = patch.drivers;

      const prevMode = currentMode;
      const prevPlaying = currentPlaying;
      if (patch.mode !== undefined) currentMode = patch.mode;
      if (patch.playing !== undefined) currentPlaying = patch.playing;

      const host = activeHost;
      if (!host) return;

      if ('params' in patch || 'tokens' in patch) {
        const merged: Record<string, unknown> = {
          ...(currentTokens ?? {}),
          ...(currentParams ?? {}),
        };
        for (const [id, value] of Object.entries(merged)) {
          const sig = stableKey(value);
          if (lastParams.get(id) !== sig) {
            lastParams.set(id, sig);
            host.send({ kind: 'applyControl', control: { kind: 'param', id, value } });
          }
        }
      }

      if ('variants' in patch && currentVariants) {
        const bools = toBoolVariants(currentVariants);
        const sig = JSON.stringify(bools);
        if (sig !== lastVariantsSig) {
          lastVariantsSig = sig;
          host.send({ kind: 'setVariants', variants: bools });
        }
      }

      if ('drivers' in patch && currentDrivers) {
        for (const [driver, value] of Object.entries(currentDrivers)) {
          if (
            typeof value === 'number' &&
            Number.isFinite(value) &&
            lastDrivers.get(driver) !== value
          ) {
            lastDrivers.set(driver, value);
            host.send({ kind: 'setDriver', driver, value });
          }
        }
      }

      if (currentMode !== prevMode) {
        host.send({ kind: 'setMode', mode: currentMode });
      }
      if (currentPlaying !== prevPlaying) {
        host.send({ kind: 'setPlaying', playing: currentPlaying });
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (activeHost) {
        activeHost.dispose();
        activeHost = null;
      }
      lastParams.clear();
      lastVariantsSig = '';
      lastDrivers.clear();
    },
  };
}
