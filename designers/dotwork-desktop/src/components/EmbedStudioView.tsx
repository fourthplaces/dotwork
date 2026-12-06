import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { DotworkStudio, type StudioSessionSnapshot } from '@dotwork/studio';
import {
  COMPACT_CANVAS_BREAKPOINT_PX,
  DEFAULT_SERVER_BASE,
  parseEmbedParams,
  type EmbedParams,
} from '../embedParams';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from '../machine/registry';
import type { OpenedTab } from '../machine/types';

export { parseEmbedParams, type EmbedParams };

interface ResolvedSession {
  sessionId: string;
  endpoint: string;
  snapshot: StudioSessionSnapshot;
  sourcePath: string;
}

interface SessionListItem {
  id: string;
  title?: string;
  engine?: string | null;
  sourcePath?: string | null;
}

function snapshotToTab(resolved: ResolvedSession): OpenedTab {
  const snap = resolved.snapshot as StudioSessionSnapshot & {
    engine?: string | null;
    renderModuleId?: string | null;
    activePcPath?: string | null;
    sourcePath?: string | null;
  };
  return {
    sessionId: resolved.sessionId,
    endpoint: resolved.endpoint,
    path: resolved.sourcePath || snap.sourcePath || resolved.sessionId,
    title: snap.title || 'Untitled Project',
    engine: snap.engine ?? '',
    renderModuleId: snap.renderModuleId ?? null,
    activePcPath: snap.activePcPath ?? undefined,
  };
}

function isStudioSelfHostPath(projectPath: string | null | undefined): boolean {
  if (!projectPath) return false;
  const norm = projectPath.replace(/\\/g, '/').replace(/\/+$/, '');
  return norm.endsWith('/libs/ui/src/studio-ui.dotproj');
}

export function EmbedStudioView(): React.ReactElement {
  const params = useMemo(
    () =>
      parseEmbedParams(
        typeof window !== 'undefined' ? window.location.search : '',
        typeof window !== 'undefined'
          ? { origin: window.location.origin, pathname: window.location.pathname }
          : null,
      ),
    [],
  );

  const rootRef = useRef<HTMLDivElement | null>(null);
  const [compactViewport, setCompactViewport] = useState<boolean>(() =>
    typeof window !== 'undefined' ? window.innerWidth < COMPACT_CANVAS_BREAKPOINT_PX : false,
  );
  const [resolved, setResolved] = useState<ResolvedSession | null>(null);
  const [error, setError] = useState<string | null>(null);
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

  const loadSession = useCallback(async () => {
    if (!params.openPath && !params.sessionId) {
      setLoading(false);
      setError(null);
      try {
        const res = await fetch(`${params.server}/api/dotwork/sessions`);
        if (res.ok) {
          const data = (await res.json()) as { sessions?: SessionListItem[] };
          setSessions(Array.isArray(data.sessions) ? data.sessions : []);
        }
      } catch {
        // Server not reachable yet; launcher still lets the user retry.
      }
      return;
    }

    setLoading(true);
    setError(null);
    try {
      if (params.sessionId) {
        const endpoint = `${params.server}/api/dotwork/sessions/${encodeURIComponent(params.sessionId)}`;
        const res = await fetch(endpoint);
        const data = (await res.json()) as {
          ok?: boolean;
          error?: string;
          sessionId?: string;
          snapshot?: StudioSessionSnapshot;
        };
        if (!res.ok || !data.ok || !data.snapshot) {
          throw new Error(data.error || `Failed to load session ${params.sessionId} (${res.status})`);
        }
        setResolved({
          sessionId: data.sessionId || params.sessionId,
          endpoint,
          snapshot: data.snapshot,
          sourcePath: params.openPath || params.sessionId,
        });
      } else if (params.openPath) {
        const res = await fetch(`${params.server}/api/dotwork/sessions`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ sourcePath: params.openPath }),
        });
        const data = (await res.json()) as {
          ok?: boolean;
          error?: string;
          sessionId?: string;
          snapshot?: StudioSessionSnapshot;
        };
        if (!res.ok || !data.ok || !data.sessionId || !data.snapshot) {
          throw new Error(data.error || `Failed to open ${params.openPath} (${res.status})`);
        }
        setResolved({
          sessionId: data.sessionId,
          endpoint: `${params.server}/api/dotwork/sessions/${encodeURIComponent(data.sessionId)}`,
          snapshot: data.snapshot,
          sourcePath: params.openPath,
        });
      }
    } catch (err) {
      setResolved(null);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [params.openPath, params.sessionId, params.server]);

  useEffect(() => {
    void loadSession();
  }, [loadSession, retryCount]);

  useEffect(() => {
    if (!resolved) {
      document.title = 'Dotwork Studio';
      return;
    }
    const title = resolved.snapshot.title || 'Untitled Project';
    document.title = `${title} • Dotwork`;
  }, [resolved]);

  const studioConfig = useMemo(() => {
    if (!resolved) return null;
    const tab = snapshotToTab(resolved);
    const registry = buildRegistryForSession({}, tab.sessionId);
    const project = toStudioProject(tab, registry);
    const activeEngineId = resolveTargetId(tab, registry);
    const engines = registry.list().map((eng) => ({
      id: eng.targetId,
      label: eng.capabilities.label,
    }));
    return { tab, project, activeEngineId, engines };
  }, [resolved]);

  if (loading) {
    return (
      <div className="desk-embed-status" role="status" aria-live="polite">
        <span className="desk-loader-ring" aria-hidden="true" />
        <div className="desk-embed-status-title">Connecting to Dotwork session…</div>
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
      <div ref={rootRef} className="desk-embed-root">
        <DotworkStudio
          key={resolved.sessionId}
          project={studioConfig.project}
          sessionId={resolved.sessionId}
          endpoint={resolved.endpoint}
          layout={effectiveLayout}
          hideChat={!params.showChat}
          initialRightTab={params.rightTab}
          engines={studioConfig.engines}
          activeEngineId={studioConfig.activeEngineId}
          enableSelfHostHmr={isStudioSelfHostPath(studioConfig.tab.path)}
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
