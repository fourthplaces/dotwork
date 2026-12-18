// Zero-React standalone browser shell for Dotwork Studio.
// Boots `createWebLaunchContext` + `mountDotworkStudio` directly on `#root` with 0 bytes of React.

import '@dotwork/ui/styles.css';
import {
  buildExternalStageUrl,
  buildIsolatedSurfaceUrl,
  createStreamSurfacePluginFromDescriptor,
  defineWebSurfacePlugin,
  generateBridgeToken,
  type SurfaceRunnerDescriptor,
} from '@dotwork/code-runtime';
import {
  isSafeRelativeEnginePath,
  resolveTrustedHttpBase,
  type RenderEnginePlugin,
} from '@dotwork/stage-protocol';
import {
  createBrushworkProject,
  createHtmlProject,
  createMachineGroup,
  createRenderProject,
  createTargetProject,
  createWebLaunchContext,
  loadCustomEnginePlugin,
  mountDotworkStudio,
  webLaunchIo,
  webLaunchPure,
  type MountedDotworkStudio,
  type StudioProject,
} from '@dotwork/studio/metal';

interface ActiveSession {
  project: StudioProject;
  sessionId?: string;
  endpoint?: string;
  enginePlugins?: RenderEnginePlugin[];
}

async function resolveInitialSession(): Promise<ActiveSession> {
  const params = new URLSearchParams(window.location.search);
  const serverBase = resolveTrustedHttpBase(params.get('server'), window.location.origin) ?? '';
  const requestedSession = params.get('session');
  const openPath = params.get('open');
  const requestedModule = params.get('module');
  const isolatedSurface =
    params.get('surface')?.trim().toLowerCase() === 'isolated' ||
    params.get('sandbox')?.trim() === '1';

  if (requestedModule) {
    return {
      project: createRenderProject({
        id: `render:${requestedModule}`,
        title: requestedModule,
        renderModuleId: requestedModule,
      }),
    };
  }

  let sessionId = requestedSession;
  let snap: Record<string, unknown> | null = null;

  if (openPath) {
    const res = await fetch(`${serverBase}/api/dotwork/sessions`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ sourcePath: openPath, ...(sessionId ? { sessionId } : {}) }),
    });
    if (res.ok) {
      const body = (await res.json()) as { sessionId?: string; snapshot?: Record<string, unknown> };
      sessionId = body.sessionId ?? sessionId;
      snap = body.snapshot ?? null;
    }
  } else if (!sessionId) {
    try {
      const res = await fetch(`${serverBase}/api/dotwork/projects`);
      if (res.ok) {
        const body = (await res.json()) as { projects?: Array<{ path?: string; name?: string }> };
        const firstPath = body.projects?.[0]?.path;
        if (firstPath) {
          const openRes = await fetch(`${serverBase}/api/dotwork/sessions`, {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ sourcePath: firstPath }),
          });
          if (openRes.ok) {
            const opened = (await openRes.json()) as {
              sessionId?: string;
              snapshot?: Record<string, unknown>;
            };
            sessionId = opened.sessionId ?? null;
            snap = opened.snapshot ?? null;
          }
        }
      }
    } catch {
      /* Standalone offline mode: fall back to starter WGSL skin */
    }
  }

  if (sessionId) {
    const endpoint = `${serverBase}/api/dotwork/sessions/${encodeURIComponent(sessionId)}`;
    if (!snap) {
      try {
        const res = await fetch(endpoint);
        if (res.ok) {
          const body = (await res.json()) as { snapshot?: Record<string, unknown> };
          snap = body.snapshot ?? (body as Record<string, unknown>);
        }
      } catch {
        /* ignore */
      }
    }
    const title = typeof snap?.title === 'string' && snap.title ? snap.title : sessionId;
    const renderModuleId = typeof snap?.renderModuleId === 'string' ? snap.renderModuleId : null;
    const engine = typeof snap?.engine === 'string' ? snap.engine : null;
    const targetId = typeof snap?.targetId === 'string' ? snap.targetId : null;
    const activePcPath = typeof snap?.activePcPath === 'string' ? snap.activePcPath : undefined;
    const enginePaths = Array.isArray(snap?.enginePaths)
      ? (snap.enginePaths as unknown[]).filter((p): p is string => typeof p === 'string')
      : [];

    const enginePlugins: RenderEnginePlugin[] = [];
    for (const relPath of enginePaths) {
      if (!/(?:^|\/)engine\.(?:ts|tsx|js|mjs)$/.test(relPath)) continue;
      if (!isSafeRelativeEnginePath(relPath)) continue;
      try {
        const plugin = await loadCustomEnginePlugin(
          `${endpoint.replace(/\/$/, '')}/engines-esm/${encodeURI(relPath)}`,
          { sourceFile: `engines/${relPath}` },
        );
        enginePlugins.push(plugin);
      } catch (err) {
        console.warn(`[dotwork] failed to load custom engine ${relPath}:`, err);
      }
    }

    const matchedCustom = targetId
      ? enginePlugins.find((p) => p.targetId === targetId) ?? null
      : null;

    const surfaceRunner =
      snap?.surfaceRunner && typeof snap.surfaceRunner === 'object'
        ? (snap.surfaceRunner as SurfaceRunnerDescriptor)
        : null;

    if (surfaceRunner && activePcPath) {
      const streamPlugin = createStreamSurfacePluginFromDescriptor(
        surfaceRunner,
        endpoint,
        activePcPath,
      );
      const existingIdx = enginePlugins.findIndex((p) => p.targetId === surfaceRunner.targetId);
      if (existingIdx >= 0) enginePlugins[existingIdx] = streamPlugin;
      else enginePlugins.push(streamPlugin);

      const project = createTargetProject({
        id: sessionId,
        title,
        targetId: surfaceRunner.targetId,
        surfaceKind: 'dom',
        pcPath: activePcPath,
        badge: streamPlugin.capabilities.label,
      });
      return { project, sessionId, endpoint, enginePlugins };
    }

    const isSkinOrBrushwork =
      Boolean(renderModuleId) ||
      engine === 'render-module' ||
      targetId === 'dotwork/skin' ||
      targetId === 'dotwork/brushwork';

    const surfaceWeb =
      snap?.surfaceWeb && typeof snap.surfaceWeb === 'object'
        ? (snap.surfaceWeb as { stageUrl?: string | null; sandbox?: string | null })
        : null;

    if (surfaceWeb?.stageUrl && activePcPath && !isSkinOrBrushwork) {
      const stageTargetId =
        matchedCustom?.targetId ??
        (engine === 'html' || targetId === 'html' || targetId === 'any' || !targetId
          ? 'html'
          : targetId);
      const stageUrl = surfaceWeb.stageUrl;
      const stageSandbox = surfaceWeb.sandbox ?? undefined;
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
              entryPath: activePcPath,
              mode: 'design',
              parentOrigin: window.location.origin,
              bridgeToken,
            }),
          };
        },
        onError: (diag) => {
          console.warn(
            `[dotwork:stage] ${diag.file ?? stageTargetId}${diag.line ? `:${diag.line}` : ''}: ${diag.message}`,
          );
        },
      });
      const existingIdx = enginePlugins.findIndex((p) => p.targetId === stageTargetId);
      if (existingIdx >= 0) enginePlugins[existingIdx] = hostStagePlugin;
      else enginePlugins.push(hostStagePlugin);

      const project = createTargetProject({
        id: sessionId,
        title,
        targetId: stageTargetId,
        surfaceKind: 'dom',
        pcPath: activePcPath,
        badge: hostStagePlugin.capabilities.label,
      });
      return { project, sessionId, endpoint, enginePlugins };
    }

    if (isolatedSurface && activePcPath && !isSkinOrBrushwork) {
      const isolatedTargetId =
        matchedCustom?.targetId ??
        (engine === 'html' || targetId === 'html' || targetId === 'any' || !targetId
          ? 'html'
          : targetId);
      const apiBase = serverBase || window.location.origin;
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
              apiBase,
              sessionId,
              entryPath: activePcPath,
              surfaceId: `${sessionId}-${isolatedTargetId}`,
              mode: 'design',
              parentOrigin: window.location.origin,
              bridgeToken,
            }),
          };
        },
        onError: (diag) => {
          console.warn(
            `[dotwork:surface] ${diag.file ?? isolatedTargetId}${diag.line ? `:${diag.line}` : ''}: ${diag.message}`,
          );
        },
      });
      const existingIdx = enginePlugins.findIndex((p) => p.targetId === isolatedTargetId);
      if (existingIdx >= 0) enginePlugins[existingIdx] = isolatedPlugin;
      else enginePlugins.push(isolatedPlugin);

      const project = createTargetProject({
        id: sessionId,
        title,
        targetId: isolatedTargetId,
        surfaceKind: 'dom',
        pcPath: activePcPath,
        badge: isolatedPlugin.capabilities.label,
      });
      return { project, sessionId, endpoint, enginePlugins };
    }

    const project = matchedCustom
      ? createTargetProject({
          id: sessionId,
          title,
          targetId: matchedCustom.targetId,
          surfaceKind: matchedCustom.capabilities.surfaceKind ?? 'canvas',
          pcPath: activePcPath,
          badge: matchedCustom.capabilities.label,
        })
      : renderModuleId || engine === 'render-module' || targetId === 'dotwork/skin'
        ? createRenderProject({
            id: sessionId,
            title,
            renderModuleId: renderModuleId ?? 'currents-wgsl',
          })
        : engine === 'html' || targetId === 'html' || targetId === 'any'
          ? createHtmlProject({ id: sessionId, title, pcPath: activePcPath })
          : targetId && targetId !== 'dotwork/brushwork'
            ? createTargetProject({
                id: sessionId,
                title,
                targetId,
                surfaceKind: 'canvas',
                pcPath: activePcPath,
              })
            : createBrushworkProject({ id: sessionId, title });
    return { project, sessionId, endpoint, enginePlugins };
  }

  return {
    project: createRenderProject({
      id: 'render:currents-wgsl',
      title: 'Currents (Tame Impala)',
      renderModuleId: 'currents-wgsl',
    }),
  };
}

