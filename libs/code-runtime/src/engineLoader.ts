// Fault-isolated dynamic loader & Proxy error boundary for vibe-coded custom `RenderEnginePlugin`
// modules stored inside `.dotproj/engines/<name>/engine.ts` and served via `engines-esm/*`.

import type {
  AuthoringHost,
  RenderEngineHostContext,
  RenderEnginePlugin,
  StageHost,
  SurfaceId,
} from '@dotwork/stage-protocol';
import {
  clearCanvasErrorOverlay,
  parseErrorLocation,
  renderCanvasErrorOverlay,
  renderCodeErrorCard,
} from './backing.ts';
import {
  defineShaderEngine,
  parseCssColorRgba,
} from './defineShaderEngine.ts';
import {
  buildWebEngineScene,
  defineWebEngine,
  type SnapshotCapableHost,
} from './defineWebEngine.ts';
import {
  createDeterministicRng,
  createPortableGpuStepper,
  defineGpuEngine,
} from './defineGpuEngine.ts';
import {
  compileSchemaToControls,
  createSchemaPcStyleSchema,
  generateEngineDts,
} from './schemaKit.ts';
import {
  createSurfaceUiBridge,
  ensureWrapperLayers,
} from './surfaceUiBridge.ts';
import {
  compileWebGlProgram,
  getSharedWebGl2Pool,
  ShaderCompileError,
} from './webglPool.ts';
import type { CodeRuntimeError } from './types.ts';

/**
 * Register the `@dotwork/engine-kit` runtime shim on `globalThis.__dotworkEngineKit` so
 * in-process `oxc`-bundled custom `engine.ts` modules can `import { defineWebEngine } from "@dotwork/engine-kit"`
 * inside Blob URLs without needing external bare-specifier import maps.
 */
export function installGlobalEngineKit(): void {
  const g = globalThis as Record<string, unknown>;
  g.__dotworkEngineKit = {
    defineWebEngine,
    defineShaderEngine,
    defineGpuEngine,
    parseCssColorRgba,
    compileWebGlProgram,
    ShaderCompileError,
    getSharedWebGl2Pool,
    ensureWrapperLayers,
    createSurfaceUiBridge,
    createDeterministicRng,
    createPortableGpuStepper,
    buildWebEngineScene,
    compileSchemaToControls,
    createSchemaPcStyleSchema,
    generateEngineDts,
    guardEnginePlugin,
    captureEngineSnapshot,
    restoreEngineSnapshot,
  };
}

export interface GuardEnginePluginOptions {
  /** Optional logical source file label for diagnostics (e.g. `engines/watercolor-sim/engine.ts`). */
  sourceFile?: string;
  onError?: (err: CodeRuntimeError) => void;
  onRequestAiFix?: (err: CodeRuntimeError) => void;
}

function buildCodeError(
  moduleName: string,
  phase: CodeRuntimeError['phase'],
  err: unknown,
  sourceFile?: string,
): CodeRuntimeError {
  if (err instanceof ShaderCompileError) {
    return {
      moduleName,
      phase,
      message: err.message,
      stack: err.stack,
      file: sourceFile ?? `shader.${err.stage}.glsl`,
      line: err.line,
      column: err.column,
    };
  }
  if (err instanceof Error) {
    const loc = parseErrorLocation(err.stack);
    return {
      moduleName,
      phase,
      message: err.message,
      stack: err.stack,
      file: loc.file ?? sourceFile,
      line: loc.line,
      column: loc.column,
    };
  }
  return { moduleName, phase, message: String(err), file: sourceFile };
}

/**
 * Safely capture live engine state before an HMR reload (returns `undefined` if unsupported or throws).
 */
export function captureEngineSnapshot(host: StageHost | null | undefined): unknown {
  const snapHost = host as SnapshotCapableHost | null | undefined;
  if (!snapHost || typeof snapHost.snapshot !== 'function') return undefined;
  try {
    return snapHost.snapshot();
  } catch {
    return undefined;
  }
}

/**
 * Safely restore captured simulation state into a freshly reloaded custom engine host.
 */
export function restoreEngineSnapshot(host: StageHost | null | undefined, saved: unknown): boolean {
  if (saved === undefined) return false;
  const snapHost = host as SnapshotCapableHost | null | undefined;
  if (!snapHost || typeof snapHost.restore !== 'function') return false;
  try {
    snapHost.restore(saved);
    return true;
  } catch {
    return false;
  }
}

