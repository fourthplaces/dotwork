import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  buildExternalStageUrl,
  buildIsolatedSurfaceUrl,
  createStreamSurfacePluginFromDescriptor,
  defineWebSurfacePlugin,
  generateBridgeToken,
  loadCustomEnginePlugin,
  type SurfaceRunnerDescriptor,
} from '@dotwork/code-runtime';
import { isSafeRelativeEnginePath, type RenderEnginePlugin } from '@dotwork/stage-protocol';
import {
  dispatchStudioDeepLink,
  DotworkStudio,
  type DotworkStudioHandle,
  type StudioSessionSnapshot,
} from '@dotwork/studio';
import {
  COMPACT_CANVAS_BREAKPOINT_PX,
  DEFAULT_SERVER_BASE,
  parseEmbedParams,
  resolveBrowserWindowIdentity,
  type EmbedParams,
} from '../embedParams';
import {
  postContext,
  postSurfacePort,
  readEmbedTarget,
  SURFACE_PORT_VERSION,
  subscribeSurfacePortHost,
} from '../embedTarget';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from '../machine/registry';
import type { OpenedTab } from '../machine/types';

export { parseEmbedParams, type EmbedParams };

interface ResolvedSession {
  sessionId: string;
  endpoint: string;
  snapshot: StudioSessionSnapshot;
  sourcePath: string;
  customPlugins: RenderEnginePlugin[];
}

interface SessionListItem {
  id: string;
  sessionId?: string;
  title?: string;
  engine?: string | null;
  sourcePath?: string | null;
}

function snapshotToTab(resolved: ResolvedSession, engineOverride?: string | null): OpenedTab {
  const snap = resolved.snapshot as StudioSessionSnapshot & {
    engine?: string | null;
    targetId?: string | null;
    renderModuleId?: string | null;
    activePcPath?: string | null;
    sourcePath?: string | null;
    pcEntries?: Array<{ path?: unknown; target?: unknown; active?: unknown }>;
  };
  const pcEntries = Array.isArray(snap.pcEntries) ? snap.pcEntries : [];
  const normPath = (p: unknown) =>
    typeof p === 'string' ? p.replace(/^\/+/, '').replace(/^pc\//, '') : '';
  const activePcNorm = normPath(snap.activePcPath);
  const activeEntry =
    (activePcNorm ? pcEntries.find((e) => normPath(e?.path) === activePcNorm) : undefined) ??
    pcEntries.find((e) => e?.active === true) ??
    pcEntries[0];
  const activeEntryTarget =
    typeof activeEntry?.target === 'string' &&
    activeEntry.target.trim().length > 0 &&
    activeEntry.target !== 'any'
      ? activeEntry.target.trim()
      : null;
  const snapTargetId =
    typeof snap.targetId === 'string' &&
    snap.targetId.trim().length > 0 &&
    snap.targetId !== 'any'
      ? snap.targetId.trim()
      : null;
  const activeHtmlEntry = pcEntries.some((e) => e?.active === true && e?.target === 'html');
  const anyActiveEntry = pcEntries.some((e) => e?.active === true);
  const fallbackHtmlEntry = !anyActiveEntry && pcEntries[0]?.target === 'html';
  const inferredTargetId =
    engineOverride ??
    activeEntryTarget ??
    snapTargetId ??
    (typeof snap.engine === 'string' && snap.engine.includes('/') ? snap.engine : null) ??
    undefined;
  const inferredEngine =
    engineOverride ??
    activeEntryTarget ??
    snapTargetId ??
    (typeof snap.engine === 'string' && snap.engine.trim().length > 0 ? snap.engine : null) ??
    (snap.renderModuleId
      ? 'render-module'
      : activeHtmlEntry || fallbackHtmlEntry
        ? 'html'
        : 'particle');

  return {
    sessionId: resolved.sessionId,
    endpoint: resolved.endpoint,
    path: resolved.sourcePath || snap.sourcePath || resolved.sessionId,
    title: snap.title || 'Untitled Project',
    engine: inferredEngine,
    targetId: inferredTargetId,
    renderModuleId: snap.renderModuleId ?? null,
    activePcPath: snap.activePcPath ?? undefined,
  };
}

function isStudioSelfHostPath(projectPath: string | null | undefined): boolean {
  if (!projectPath) return false;
  const norm = projectPath.replace(/\\/g, '/').replace(/\/+$/, '');
  return norm.endsWith('/libs/ui/src/studio-ui.dotproj');
}

function waitMs(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(new DOMException('Aborted', 'AbortError'));
      return;
    }
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    const onAbort = () => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    };
    signal.addEventListener('abort', onAbort, { once: true });
  });
}