function resolveWebWindowIdentity(): { windowId: string | null; windowBound: boolean } {
  if (typeof window === 'undefined') return { windowId: null, windowBound: false };
  const qs = new URLSearchParams(window.location.search);
  const raw = (qs.get('window') ?? '').trim().replace(/[^A-Za-z0-9_.-]+/g, '').slice(0, 64);
  if (raw) return { windowId: raw, windowBound: true };
  const key = 'dw_studio_window_id';
  try {
    const existing = (window.sessionStorage.getItem(key) ?? '')
      .trim()
      .replace(/[^A-Za-z0-9_.-]+/g, '')
      .slice(0, 64);
    if (existing) return { windowId: existing, windowBound: false };
    const rand =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID().replace(/-/g, '').slice(0, 12)
        : Math.random().toString(36).slice(2, 14);
    const minted = `tab_${rand}`;
    window.sessionStorage.setItem(key, minted);
    return { windowId: minted, windowBound: false };
  } catch {
    return { windowId: `tab_${Math.random().toString(36).slice(2, 14)}`, windowBound: false };
  }
}

function bootZeroReactWebStudio(rootEl: HTMLElement): () => void {
  const windowIdentity = resolveWebWindowIdentity();
  const group = createMachineGroup();
  const ctx = createWebLaunchContext({
    pure: webLaunchPure,
    io: webLaunchIo,
    ports: {
      launchHost: {
        async resolveSession() {
          const res = await resolveInitialSession();
          return {
            project: res.project,
            sessionId: res.sessionId ?? null,
            endpoint: res.endpoint ?? null,
            enginePlugins: res.enginePlugins ?? [],
          };
        },
      },
    },
    group,
  });

  let mountedStudio: MountedDotworkStudio | null = null;
  let mountedSessionKey = '';

  const render = () => {
    const ui = ctx.views.ui();
    if (ui.phase === 'failed') {
      mountedStudio?.dispose();
      mountedStudio = null;
      mountedSessionKey = '';
      const wrap = document.createElement('div');
      wrap.style.cssText =
        'display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;height:100vh;';
      const msg = document.createElement('div');
      msg.textContent = ui.error ?? 'Failed to load Dotwork Studio.';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.textContent = 'Retry';
      btn.addEventListener('click', () => ctx.in.retryRequested());
      wrap.append(msg, btn);
      rootEl.replaceChildren(wrap);
      return;
    }

    if (ui.phase !== 'ready' || !ui.session) {
      mountedStudio?.dispose();
      mountedStudio = null;
      mountedSessionKey = '';
      const loading = document.createElement('div');
      loading.style.cssText = 'display:flex;align-items:center;justify-content:center;height:100vh;';
      loading.textContent = 'Loading Dotwork Studio…';
      rootEl.replaceChildren(loading);
      return;
    }

    const session = ui.session;
    const key = `${session.project.id}::${session.sessionId ?? ''}::${session.endpoint ?? ''}`;
    if (mountedStudio && mountedSessionKey === key) return;

    mountedStudio?.dispose();
    const shell = document.createElement('div');
    shell.style.cssText = 'display:flex;height:100vh;width:100vw;';
    rootEl.replaceChildren(shell);
    mountedSessionKey = key;
    mountedStudio = mountDotworkStudio(shell, {
      project: session.project,
      sessionId: session.sessionId ?? undefined,
      endpoint: session.endpoint ?? undefined,
      windowId: windowIdentity.windowId,
      windowBound: windowIdentity.windowBound,
      enginePlugins: session.enginePlugins,
      initialRightTab: 'design',
    });
  };

  const unsub = ctx.subscribeView('ui', render);
  render();

  return () => {
    unsub();
    mountedStudio?.dispose();
    mountedStudio = null;
    group.dispose();
  };
}

const rootEl = document.getElementById('root');
if (rootEl) {
  const dispose = bootZeroReactWebStudio(rootEl);
  window.addEventListener('pagehide', dispose, { once: true });
}
