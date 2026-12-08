// Thin browser shell for Dotwork Studio.
// Mounts `<DotworkStudio />` directly against `dotwork-server` (`/api/dotwork/projects` +
// `/api/dotwork/sessions` + `/ws`) with zero legacy board/WasmRenderStudio wiring.

import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import {
  buildIsolatedSurfaceUrl,
  defineNativeSurfacePlugin,
  defineWebSurfacePlugin,
  generateBridgeToken,
} from '@dotwork/code-runtime';
import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  DotworkStudio,
  loadCustomEnginePlugin,
  type StudioProject,
} from '@dotwork/studio';

interface ActiveSession {
  project: StudioProject;
  sessionId?: string;
  endpoint?: string;
  enginePlugins?: RenderEnginePlugin[];
}

async function resolveInitialSession(): Promise<ActiveSession> {
  const params = new URLSearchParams(window.location.search);
  const serverBase = (params.get('server') ?? '').replace(/\/+$/, '');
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
        const body = (await res.json()) as {
          projects?: Array<{ path?: string; name?: string }>;
        };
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

    if ((targetId === 'swiftui' || targetId === 'compose') && activePcPath) {
      const encodedPc = activePcPath
        .replace(/^\/+/, '')
        .split('/')
        .map((seg) => encodeURIComponent(seg))
        .join('/');
      const base = endpoint.replace(/\/$/, '');
      const buildQs = ({
        component,
        width,
        height,
        scale,
        colorScheme,
      }: {
        component?: string;
        width: number;
        height: number;
        scale: number;
        colorScheme: 'dark' | 'light';
      }) => {
        const qs = new URLSearchParams({
          width: String(width),
          height: String(height),
          scale: String(scale),
          colorScheme,
        });
        if (component) qs.set('component', component);
        return qs.toString();
      };
      const isCompose = targetId === 'compose';
      const nativePlugin = defineNativeSurfacePlugin({
        targetId,
        label: isCompose ? 'Jetpack Compose' : 'SwiftUI Native',
        categoryLabel: isCompose ? 'Android / Kotlin' : 'iOS / macOS',
        pluralLabel: isCompose ? 'Compose Screens' : 'SwiftUI Views',
        presets: isCompose
          ? [
              { id: 'pixel', label: 'Pixel 9 Pro', width: 412, height: 915, scale: 1, cornerRadius: 36 },
              { id: 'tablet', label: 'Galaxy Tab', width: 800, height: 1120, scale: 1, cornerRadius: 20 },
              { id: 'desktop', label: 'Desktop', width: 960, height: 640, scale: 1, cornerRadius: 12 },
            ]
          : undefined,
        resolvePreview: () => ({
          buildPreviewUrl: (p) => `${base}/native-preview/${encodedPc}?${buildQs(p)}`,
          buildStreamUrl: (p) => `${base}/surface-stream/${encodedPc}?${buildQs(p)}`,
        }),
      });
      const existingIdx = enginePlugins.findIndex((p) => p.targetId === targetId);
      if (existingIdx >= 0) enginePlugins[existingIdx] = nativePlugin;
      else enginePlugins.push(nativePlugin);

      const project = createTargetProject({
        id: sessionId,
        title,
        targetId,
        surfaceKind: 'dom',
        pcPath: activePcPath,
        badge: nativePlugin.capabilities.label,
      });
      return { project, sessionId, endpoint, enginePlugins };
    }

    const isSkinOrBrushwork =
      Boolean(renderModuleId) ||
      engine === 'render-module' ||
      targetId === 'dotwork/skin' ||
      targetId === 'dotwork/brushwork';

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

function WebStudioApp(): React.ReactElement {
  const [active, setActive] = useState<ActiveSession | null>(null);

  useEffect(() => {
    let cancelled = false;
    void resolveInitialSession().then((res) => {
      if (!cancelled) setActive(res);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  if (!active) {
    return (
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100vh' }}>
        Loading Dotwork Studio…
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', height: '100vh', width: '100vw' }}>
      <DotworkStudio
        project={active.project}
        sessionId={active.sessionId}
        endpoint={active.endpoint}
        enginePlugins={active.enginePlugins}
        initialRightTab="design"
      />
    </div>
  );
}

const rootEl = document.getElementById('root');
if (rootEl) {
  createRoot(rootEl).render(
    <React.StrictMode>
      <WebStudioApp />
    </React.StrictMode>,
  );
}
