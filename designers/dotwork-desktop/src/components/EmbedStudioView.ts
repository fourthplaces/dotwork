// Zero-React single canonical embedded Studio view shared by `/studio/` (`embed.html`)
// and desktop browser fallback mode. Driven 100% by `embedSession.machine`, `mountDotworkStudio`,
// and compiled Paperclip Metal views from `@dotwork/ui/metal`.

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
  createMachineGroup,
  dispatchStudioDeepLink,
  mountDotworkStudio,
  type DotworkStudioHandle,
  type DotworkStudioProps,
  type MountedDotworkStudio,
  type StudioSessionSnapshot,
} from '@dotwork/studio/metal';
import {
  createDesktopEmbedLauncher,
  createDesktopEmbedSessionRow,
  createDesktopEmbedStageRoot,
  createDesktopEmbedStatus,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import {
  COMPACT_CANVAS_BREAKPOINT_PX,
  DEFAULT_SERVER_BASE,
  isStudioSelfHostPath,
  parseEmbedParams,
  resolveBrowserWindowIdentity,
  type EmbedParams,
} from '../embedParams.ts';
import {
  postContext,
  postSurfacePort,
  readEmbedTarget,
  SURFACE_PORT_VERSION,
  subscribeSurfacePortHost,
} from '../embedTarget.ts';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from '../machine/registry.ts';
import type { OpenedTab } from '../machine/types.ts';
import {
  createEmbedSessionContext,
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
  getStudioHandle: () => DotworkStudioHandle | null,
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
        if (sid) normalized.push({ ...s, id: sid, sessionId: sid });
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
        getStudioHandle()?.followPrincipal(followPrincipalId);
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

export function mountEmbedStudioView(hostEl: HTMLElement): { destroy(): void } {
  const search = typeof window !== 'undefined' ? window.location.search : '';
  const origin = typeof window !== 'undefined' ? window.location.origin : '';
  const pathname = typeof window !== 'undefined' ? window.location.pathname : '';
  const params = parseEmbedParams(search, typeof window !== 'undefined' ? { origin, pathname } : null);
  const target = readEmbedTarget(search, origin, pathname);
  const windowIdentity = resolveBrowserWindowIdentity(params.windowId);

  let mountedStudio: MountedDotworkStudio | null = null;
  let mountedSessionId: string | null = null;
  let announcedSessionId: string | null = null;
  let activeView: 'none' | 'status' | 'stage' | 'launcher' = 'none';
  let statusHandle: PcDomHandle | null = null;
  let launcherHandle: PcDomHandle | null = null;
  let stageRootHandle: PcDomHandle | null = null;
  let viewCleanups: Array<() => void> = [];
  let sessionRowHandles: Array<{ handle: PcDomHandle; unsub: () => void }> = [];
  let lastSessionsSig = '';

  const group = createMachineGroup();
  const sessionCtx = createEmbedSessionContext({
    pure: embedSessionPure,
    io: embedSessionIo,
    ports: { embedHost: createBrowserEmbedHostPort(() => mountedStudio, target) },
    group,
  });

  const navigateWith = (next: Record<string, string>) => {
    const qs = new URLSearchParams(next);
    qs.set('layout', params.layout);
    if (params.server !== DEFAULT_SERVER_BASE) {
      qs.set('server', params.server);
    }
    window.location.search = `?${qs.toString()}`;
  };

  const teardownView = () => {
    for (const c of viewCleanups) c();
    viewCleanups = [];
    for (const r of sessionRowHandles) {
      r.unsub();
      r.handle.destroy();
    }
    sessionRowHandles = [];
    lastSessionsSig = '';
    mountedStudio?.dispose();
    mountedStudio = null;
    mountedSessionId = null;
    statusHandle?.destroy();
    statusHandle = null;
    launcherHandle?.destroy();
    launcherHandle = null;
    stageRootHandle?.destroy();
    stageRootHandle = null;
    hostEl.replaceChildren();
    activeView = 'none';
  };

  const sync = () => {
    const ui = sessionCtx.views.ui();
    const { resolved, error, waitingMessage, loading, sessions, engineOverride, compactViewport, pathInput } = ui;

    document.title = resolved
      ? `${resolved.snapshot.title || 'Untitled Project'} • Dotwork`
      : 'Dotwork Studio';

    if (resolved?.sessionId && resolved.sessionId !== announcedSessionId) {
      announcedSessionId = resolved.sessionId;
      postSurfacePort(target, {
        type: 'capabilities',
        v: SURFACE_PORT_VERSION,
        coedit: 'shared',
        supportsFollow: true,
        supportsFocus: true,
      });
    }

    if (loading || error) {
      if (activeView !== 'status') {
        teardownView();
        statusHandle = createDesktopEmbedStatus();
        const u = statusHandle.onSignal?.('retryClicked', () => sessionCtx.in.retryRequested());
        if (u) viewCleanups.push(u);
        hostEl.replaceChildren(statusHandle.root);
        activeView = 'status';
      }
      statusHandle?.update({
        isError: Boolean(error),
        title: error ? 'Unable to open Dotwork session' : (waitingMessage ?? 'Connecting to Dotwork session…'),
        errorText: error ?? '',
        subtitle: error
          ? `Server: ${params.server}`
          : `${params.openPath || params.sessionId || ''} (${params.server})`,
      });
      return;
    }

    if (resolved) {
      const tab = snapshotToTab(resolved, engineOverride);
      const customMap = resolved.customPlugins.length ? { [tab.sessionId]: resolved.customPlugins } : {};
      const registry = buildRegistryForSession(customMap, tab.sessionId);
      const project = toStudioProject(tab, registry);
      const activeEngineId = resolveTargetId(tab, registry);
      const engines = registry.list().map((eng) => ({
        id: eng.targetId,
        label: eng.capabilities.label,
      }));
      const effectiveLayout: 'full' | 'slim' | 'canvas' =
        params.chrome === 'auto' && compactViewport ? 'canvas' : params.layout;

      const studioProps: DotworkStudioProps = {
        project,
        initialSessionSnapshot: resolved.snapshot,
        sessionId: resolved.sessionId,
        endpoint: resolved.endpoint,
        windowId: windowIdentity.windowId,
        windowBound: windowIdentity.windowBound,
        layout: effectiveLayout,
        hideChat: !params.showChat,
        initialRightTab: params.rightTab,
        enginePlugins: resolved.customPlugins,
        engines,
        activeEngineId,
        onSelectEngine: (nextTargetId: string) => sessionCtx.in.engineSelected({ targetId: nextTargetId }),
        enableSelfHostHmr: isStudioSelfHostPath(tab.path),
        onSelectionContext: (ctx) => {
          postContext(target, ctx.label, ctx.data);
          postSurfacePort(target, {
            type: 'activity',
            v: SURFACE_PORT_VERSION,
            ...(ctx.label ? { summary: ctx.label } : {}),
            ...(ctx.data?.entityId ? { targetId: ctx.data.entityId } : {}),
            ...(ctx.data ? { selectionData: ctx.data as Record<string, unknown> } : {}),
          });
        },
        onFollowChange: (targetPrincipalId: string | null) => {
          postSurfacePort(target, {
            type: 'following',
            v: SURFACE_PORT_VERSION,
            targetPrincipalId,
          });
        },
      };

      if (activeView !== 'stage' || mountedSessionId !== resolved.sessionId) {
        teardownView();
        stageRootHandle = createDesktopEmbedStageRoot({ viewportName: target.viewport ?? '' });
        const el = stageRootHandle.root as HTMLElement;
        hostEl.replaceChildren(el);

        // Responsive chrome ResizeObserver
        if (params.chrome === 'auto' && typeof window !== 'undefined') {
          const updateWidth = (w: number) => {
            sessionCtx.in.viewportCompacted({
              compact: w > 0 && w < COMPACT_CANVAS_BREAKPOINT_PX,
            });
          };
          if (typeof ResizeObserver !== 'undefined') {
            const obs = new ResizeObserver((entries) => {
              updateWidth(entries[0]?.contentRect.width ?? window.innerWidth);
            });
            obs.observe(el);
            updateWidth(el.clientWidth || window.innerWidth);
            viewCleanups.push(() => obs.disconnect());
          } else {
            const onResize = () => updateWidth(window.innerWidth);
            window.addEventListener('resize', onResize);
            onResize();
            viewCleanups.push(() => window.removeEventListener('resize', onResize));
          }
        }

        // Engagement listeners
        const onEngage = () => sessionCtx.in.engagementChanged({ engaged: true });
        const onBlur = () => sessionCtx.in.engagementChanged({ engaged: false });
        el.addEventListener('pointerdown', onEngage, true);
        el.addEventListener('focusin', onEngage, true);
        window.addEventListener('blur', onBlur);
        viewCleanups.push(() => {
          el.removeEventListener('pointerdown', onEngage, true);
          el.removeEventListener('focusin', onEngage, true);
          window.removeEventListener('blur', onBlur);
          sessionCtx.in.engagementChanged({ engaged: false });
        });

        mountedStudio = mountDotworkStudio(el, studioProps);
        mountedSessionId = resolved.sessionId;
        activeView = 'stage';
      } else {
        mountedStudio?.update(studioProps);
      }
      return;
    }

    // Launcher view
    if (activeView !== 'launcher') {
      teardownView();
      launcherHandle = createDesktopEmbedLauncher({
        serverLabel: `Pass ?open=/path/to/project.dotproj or ?session=<id> against ${params.server}`,
        hasSessions: sessions.length > 0,
      });
      const form = launcherHandle.nodes.openForm as HTMLFormElement;
      const inp = launcherHandle.nodes.pathInput as HTMLInputElement;
      const onInput = () => sessionCtx.in.pathInputChanged({ value: inp.value });
      const onSubmit = (e: Event) => {
        e.preventDefault();
        const trimmed = inp.value.trim();
        if (trimmed) navigateWith({ open: trimmed });
      };
      inp.addEventListener('input', onInput);
      form.addEventListener('submit', onSubmit);
      viewCleanups.push(() => {
        inp.removeEventListener('input', onInput);
        form.removeEventListener('submit', onSubmit);
      });
      hostEl.replaceChildren(launcherHandle.root);
      activeView = 'launcher';
    }

    if (launcherHandle) {
      launcherHandle.update({
        serverLabel: `Pass ?open=/path/to/project.dotproj or ?session=<id> against ${params.server}`,
        hasSessions: sessions.length > 0,
      });
      const inp = launcherHandle.nodes.pathInput as HTMLInputElement;
      if (document.activeElement !== inp && inp.value !== pathInput) {
        inp.value = pathInput;
      }
      const sessSig = sessions.map((s) => `${s.id}:${s.title ?? ''}`).join('|');
      if (sessSig !== lastSessionsSig) {
        lastSessionsSig = sessSig;
        for (const r of sessionRowHandles) {
          r.unsub();
          r.handle.destroy();
        }
        sessionRowHandles = [];
        const listEl = launcherHandle.nodes.sessionsList as HTMLDivElement;
        listEl.replaceChildren();
        for (const s of sessions) {
          const row = createDesktopEmbedSessionRow({
            title: s.title || s.id,
            meta: s.id,
          });
          const unsub =
            row.onSignal?.('clicked', () => navigateWith({ session: s.id })) ?? (() => {});
          listEl.appendChild(row.root);
          sessionRowHandles.push({ handle: row, unsub });
        }
      }
    }
  };

  const unsubSurfacePort = subscribeSurfacePortHost(target, {
    onFocus: (uri) => sessionCtx.in.hostFocusReceived({ uri }),
    onFollow: (targetPrincipalId) => sessionCtx.in.hostFollowReceived({ targetPrincipalId }),
  });

  const unsubMachine = sessionCtx.subscribe(sync);
  sessionCtx.in.started({
    server: params.server,
    openPath: params.openPath ?? null,
    sessionId: params.sessionId ?? null,
    surface: params.surface,
  });
  sync();

  return {
    destroy() {
      unsubMachine();
      unsubSurfacePort();
      teardownView();
      group.dispose();
    },
  };
}
