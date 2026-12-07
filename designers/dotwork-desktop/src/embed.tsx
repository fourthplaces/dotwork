import React, { useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import '@dotwork/ui/styles.css';
import './styles.css';
import { DotworkStudio } from '@dotwork/studio';
import { buildRegistryForSession, toStudioProject } from './machine/registry';
import type { OpenedTab } from './machine/types';
import { postContext, readEmbedTarget, type EmbedTarget } from './embedTarget';

type Loaded = { tab: OpenedTab } | { waiting: string } | { error: string };

async function openOrWait(t: EmbedTarget, signal: AbortSignal, onWait: (msg: string) => void): Promise<OpenedTab> {
  let sessionId = t.sessionId;
  let snap: Record<string, unknown> | null = null;
  if (t.openPath) {
    const res = await fetch(`${t.server}/api/dotwork/sessions`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ sourcePath: t.openPath, ...(sessionId ? { sessionId } : {}) }),
      signal,
    });
    const body = await res.json();
    if (!res.ok || !body.ok) throw new Error(body.error ?? `open failed (${res.status})`);
    sessionId = body.sessionId;
    snap = body.snapshot ?? null;
  }
  if (!sessionId) throw new Error('Pass ?session=<id> or ?open=<path>.');
  while (!snap) {
    const res = await fetch(`${t.server}/api/dotwork/sessions/${encodeURIComponent(sessionId)}`, { signal });
    if (res.ok) {
      const body = await res.json();
      snap = body.snapshot ?? body;
      break;
    }
    onWait(`Waiting for session “${sessionId}” to open…`);
    await new Promise((r) => setTimeout(r, 1000));
  }
  const s = snap as Record<string, unknown>;
  const str = (k: string): string | null => (typeof s[k] === 'string' && s[k] ? (s[k] as string) : null);
  const pcEntries = Array.isArray(s['pcEntries'])
    ? (s['pcEntries'] as Array<{ target?: unknown; active?: unknown }>)
    : [];
  const activeHtmlEntry = pcEntries.some((e) => e?.active === true && e?.target === 'html');
  const anyActiveEntry = pcEntries.some((e) => e?.active === true);
  const fallbackHtmlEntry = !anyActiveEntry && pcEntries[0]?.target === 'html';
  const inferredEngine =
    str('engine') ??
    (str('renderModuleId')
      ? 'render-module'
      : activeHtmlEntry || fallbackHtmlEntry
        ? 'html'
        : 'particle');
  return {
    path: t.openPath ?? str('title') ?? sessionId,
    title: str('title') ?? 'Dotwork Project',
    sessionId,
    endpoint: `${t.server}/api/dotwork/sessions/${encodeURIComponent(sessionId)}`,
    renderModuleId: str('renderModuleId'),
    engine: inferredEngine,
    activePcPath: str('activePcPath') ?? undefined,
  };
}

function EmbeddedStudio({ target }: { target: EmbedTarget }): React.ReactElement {
  const [state, setState] = useState<Loaded>({ waiting: 'Opening…' });
  useEffect(() => {
    const ctl = new AbortController();
    openOrWait(target, ctl.signal, (waiting) => setState({ waiting }))
      .then((tab) => setState({ tab }))
      .catch((e: unknown) => {
        if (!ctl.signal.aborted) setState({ error: e instanceof Error ? e.message : String(e) });
      });
    return () => ctl.abort();
  }, [target]);

  const project = useMemo(() => {
    if (!('tab' in state)) return null;
    return toStudioProject(state.tab, buildRegistryForSession({}, state.tab.sessionId));
  }, [state]);

  if (!('tab' in state) || !project) {
    const text = 'error' in state ? state.error : 'waiting' in state ? state.waiting : 'Opening…';
    return (
      <div className="desk-loader-stage" role="status" aria-live="polite">
        {'error' in state ? null : <span className="desk-loader-ring" aria-hidden="true" />}
        <div className="desk-loader-title">{text}</div>
      </div>
    );
  }
  return (
    <div
      className="desk-studio-frame"
      data-dw-viewport={target.viewport}
      style={{ display: 'flex', height: '100%' }}
    >
      <DotworkStudio
        project={project}
        sessionId={state.tab.sessionId}
        endpoint={state.tab.endpoint}
        layout={target.layout}
        hideChat={target.hideChat}
        initialRightTab="design"
        onSelectionContext={(ctx) => postContext(target, ctx.label, ctx.data)}
      />
    </div>
  );
}

const target = readEmbedTarget(window.location.search, window.location.origin, window.location.pathname);
createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <EmbeddedStudio target={target} />
  </React.StrictMode>,
);