/**
 * Single canonical embedded Studio view shared by `/studio/` (`embed.html`) and
 * desktop browser fallback mode. Preserves the complete union contract:
 * - Reverse-proxy `indexOf('/studio')` prefix preservation
 * - `?session=` 1s polling wait until the session opens
 * - Combined `?open=&session=` opening under an explicit session ID
 * - `postContext` (`webkit.messageHandlers[<host>]` + `window.parent.postMessage`) + `data-dw-viewport`
 * - `pcEntries` fallback engine inference + no-params launcher listing active sessions
 * - `?chrome=auto|fixed` responsive canvas + `?rightTab=` + `enableSelfHostHmr` + `engines` + `document.title`
 * - Unified `?chat=1|true|shown|0|false|hidden` contract (defaulting hidden when `?embed=` is present)
 */
export function EmbedStudioView(): React.ReactElement {
  const { params, target, windowIdentity } = useMemo(() => {
    const search = typeof window !== 'undefined' ? window.location.search : '';
    const origin = typeof window !== 'undefined' ? window.location.origin : '';
    const pathname = typeof window !== 'undefined' ? window.location.pathname : '';
    const parsed = parseEmbedParams(
      search,
      typeof window !== 'undefined' ? { origin, pathname } : null,
    );
    return {
      params: parsed,
      target: readEmbedTarget(search, origin, pathname),
      windowIdentity: resolveBrowserWindowIdentity(parsed.windowId),
    };
  }, []);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const [compactViewport, setCompactViewport] = useState<boolean>(() =>
    typeof window !== 'undefined' ? window.innerWidth < COMPACT_CANVAS_BREAKPOINT_PX : false,
  );
  const [resolved, setResolved] = useState<ResolvedSession | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [waitingMessage, setWaitingMessage] = useState<string | null>(null);
  const [loading, setLoading] = useState<boolean>(Boolean(params.openPath || params.sessionId));
  const [retryCount, setRetryCount] = useState(0);

  // Zero-reload responsive chrome: compact tiles show pure canvas; expanding reveals Studio panels.
  useEffect(() => {
    if (params.chrome !== 'auto' || typeof window === 'undefined') return;
    const update = (width: number) => {
      setCompactViewport(width > 0 && width < COMPACT_CANVAS_BREAKPOINT_PX);
    };
    const el = rootRef.current;
    if (el && typeof ResizeObserver !== 'undefined') {
      const obs = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect.width ?? window.innerWidth;
        update(w);
      });
      obs.observe(el);
      update(el.clientWidth || window.innerWidth);
      return () => obs.disconnect();
    }
    const onResize = () => update(window.innerWidth);
    window.addEventListener('resize', onResize);
    onResize();
    return () => window.removeEventListener('resize', onResize);
  }, [params.chrome, resolved]);

  // Launcher state when loaded with neither ?open= nor ?session=.
  const [sessions, setSessions] = useState<SessionListItem[]>([]);
  const [pathInput, setPathInput] = useState('');

  const loadSession = useCallback(
    async (signal: AbortSignal) => {
      if (!params.openPath && !params.sessionId) {
        setLoading(false);
        setError(null);
        setWaitingMessage(null);
        try {
          const res = await fetch(`${params.server}/api/dotwork/sessions`, { signal });
          if (res.ok) {
            const data = (await res.json()) as { sessions?: Array<Partial<SessionListItem>> };
            const normalized: SessionListItem[] = [];
            for (const s of Array.isArray(data.sessions) ? data.sessions : []) {
              const sid = (s.sessionId || s.id || '').trim();
              if (sid) {
                normalized.push({ ...s, id: sid, sessionId: sid });
              }
            }
            setSessions(normalized);
          }
        } catch {
          // Server not reachable yet; launcher still lets the user retry.
        }
        return;
      }

      setLoading(true);
      setError(null);
      setWaitingMessage(null);
      try {
        let sessionId = params.sessionId;
        let snapshot: StudioSessionSnapshot | null = null;

        // Combined ?open=&session= (or ?open= alone) opens the project first,
        // binding to the explicit sessionId when supplied.
        if (params.openPath) {
          const res = await fetch(`${params.server}/api/dotwork/sessions`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              sourcePath: params.openPath,
              ...(sessionId ? { sessionId } : {}),
            }),
            signal,
          });
          const data = (await res.json()) as {
            ok?: boolean;
            error?: string;
            sessionId?: string;
            snapshot?: StudioSessionSnapshot;
          };
          if (!res.ok || !data.ok || !data.sessionId) {
            throw new Error(data.error || `Failed to open ${params.openPath} (${res.status})`);
          }
          sessionId = data.sessionId;
          snapshot = data.snapshot ?? null;
        }

        if (!sessionId) {
          throw new Error('Pass ?session=<id> or ?open=<path>.');
        }

        const endpoint = `${params.server}/api/dotwork/sessions/${encodeURIComponent(sessionId)}`;
        while (!snapshot) {
          const res = await fetch(endpoint, { signal });
          if (res.ok) {
            const data = (await res.json()) as {
              ok?: boolean;
              error?: string;
              sessionId?: string;
              snapshot?: StudioSessionSnapshot;
            };
            if (data.ok === false) {
              throw new Error(data.error || `Failed to load session ${sessionId}`);
            }
            snapshot = (data.snapshot ?? (data as unknown as StudioSessionSnapshot)) || null;
            if (data.sessionId) sessionId = data.sessionId;
            break;
          }
          if (res.status !== 404) {
            const body = (await res.json().catch(() => ({}))) as { error?: string };
            throw new Error(body.error || `Failed to load session ${sessionId} (${res.status})`);
          }
          setWaitingMessage(`Waiting for session “${sessionId}” to open…`);
          await waitMs(1000, signal);
        }

        if (signal.aborted) return;
        const customPlugins: RenderEnginePlugin[] = [];
        try {
          const engRes = await fetch(`${endpoint}/engines`, { signal });
          if (engRes.ok) {
            const engBody = (await engRes.json()) as {
              ok?: boolean;
              engines?: { customEngines?: Array<{ targetId?: string; entryPath?: string | null }> };
            };
            const customList = engBody?.engines?.customEngines ?? [];
            for (const item of customList) {
              if (!isSafeRelativeEnginePath(item.entryPath)) continue;
              const entryPath = item.entryPath!;
              try {
                const esmUrl = `${endpoint}/engines-esm/${encodeURI(entryPath)}`;
                const plugin = await loadCustomEnginePlugin(esmUrl);
                customPlugins.push(plugin);
              } catch (err) {
                if (typeof console !== 'undefined' && console.warn) {
                  console.warn('[EmbedStudioView] custom engine load failed:', item.entryPath, err);
                }
              }
            }
          }
        } catch {
          // Custom engine discovery is optional
        }
        if (signal.aborted) return;
        const snapMeta = snapshot as StudioSessionSnapshot & {
          engine?: string | null;
          renderModuleId?: string | null;
          targetId?: string | null;
          activePcPath?: string | null;
          surfaceRunner?: SurfaceRunnerDescriptor | null;
          surfaceWeb?: { stageUrl?: string | null; sandbox?: string | null } | null;
        };
        const isSkinOrBrushwork =
          Boolean(snapMeta.renderModuleId) ||
          snapMeta.engine === 'render-module' ||
          snapMeta.targetId === 'dotwork/skin' ||
          snapMeta.targetId === 'dotwork/brushwork';
        if (snapMeta.surfaceRunner && snapMeta.activePcPath) {
          const streamPlugin = createStreamSurfacePluginFromDescriptor(
            snapMeta.surfaceRunner,
            endpoint,
            snapMeta.activePcPath,
          );
          const existingIdx = customPlugins.findIndex(
            (p) => p.targetId === snapMeta.surfaceRunner!.targetId,
          );
          if (existingIdx >= 0) customPlugins[existingIdx] = streamPlugin;
          else customPlugins.push(streamPlugin);
        } else if (
          snapMeta.surfaceWeb?.stageUrl &&
          snapMeta.activePcPath &&
          !isSkinOrBrushwork
        ) {
          const stageTargetId =
            snapMeta.targetId && snapMeta.targetId !== 'any'
              ? snapMeta.targetId
              : 'html';
          const entryPath = snapMeta.activePcPath;
          const stageUrl = snapMeta.surfaceWeb.stageUrl;
          const stageSandbox = snapMeta.surfaceWeb.sandbox ?? undefined;
          const hostStagePlugin = defineWebSurfacePlugin({
            targetId: stageTargetId,
            label: 'Host Web Stage',
            resolveSurface: () => {
              const bridgeToken = generateBridgeToken();
              return {
                sessionId,
                bridgeToken,
                sandbox: stageSandbox,
                surfaceUrl: buildExternalStageUrl({
                  stageUrl,
                  sessionId,
                  entryPath,
                  mode: 'design',
                  parentOrigin: window.location.origin,
                  bridgeToken,
                }),
              };
            },
          });
          const existingIdx = customPlugins.findIndex((p) => p.targetId === stageTargetId);
          if (existingIdx >= 0) customPlugins[existingIdx] = hostStagePlugin;
          else customPlugins.push(hostStagePlugin);
        } else if (params.surface === 'isolated' && snapMeta.activePcPath && !isSkinOrBrushwork) {
          const isolatedTargetId =
            snapMeta.targetId && snapMeta.targetId !== 'any'
              ? snapMeta.targetId
              : 'html';
          const matchedCustom = customPlugins.find((p) => p.targetId === isolatedTargetId) ?? null;
          const entryPath = snapMeta.activePcPath;
          const isolatedPlugin = defineWebSurfacePlugin({
            targetId: isolatedTargetId,
            label: matchedCustom?.capabilities.label
              ? `${matchedCustom.capabilities.label} (Isolated)`
              : isolatedTargetId === 'html'
                ? 'HTML Surface (Isolated)'
                : `${isolatedTargetId} (Isolated)`,
            resolveSurface: () => {
              const bridgeToken = generateBridgeToken();
              return {
                sessionId,
                bridgeToken,
                surfaceUrl: buildIsolatedSurfaceUrl({
                  apiBase: params.server,
                  sessionId,
                  entryPath,
                  surfaceId: `${sessionId}-${isolatedTargetId}`,
                  mode: 'design',
                  parentOrigin: window.location.origin,
                  bridgeToken,
                }),
              };
            },
          });
          const existingIdx = customPlugins.findIndex((p) => p.targetId === isolatedTargetId);
          if (existingIdx >= 0) customPlugins[existingIdx] = isolatedPlugin;
          else customPlugins.push(isolatedPlugin);
        }
        setResolved({
          sessionId,
          endpoint,
          snapshot,
          sourcePath: params.openPath || sessionId,
          customPlugins,
        });
      } catch (err) {
        if (signal.aborted) return;
        setResolved(null);
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (!signal.aborted) {
          setLoading(false);
        }
      }
    },
    [params.openPath, params.sessionId, params.server, params.surface],
  );

  useEffect(() => {
    const ctl = new AbortController();
    void loadSession(ctl.signal);
    return () => ctl.abort();
  }, [loadSession, retryCount]);

  useEffect(() => {
    if (!resolved) {
      document.title = 'Dotwork Studio';
      return;
    }
    const title = resolved.snapshot.title || 'Untitled Project';
    document.title = `${title} • Dotwork`;
  }, [resolved]);

  const studioRef = useRef<DotworkStudioHandle | null>(null);
  const pendingHostFocusRef = useRef<string | null>(null);
  const pendingHostFollowRef = useRef<string | null | undefined>(undefined);
  const resolvedSessionIdRef = useRef<string | null>(null);
  resolvedSessionIdRef.current = resolved?.sessionId ?? null;

  // Advertise collaborative capabilities over SurfacePort v1 as soon as the session mounts.
  useEffect(() => {
    if (!resolved?.sessionId) return;
    postSurfacePort(target, {
      type: 'capabilities',
      v: SURFACE_PORT_VERSION,
      coedit: 'shared',
      supportsFollow: true,
      supportsFocus: true,
    });
  }, [resolved?.sessionId, target]);

  // Track active user engagement (pointerdown/focus -> engaged, window blur -> disengaged)
  // so host canvases hand off board cursors into card-header presence without double cursors.
  useEffect(() => {
    const el = rootRef.current;
    if (!el || typeof window === 'undefined') return;
    let engaged = false;
    const setEngaged = (next: boolean) => {
      if (engaged === next) return;
      engaged = next;
      postSurfacePort(target, {
        type: 'engagement',
        v: SURFACE_PORT_VERSION,
        engaged: next,
      });
    };
    const onPointerDown = () => setEngaged(true);
    const onFocusIn = () => setEngaged(true);
    const onWindowBlur = () => setEngaged(false);
    el.addEventListener('pointerdown', onPointerDown, true);
    el.addEventListener('focusin', onFocusIn, true);
    window.addEventListener('blur', onWindowBlur);
    return () => {
      el.removeEventListener('pointerdown', onPointerDown, true);
      el.removeEventListener('focusin', onFocusIn, true);
      window.removeEventListener('blur', onWindowBlur);
      if (engaged) {
        postSurfacePort(target, {
          type: 'engagement',
          v: SURFACE_PORT_VERSION,
          engaged: false,
        });
      }
    };
  }, [resolved?.sessionId, target]);

  useEffect(() => {
    return subscribeSurfacePortHost(target, {
      onFocus: (uri) => {
        const sid = resolvedSessionIdRef.current;
        if (sid) {
          dispatchStudioDeepLink(uri, sid);
        } else {
          pendingHostFocusRef.current = uri;
        }
      },
      onFollow: (targetPrincipalId) => {
        if (studioRef.current) {
          studioRef.current.followPrincipal(targetPrincipalId);
        } else {
          pendingHostFollowRef.current = targetPrincipalId;
        }
      },
    });
  }, [target]);

  useEffect(() => {
    const sid = resolved?.sessionId;
    if (!sid) return;
    const queuedFocus = pendingHostFocusRef.current;
    const queuedFollow = pendingHostFollowRef.current;
    pendingHostFocusRef.current = null;
    pendingHostFollowRef.current = undefined;
    if (!queuedFocus && queuedFollow === undefined) return;
    // Defer one tick so `<DotworkStudio />`'s WebAttentionAdapter mounts its listener first.
    const timer = window.setTimeout(() => {
      if (queuedFocus) dispatchStudioDeepLink(queuedFocus, sid);
      if (queuedFollow !== undefined) studioRef.current?.followPrincipal(queuedFollow);
    }, 50);
    return () => window.clearTimeout(timer);
  }, [resolved?.sessionId]);

  const [engineOverride, setEngineOverride] = useState<string | null>(null);

  useEffect(() => {
    setEngineOverride(null);
  }, [resolved?.sessionId]);

  const studioConfig = useMemo(() => {
    if (!resolved) return null;
    const tab = snapshotToTab(resolved, engineOverride);
    const customMap = resolved.customPlugins.length
      ? { [tab.sessionId]: resolved.customPlugins }
      : {};
    const registry = buildRegistryForSession(customMap, tab.sessionId);
    const project = toStudioProject(tab, registry);
    const activeEngineId = resolveTargetId(tab, registry);
    const engines = registry.list().map((eng) => ({
      id: eng.targetId,
      label: eng.capabilities.label,
    }));
    return { tab, project, activeEngineId, engines };
  }, [resolved, engineOverride]);

  if (loading) {
    return (
      <div className="desk-embed-status" role="status" aria-live="polite">
        <span className="desk-loader-ring" aria-hidden="true" />
        <div className="desk-embed-status-title">
          {waitingMessage ?? 'Connecting to Dotwork session…'}
        </div>
        <div className="desk-embed-status-sub">
          {params.openPath || params.sessionId} ({params.server})
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="desk-embed-status" role="alert">
        <div className="desk-embed-status-title">Unable to open Dotwork session</div>
        <div className="desk-embed-status-error">{error}</div>
        <div className="desk-embed-status-sub">Server: {params.server}</div>
        <button
          type="button"
          className="desk-btn-light"
          onClick={() => setRetryCount((n) => n + 1)}
        >
          Retry
        </button>
      </div>
    );
  }

  if (resolved && studioConfig) {
    const effectiveLayout: 'full' | 'slim' | 'canvas' =
      params.chrome === 'auto' && compactViewport ? 'canvas' : params.layout;
    return (
      <div
        ref={rootRef}
        className="desk-embed-root desk-studio-frame"
        data-dw-viewport={target.viewport}
        style={{ display: 'flex', height: '100%' }}
      >
        <DotworkStudio
          ref={studioRef}
          key={resolved.sessionId}
          project={studioConfig.project}
          sessionId={resolved.sessionId}
          endpoint={resolved.endpoint}
          windowId={windowIdentity.windowId}
          windowBound={windowIdentity.windowBound}
          layout={effectiveLayout}
          hideChat={!params.showChat}
          initialRightTab={params.rightTab}
          enginePlugins={resolved.customPlugins}
          engines={studioConfig.engines}
          activeEngineId={studioConfig.activeEngineId}
          onSelectEngine={(nextTargetId) => setEngineOverride(nextTargetId)}
          enableSelfHostHmr={isStudioSelfHostPath(studioConfig.tab.path)}
          onSelectionContext={(ctx) => {
            postContext(target, ctx.label, ctx.data);
            postSurfacePort(target, {
              type: 'activity',
              v: SURFACE_PORT_VERSION,
              ...(ctx.label ? { summary: ctx.label } : {}),
              ...(ctx.data?.entityId ? { targetId: ctx.data.entityId } : {}),
              ...(ctx.data ? { selectionData: ctx.data as Record<string, unknown> } : {}),
            });
          }}
          onFollowChange={(targetPrincipalId) => {
            postSurfacePort(target, {
              type: 'following',
              v: SURFACE_PORT_VERSION,
              targetPrincipalId,
            });
          }}
        />
      </div>
    );
  }

  const navigateWith = (next: Record<string, string>) => {
    const qs = new URLSearchParams(next);
    qs.set('layout', params.layout);
    if (params.server !== DEFAULT_SERVER_BASE) {
      qs.set('server', params.server);
    }
    window.location.search = `?${qs.toString()}`;
  };

  return (
    <div className="desk-embed-status">
      <div className="desk-embed-launcher">
        <h1>Dotwork Studio</h1>
        <p className="desk-embed-status-sub">
          Pass <code>?open=/path/to/project.dotproj</code> or <code>?session=&lt;id&gt;</code>{' '}
          against <code>{params.server}</code>.
        </p>

        <form
          className="desk-embed-form"
          onSubmit={(e) => {
            e.preventDefault();
            const trimmed = pathInput.trim();
            if (trimmed) navigateWith({ open: trimmed });
          }}
        >
          <input
            type="text"
            className="desk-embed-input"
            value={pathInput}
            onChange={(e) => setPathInput(e.target.value)}
            placeholder="/absolute/path/to/project.dotproj"
            aria-label="Project path"
          />
          <button type="submit" className="desk-btn-light">
            Open
          </button>
        </form>

        {sessions.length > 0 ? (
          <div className="desk-embed-sessions">
            <div className="desk-embed-sessions-label">Active sessions</div>
            {sessions.map((s) => (
              <button
                key={s.id}
                type="button"
                className="desk-embed-session-row"
                onClick={() => navigateWith({ session: s.id })}
              >
                <span>{s.title || s.id}</span>
                <code>{s.id}</code>
              </button>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}
