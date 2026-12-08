// Thin browser shell for Dotwork Studio.
// Mounts `<DotworkStudio />` directly against `dotwork-server` (`/api/dotwork/projects` +
// `/api/dotwork/sessions` + `/ws`) with zero legacy board/WasmRenderStudio wiring.

import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  DotworkStudio,
  type StudioProject,
} from '@dotwork/studio';

interface ActiveSession {
  project: StudioProject;
  sessionId?: string;
  endpoint?: string;
}

async function resolveInitialSession(): Promise<ActiveSession> {
  const params = new URLSearchParams(window.location.search);
  const serverBase = (params.get('server') ?? '').replace(/\/+$/, '');
  const requestedSession = params.get('session');
  const openPath = params.get('open');
  const requestedModule = params.get('module');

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
    const project = renderModuleId
      ? createRenderProject({ id: sessionId, title, renderModuleId })
      : engine === 'html'
        ? createHtmlProject({ id: sessionId, title })
        : createBrushworkProject({ id: sessionId, title });
    return { project, sessionId, endpoint };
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
