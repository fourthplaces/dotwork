import React, { useEffect, useMemo, useRef } from 'react';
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
import { createMachineGroup } from '@dotwork/studio/machine-runtime';
import {
  COMPACT_CANVAS_BREAKPOINT_PX,
  DEFAULT_SERVER_BASE,
  isStudioSelfHostPath,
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
import { useMachineView, useOwnedDisposable } from '../machine/hooks';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from '../machine/registry';
import type { OpenedTab } from '../machine/types';
import {
  createEmbedSessionContext,
  type EmbedSessionContextHandle,
} from '../machines/contexts/embedSession.gen.ts';
import {
  embedSessionIo,
  type EmbedSessionHostPort,
} from '../machines/contexts/embedSession.io.ts';
import { embedSessionPure } from '../machines/contexts/embedSession.pure.ts';
import type { EmbedResolvedSession, EmbedSessionListItem } from './embedSessionTypes.ts';

export { parseEmbedParams, type EmbedParams };

function snapshotToTab(resolved: EmbedResolvedSession, engineOverride?: string | null): OpenedTab {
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

function createBrowserEmbedHostPort(
  studioRef: React.MutableRefObject<DotworkStudioHandle | null>,
  target: ReturnType<typeof readEmbedTarget>,
): EmbedSessionHostPort {
  return {
    async listSessions(server, signal) {
      const res = await fetch(`${server}/api/dotwork/sessions`, { signal });
      if (!res.ok) return [];
      const data = (await res.json()) as { sessions?: Array<Partial<EmbedSessionListItem>> };
      const normalized: EmbedSessionListItem[] = [];
      for (const s of Array.isArray(data.sessions) ? data.sessions : []) {
        const sid = (s.sessionId || s.id || '').trim();
        if (sid) {
          normalized.push({ ...s, id: sid, sessionId: sid });
        }
      }
      return normalized;
    },

    async openSession({ server, openPath, requestedSessionId }, signal) {
      const res = await fetch(`${server}/api/dotwork/sessions`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          sourcePath: openPath,
          ...(requestedSessionId ? { sessionId: requestedSessionId } : {}),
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
        throw new Error(data.error || `Failed to open ${openPath} (${res.status})`);
      }
      return {
        sessionId: data.sessionId,
        endpoint: `${server}/api/dotwork/sessions/${encodeURIComponent(data.sessionId)}`,
        snapshot: data.snapshot ?? null,
        sourcePath: openPath,
      };
    },

    async fetchSession({ sessionId, endpoint }, signal) {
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
        const snapshot = (data.snapshot ?? (data as unknown as StudioSessionSnapshot)) || null;
        return {
          found: snapshot !== null,
          sessionId: data.sessionId || sessionId,
          snapshot,
        };
      }
      if (res.status === 404) {
        return { found: false, sessionId, snapshot: null };
      }
      const body = (await res.json().catch(() => ({}))) as { error?: string };
      throw new Error(body.error || `Failed to load session ${sessionId} (${res.status})`);
    },

    async loadPlugins({ server, sessionId, endpoint, snapshot, surface }, signal) {
      const customPlugins: RenderEnginePlugin[] = [];
      const inlineCustom = (
        snapshot as StudioSessionSnapshot & {
          customEngines?: Array<{ targetId?: string; entryPath?: string | null }>;
        }
      ).customEngines;
      try {
        let customList: Array<{ targetId?: string; entryPath?: string | null }> | null =
          Array.isArray(inlineCustom) ? inlineCustom : null;
        if (customList === null) {
          const engRes = await fetch(`${endpoint}/engines`, { signal });
          if (engRes.ok) {
            const engBody = (await engRes.json()) as {
              ok?: boolean;
              engines?: { customEngines?: Array<{ targetId?: string; entryPath?: string | null }> };
            };
            customList = engBody?.engines?.customEngines ?? [];
          }
        }
        for (const item of customList ?? []) {
          if (signal.aborted) return [];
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
      } catch {
        // Custom engine discovery is optional.
      }
      if (signal.aborted) return [];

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
      } else if (snapMeta.surfaceWeb?.stageUrl && snapMeta.activePcPath && !isSkinOrBrushwork) {
        const stageTargetId =
          snapMeta.targetId && snapMeta.targetId !== 'any' ? snapMeta.targetId : 'html';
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
      } else if (surface === 'isolated' && snapMeta.activePcPath && !isSkinOrBrushwork) {
        const isolatedTargetId =
          snapMeta.targetId && snapMeta.targetId !== 'any' ? snapMeta.targetId : 'html';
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
                apiBase: server,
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

      return customPlugins;
    },

    flushHostHandoff({ sessionId, focusUri, followPrincipalId, hasFollow }) {
      if (focusUri) {
        dispatchStudioDeepLink(focusUri, sessionId);
      }
      if (hasFollow) {
        studioRef.current?.followPrincipal(followPrincipalId);
      }
    },

    engage() {
      postSurfacePort(target, {
        type: 'engagement',
        v: SURFACE_PORT_VERSION,
        engaged: true,
      });
      return () => {
        postSurfacePort(target, {
          type: 'engagement',
          v: SURFACE_PORT_VERSION,
          engaged: false,
        });
      };
    },
  };
}

/**
 * Single canonical embedded Studio view shared by `/studio/` (`embed.html`) and
 * desktop browser fallback mode. Session opening, 404 1s polling backoff, plugin discovery,
 * and SurfacePort host focus/follow handoff are driven 100% by `embedSession.machine`.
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
  const studioRef = useRef<DotworkStudioHandle | null>(null);
  const ctxRef = useRef<EmbedSessionContextHandle | null>(null);

  const ownedSession = useOwnedDisposable(
    () => {
      const group = createMachineGroup();
      const ctx = createEmbedSessionContext({
        pure: embedSessionPure,
        io: embedSessionIo,
        ports: { embedHost: createBrowserEmbedHostPort(studioRef, target) },
        group,
      });
      ctxRef.current = ctx;
      return {
        ctx,
        dispose() {
          if (ctxRef.current === ctx) ctxRef.current = null;
          group.dispose();
        },
      };
    },
    (active) => {
      ctxRef.current = active.ctx;
      active.ctx.in.started({
        server: params.server,
        openPath: params.openPath ?? null,
        sessionId: params.sessionId ?? null,
        surface: params.surface,
      });
    },
  );
  const sessionCtx = ownedSession.ctx;

  const ui = useMachineView(sessionCtx, 'ui');
  const {
    resolved,
    error,
    waitingMessage,
    loading,
    sessions,
    engineOverride,
    compactViewport,
    pathInput,
  } = ui;

  // Zero-reload responsive chrome: compact tiles show pure canvas; expanding reveals Studio panels.
  useEffect(() => {
    if (params.chrome !== 'auto' || typeof window === 'undefined') return;
    const update = (width: number) => {
      sessionCtx.in.viewportCompacted({
        compact: width > 0 && width < COMPACT_CANVAS_BREAKPOINT_PX,
      });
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

  useEffect(() => {
    if (!resolved) {
      document.title = 'Dotwork Studio';
      return;
    }
    const title = resolved.snapshot.title || 'Untitled Project';
    document.title = `${title} • Dotwork`;
  }, [resolved]);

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
  // via `embedSession.machine` (`engagement` FSM + `engagementPort` resource cleanup).
  useEffect(() => {
    const el = rootRef.current;
    if (!el || typeof window === 'undefined') return;
    const onPointerDown = () => ctxRef.current?.in.engagementChanged({ engaged: true });
    const onFocusIn = () => ctxRef.current?.in.engagementChanged({ engaged: true });
    const onWindowBlur = () => ctxRef.current?.in.engagementChanged({ engaged: false });
    el.addEventListener('pointerdown', onPointerDown, true);
    el.addEventListener('focusin', onFocusIn, true);
    window.addEventListener('blur', onWindowBlur);
    return () => {
      el.removeEventListener('pointerdown', onPointerDown, true);
      el.removeEventListener('focusin', onFocusIn, true);
      window.removeEventListener('blur', onWindowBlur);
      ctxRef.current?.in.engagementChanged({ engaged: false });
    };
  }, [resolved?.sessionId, target]);

  useEffect(() => {
    return subscribeSurfacePortHost(target, {
      onFocus: (uri) => ctxRef.current?.in.hostFocusReceived({ uri }),
      onFollow: (targetPrincipalId) =>
        ctxRef.current?.in.hostFollowReceived({ targetPrincipalId }),
    });
  }, [target]);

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
          onClick={() => sessionCtx.in.retryRequested()}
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
          initialSessionSnapshot={resolved.snapshot}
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
          onSelectEngine={(nextTargetId) =>
            sessionCtx.in.engineSelected({ targetId: nextTargetId })
          }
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
            onChange={(e) => sessionCtx.in.pathInputChanged({ value: e.target.value })}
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