/**
 * Wrap any custom or vibe-coded `RenderEnginePlugin` in a Proxy-based fault boundary so a runtime
 * exception in ANY method (`createHost`, `attachSurfaceElement`, `send`, `getGizmos`,
 * `onToolPointer`, `onDropAction`, `captureFrame`, `snapshot`, `restore`, `dispose`, or
 * `requestAnimationFrame` callbacks) renders an inline `file:line` error card on that canvas
 * with a working "Fix with AI" button without crashing Dotwork Studio.
 */
export function guardEnginePlugin(
  plugin: RenderEnginePlugin,
  options?: GuardEnginePluginOptions,
): RenderEnginePlugin {
  const reportStatic = (phase: CodeRuntimeError['phase'], err: unknown) => {
    options?.onError?.(buildCodeError(plugin.targetId, phase, err, options?.sourceFile));
  };

  return {
    ...plugin,
    dropActions: plugin.dropActions
      ? (kind) => {
          try {
            return plugin.dropActions?.(kind) ?? [];
          } catch (err) {
            reportStatic('update', err);
            return [];
          }
        }
      : undefined,
    buildToolGestureOps: plugin.buildToolGestureOps
      ? (gesture, ctx) => {
          try {
            return plugin.buildToolGestureOps?.(gesture, ctx) ?? null;
          } catch (err) {
            reportStatic('update', err);
            return null;
          }
        }
      : undefined,
    selectionManipulator: plugin.selectionManipulator
      ? {
          describeSelection: (ctx) => {
            try {
              return plugin.selectionManipulator!.describeSelection(ctx);
            } catch (err) {
              reportStatic('update', err);
              return { canMove: false, canResizeBox: false, canScale: false };
            }
          },
          planTransform: (gesture, ctx) => {
            try {
              return plugin.selectionManipulator!.planTransform(gesture, ctx);
            } catch (err) {
              reportStatic('update', err);
              return null;
            }
          },
          buildFrameHeaders: plugin.selectionManipulator.buildFrameHeaders
            ? (args) => {
                try {
                  return plugin.selectionManipulator!.buildFrameHeaders!(args);
                } catch (err) {
                  reportStatic('update', err);
                  return [];
                }
              }
            : undefined,
          planFrameHeaderMove: plugin.selectionManipulator.planFrameHeaderMove
            ? (args) => {
                try {
                  return plugin.selectionManipulator!.planFrameHeaderMove!(args);
                } catch (err) {
                  reportStatic('update', err);
                  return null;
                }
              }
            : undefined,
        }
      : undefined,
    createHost(ctx: RenderEngineHostContext): StageHost {
      let inner: SnapshotCapableHost | null = null;
      let lastContainer: HTMLElement | null = null;
      let lastCanvasContainer: HTMLElement | null = null;
      let lastCanvasSurfaceId: SurfaceId = 'main';
      let lastCanvasEl: HTMLCanvasElement | null = null;
      let lastPayloadCmd: Parameters<StageHost['send']>[0] | null = null;
      let lastError: CodeRuntimeError | null = null;
      let faulted = false;
      const scheduledRafIds = new Set<number>();

      const cancelPendingRafs = () => {
        if (scheduledRafIds.size === 0) return;
        const cancelRaf = (globalThis as { cancelAnimationFrame?: typeof cancelAnimationFrame })
          .cancelAnimationFrame;
        for (const id of scheduledRafIds) {
          try {
            cancelRaf?.(id);
          } catch {
            // ignore cancellation errors during fault/teardown
          }
        }
        scheduledRafIds.clear();
      };

      const retryCanvas = () => {
        if (!lastCanvasEl || !inner) return;
        clearCanvasErrorOverlay(lastCanvasContainer);
        faulted = false;
        lastError = null;
        withGuardedRaf('mount', () => {
          inner?.authoring?.attachCanvasElement?.(lastCanvasSurfaceId, lastCanvasEl);
          if (lastPayloadCmd) {
            inner?.send(lastPayloadCmd);
          }
        });
      };

      const requestAiFix = options?.onRequestAiFix ?? ctx.onRequestAiFix;

      const renderFaultUi = (ce: CodeRuntimeError) => {
        if (lastContainer) {
          renderCodeErrorCard(lastContainer, ce, requestAiFix);
        } else if (lastCanvasContainer) {
          renderCanvasErrorOverlay(lastCanvasContainer, ce, {
            onRequestAiFix: requestAiFix,
            onRetry: inner && lastCanvasEl ? retryCanvas : undefined,
          });
        }
      };

      const report = (phase: CodeRuntimeError['phase'], err: unknown) => {
        faulted = true;
        cancelPendingRafs();
        const ce = buildCodeError(plugin.targetId, phase, err, options?.sourceFile);
        lastError = ce;
        renderFaultUi(ce);
        options?.onError?.(ce);
      };

      // Run a function with a re-entrancy-safe guarded `requestAnimationFrame` so async tick throws
      // inside custom engines are caught without stack-wrapping nested RAF guards, and pending RAFs
      // owned by this host are cancelled cleanly on fault or dispose.
      const withGuardedRaf = <T>(phase: CodeRuntimeError['phase'], fn: () => T): T | undefined => {
        const g = globalThis as {
          requestAnimationFrame?: typeof requestAnimationFrame & { __dwBaseRaf?: typeof requestAnimationFrame };
        };
        const currentRaf = g.requestAnimationFrame;
        const baseRaf = currentRaf?.__dwBaseRaf ?? currentRaf;
        if (typeof baseRaf === 'function') {
          const guarded = ((cb: FrameRequestCallback) => {
            let rafId = 0;
            rafId = baseRaf((ts: number) => {
              scheduledRafIds.delete(rafId);
              if (faulted) return;
              try {
                withGuardedRaf('tick', () => cb(ts));
              } catch (err) {
                report('tick', err);
              }
            });
            scheduledRafIds.add(rafId);
            return rafId;
          }) as typeof requestAnimationFrame & { __dwBaseRaf?: typeof requestAnimationFrame };
          guarded.__dwBaseRaf = baseRaf;
          g.requestAnimationFrame = guarded;
        }
        try {
          return fn();
        } catch (err) {
          report(phase, err);
          return undefined;
        } finally {
          if (typeof currentRaf === 'function') {
            g.requestAnimationFrame = currentRaf;
          }
        }
      };

      inner = withGuardedRaf('mount', () => plugin.createHost(ctx) as SnapshotCapableHost) ?? null;

      const wrapAuthoring = (rawAuthoring: AuthoringHost | undefined): AuthoringHost => {
        const target = (rawAuthoring ?? {}) as AuthoringHost;
        return new Proxy(target, {
          get(obj, prop, receiver) {
            if (prop === 'attachSurfaceElement') {
              return (surfaceId: SurfaceId, container: HTMLElement | null) => {
                lastContainer = container;
                if (!inner) {
                  if (container) {
                    renderCodeErrorCard(
                      container,
                      {
                        moduleName: plugin.targetId,
                        phase: 'mount',
                        file: options?.sourceFile,
                        message: `Custom engine "${plugin.targetId}" failed during createHost().`,
                      },
                      requestAiFix,
                    );
                  }
                  return;
                }
                faulted = false;
                lastError = null;
                withGuardedRaf('mount', () => {
                  obj.attachSurfaceElement?.(surfaceId, container);
                });
              };
            }
            if (prop === 'attachCanvasElement') {
              return (surfaceId: SurfaceId, canvasEl: HTMLCanvasElement | null) => {
                clearCanvasErrorOverlay(lastCanvasContainer);
                lastCanvasSurfaceId = surfaceId;
                lastCanvasEl = canvasEl;
                lastCanvasContainer = canvasEl?.parentElement ?? null;
                if (!inner) {
                  if (lastCanvasContainer) {
                    const ce = lastError ?? {
                      moduleName: plugin.targetId,
                      phase: 'mount' as const,
                      file: options?.sourceFile,
                      message: `Custom engine "${plugin.targetId}" failed during createHost().`,
                    };
                    renderFaultUi(ce);
                  }
                  return;
                }
                if (!canvasEl) {
                  withGuardedRaf('unmount', () => {
                    obj.attachCanvasElement?.(surfaceId, null);
                  });
                  return;
                }
                faulted = false;
                lastError = null;
                withGuardedRaf('mount', () => {
                  obj.attachCanvasElement?.(surfaceId, canvasEl);
                });
              };
            }
            if (prop === 'exportArtifact') {
              const rawExport = Reflect.get(obj, prop, receiver);
              if (typeof rawExport !== 'function') return rawExport;
              // Isolate export faults strictly inside the Export drawer without crashing the live canvas.
              return async (formatId: string) => {
                if (!inner || faulted) return null;
                return await rawExport.call(obj, formatId);
              };
            }
            const val = Reflect.get(obj, prop, receiver);
            if (typeof val !== 'function') return val;
            return (...args: unknown[]) => {
              if (!inner || faulted) return undefined;
              return withGuardedRaf('update', () => val.apply(obj, args));
            };
          },
        });
      };

      const guardedAuthoring = wrapAuthoring(inner?.authoring);
      const rawInteraction = inner?.interaction;
      const interactionFallbackValue = (prop: string | symbol, args: unknown[]): unknown => {
        if (prop === 'hitTest') {
          const req = args[0] as { requestId?: number } | undefined;
          return {
            requestId: typeof req?.requestId === 'number' ? req.requestId : 0,
            revision: 0,
            target: null,
            path: [],
          };
        }
        if (prop === 'resolveOverlays' || prop === 'measure' || prop === 'listDropTargets') {
          return [];
        }
        return undefined;
      };
      const interactionFallback = (prop: string | symbol, args: unknown[]): unknown => {
        const val = interactionFallbackValue(prop, args);
        return val !== undefined ? Promise.resolve(val) : undefined;
      };
      const guardedInteraction = rawInteraction
        ? new Proxy(rawInteraction, {
            get(obj, prop, receiver) {
              const val = Reflect.get(obj, prop, receiver);
              if (typeof val !== 'function') return val;
              return (...args: unknown[]) => {
                if (!inner || faulted) return interactionFallback(prop, args);
                try {
                  const res = val.apply(obj, args);
                  if (res && typeof (res as Promise<unknown>).catch === 'function') {
                    return (res as Promise<unknown>).catch((err) => {
                      report('update', err);
                      return interactionFallbackValue(prop, args);
                    });
                  }
                  return res;
                } catch (err) {
                  report('update', err);
                  return interactionFallback(prop, args);
                }
              };
            },
          })
        : undefined;

      const fallbackHost: SnapshotCapableHost = {
        send: () => {},
        subscribe: () => () => {},
        dispose: () => {
          inner = null;
          lastContainer = null;
        },
        authoring: guardedAuthoring,
      };

      return new Proxy(inner ?? fallbackHost, {
        get(obj, prop, receiver) {
          if (prop === 'authoring') return guardedAuthoring;
          if (prop === 'interaction') return guardedInteraction;
          if (prop === 'dispose') {
            return () => {
              clearCanvasErrorOverlay(lastCanvasContainer);
              try {
                inner?.dispose();
              } catch (err) {
                report('unmount', err);
              } finally {
                inner = null;
                lastContainer = null;
                lastCanvasContainer = null;
                lastCanvasEl = null;
                cancelPendingRafs();
                lastPayloadCmd = null;
              }
            };
          }
          if (prop === 'send') {
            return (cmd: Parameters<StageHost['send']>[0]) => {
              if (cmd && typeof cmd === 'object' && cmd.kind === 'applyPayload') {
                lastPayloadCmd = cmd;
              }
              if (!inner || faulted) return undefined;
              return withGuardedRaf('update', () => inner!.send(cmd));
            };
          }
          if (prop === 'subscribe') {
            return (listener: Parameters<StageHost['subscribe']>[0]) => {
              if (!inner) return () => {};
              return withGuardedRaf('mount', () => inner!.subscribe(listener)) ?? (() => {});
            };
          }
          if (prop === 'captureFrame') {
            if (!inner?.captureFrame) return undefined;
            return async (opts?: Parameters<NonNullable<StageHost['captureFrame']>>[0]) => {
              try {
                return (await inner?.captureFrame?.(opts)) ?? null;
              } catch (err) {
                report('tick', err);
                return null;
              }
            };
          }
          const val = Reflect.get(obj, prop, receiver);
          if (typeof val !== 'function') return val;
          return (...args: unknown[]) => {
            if (!inner || faulted) return undefined;
            return withGuardedRaf('update', () => val.apply(obj, args));
          };
        },
      });
    },
  };
}

/**
 * Dynamically load a bundled ESM custom rendering engine (`engines-esm/<folder>/engine.ts`)
 * and wrap it in a fault-isolated Proxy [`guardEnginePlugin`] boundary.
 */
export async function loadCustomEnginePlugin(
  esmUrl: string,
  options?: GuardEnginePluginOptions & { cacheBust?: string | number },
): Promise<RenderEnginePlugin> {
  installGlobalEngineKit();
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
    return guardEnginePlugin(resolved, {
      ...options,
      sourceFile: options?.sourceFile ?? esmUrl,
    });
  } finally {
    URL.revokeObjectURL(blobUrl);
  }
}
