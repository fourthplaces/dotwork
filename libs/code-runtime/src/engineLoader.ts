// Fault-isolated dynamic loader for vibe-coded custom `RenderEnginePlugin` modules
// stored inside `.dotproj/engines/<name>/engine.ts` and served via `engines-esm/*`.

import type {
  RenderEngineHostContext,
  RenderEnginePlugin,
  RendererCommand,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import { renderCodeErrorCard } from './backing.ts';
import type { CodeRuntimeError } from './types.ts';

export interface GuardEnginePluginOptions {
  onError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
}

/**
 * Wrap any custom or vibe-coded `RenderEnginePlugin` in an error boundary so a runtime exception
 * during `createHost`, `attachSurfaceElement`, `send`, or `onToolPointer` renders an inline error
 * card on that canvas without crashing Dotwork Studio.
 */
export function guardEnginePlugin(
  plugin: RenderEnginePlugin,
  options?: GuardEnginePluginOptions,
): RenderEnginePlugin {
  return {
    targetId: plugin.targetId,
    capabilities: plugin.capabilities,
    canvasTools: plugin.canvasTools,
    dropActions: plugin.dropActions
      ? (kind) => {
          try {
            return plugin.dropActions?.(kind) ?? [];
          } catch (err) {
            options?.onError?.({
              moduleName: plugin.targetId,
              phase: 'update',
              message: err instanceof Error ? err.message : String(err),
            });
            return [];
          }
        }
      : undefined,
    aiManifest: plugin.aiManifest,
    createHost(ctx: RenderEngineHostContext): StageHost {
      let inner: StageHost | null = null;
      let lastContainer: HTMLElement | null = null;

      const report = (phase: CodeRuntimeError['phase'], err: unknown) => {
        const ce: CodeRuntimeError = {
          moduleName: plugin.targetId,
          phase,
          message: err instanceof Error ? err.message : String(err),
          stack: err instanceof Error ? err.stack : undefined,
        };
        if (lastContainer) {
          renderCodeErrorCard(lastContainer, ce, options?.onRequestAiFix);
        }
        options?.onError?.(ce);
      };

      try {
        inner = plugin.createHost(ctx);
      } catch (err) {
        report('mount', err);
      }

      return {
        send(command: RendererCommand) {
          try {
            inner?.send(command);
          } catch (err) {
            report('update', err);
          }
        },
        subscribe(listener) {
          if (!inner) return () => {};
          return inner.subscribe(listener);
        },
        captureFrame: inner?.captureFrame
          ? async (opts) => {
              try {
                return (await inner?.captureFrame?.(opts)) ?? null;
              } catch (err) {
                report('tick', err);
                return null;
              }
            }
          : undefined,
        dispose() {
          try {
            inner?.dispose();
          } catch (err) {
            report('unmount', err);
          } finally {
            inner = null;
            lastContainer = null;
          }
        },
        authoring: {
          ...inner?.authoring,
          attachSurfaceElement(surfaceId: SurfaceId, container: HTMLElement | null) {
            lastContainer = container;
            if (!inner) {
              if (container) {
                renderCodeErrorCard(
                  container,
                  {
                    moduleName: plugin.targetId,
                    phase: 'mount',
                    message: `Custom engine "${plugin.targetId}" failed during createHost().`,
                  },
                  options?.onRequestAiFix,
                );
              }
              return;
            }
            try {
              inner.authoring?.attachSurfaceElement?.(surfaceId, container);
            } catch (err) {
              report('mount', err);
            }
          },
          onToolPointer(ev) {
            try {
              inner?.authoring?.onToolPointer?.(ev);
            } catch (err) {
              report('update', err);
            }
          },
          onDropAction(actionId, source) {
            try {
              return inner?.authoring?.onDropAction?.(actionId, source);
            } catch (err) {
              report('update', err);
              return undefined;
            }
          },
        },
      };
    },
  };
}

/**
 * Dynamically load a bundled ESM custom rendering engine (`engines-esm/<folder>/engine.ts`)
 * and wrap it in a fault-isolated [`guardEnginePlugin`] boundary.
 */
export async function loadCustomEnginePlugin(
  esmUrl: string,
  options?: GuardEnginePluginOptions & { cacheBust?: string | number },
): Promise<RenderEnginePlugin> {
  const sep = esmUrl.includes('?') ? '&' : '?';
  const finalUrl =
    options?.cacheBust !== undefined
      ? `${esmUrl}${sep}v=${encodeURIComponent(String(options.cacheBust))}`
      : esmUrl;
  const resp = await fetch(finalUrl, { cache: 'no-store' });
  if (!resp.ok) {
    throw new Error(`Failed to load custom engine ${esmUrl} (HTTP ${resp.status})`);
  }
  const source = await resp.text();
  const blob = new Blob([source], { type: 'application/javascript' });
  const blobUrl = URL.createObjectURL(blob);
  try {
    const mod = (await import(/* @vite-ignore */ blobUrl)) as {
      plugin?: RenderEnginePlugin;
      default?: RenderEnginePlugin;
    };
    const resolved = mod.plugin ?? mod.default;
    if (!resolved || typeof resolved.targetId !== 'string' || typeof resolved.createHost !== 'function') {
      throw new Error(
        `Custom engine module ${esmUrl} must export a RenderEnginePlugin as default or named \`plugin\`.`,
      );
    }
    return guardEnginePlugin(resolved, options);
  } finally {
    URL.revokeObjectURL(blobUrl);
  }
}
