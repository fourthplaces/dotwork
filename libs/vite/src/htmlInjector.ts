import type { DotworkViteStageOptions } from './stage.ts';

export const VIRTUAL_DEV_BRIDGE_ID = '/@dotwork/dev-bridge.js';

export interface HtmlTagDescriptor {
  tag: string;
  attrs?: Record<string, string | boolean>;
  children?: string;
  injectTo?: 'head' | 'body' | 'head-prepend' | 'body-prepend';
}

export function buildDevHtmlTags(
  options: { injectBar?: boolean; stage?: DotworkViteStageOptions | boolean },
  ctx?: { path?: string; originalUrl?: string },
): HtmlTagDescriptor[] {
  if (options.injectBar === false) return [];
  const reqPath = ctx?.originalUrl ?? ctx?.path ?? '';
  const configuredStagePath =
    (typeof options.stage === 'object' && options.stage?.path?.trim()) || '/__dotwork/stage';
  if (reqPath.startsWith(configuredStagePath)) {
    return [];
  }
  return [
    {
      tag: 'script',
      attrs: {
        type: 'module',
        src: VIRTUAL_DEV_BRIDGE_ID,
        'data-dotwork-dev-bridge': '1',
      },
      injectTo: 'head',
    },
    {
      tag: 'script',
      attrs: {
        type: 'module',
        src: '/__dotwork/bar.js',
        'data-dotwork-live-bar': '1',
      },
      injectTo: 'body',
    },
  ];
}

export function renderDevBridgeModule(): string {
  return `
if (!window.__dwDevBridgeInstalled) {
  window.__dwDevBridgeInstalled = true;
  let sessionIdPromise = null;
  const getSessionId = () => {
    if (!sessionIdPromise) {
      sessionIdPromise = fetch('/__dotwork/config')
        .then((r) => (r.ok ? r.json() : null))
        .then((d) => (d && typeof d.sessionId === 'string' ? d.sessionId : null))
        .catch(() => null);
    }
    return sessionIdPromise;
  };
  let sentCount = 0;
  const reportError = (payload) => {
    if (!payload || !payload.message || sentCount >= 40) return;
    sentCount += 1;
    try {
      window.dispatchEvent(new CustomEvent('dotwork:runtime-error', { detail: payload }));
    } catch {}
    void getSessionId().then((sid) => {
      if (!sid) return;
      void fetch('/__dotwork/api/sessions/' + encodeURIComponent(sid) + '/runtime-errors', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(payload),
      }).catch(() => {});
    });
  };
  window.addEventListener('error', (ev) => {
    reportError({
      kind: 'window.onerror',
      message: ev.message || String(ev.error || 'Uncaught error'),
      source: ev.filename || undefined,
      line: ev.lineno || undefined,
      col: ev.colno || undefined,
      stack: ev.error && ev.error.stack ? String(ev.error.stack) : undefined,
    });
  });
  window.addEventListener('unhandledrejection', (ev) => {
    const r = ev.reason;
    reportError({
      kind: 'unhandledrejection',
      message: r && r.message ? String(r.message) : String(r || 'Unhandled promise rejection'),
      stack: r && r.stack ? String(r.stack) : undefined,
    });
  });
  const origConsoleError = console.error.bind(console);
  console.error = (...args) => {
    origConsoleError(...args);
    const msg = args
      .map((a) => {
        if (a instanceof Error) return a.message;
        if (typeof a === 'string') return a;
        try {
          return JSON.stringify(a);
        } catch {
          return String(a);
        }
      })
      .join(' ');
    if (msg && !msg.includes('/__dotwork/')) {
      reportError({ kind: 'console.error', message: msg.slice(0, 1000) });
    }
  };
  window.addEventListener('webglcontextcreationerror', (ev) => {
    reportError({ kind: 'webgl', message: (ev && ev.statusMessage) || 'WebGL context creation failed' });
  }, true);
  if (import.meta.hot) {
    const pendingSettlements = [];
    const normUpdatePath = (p) => {
      if (typeof p !== 'string') return '';
      const qIdx = p.indexOf('?');
      if (qIdx === -1) return p;
      const base = p.slice(0, qIdx);
      const kept = p
        .slice(qIdx + 1)
        .split('&')
        .filter((part) => part.length > 0 && !/^t=[0-9]+$/.test(part));
      return kept.length > 0 ? base + '?' + kept.join('&') : base;
    };
    const normalizeExpectedEntry = (item) => {
      if (typeof item === 'string' && item.length > 0) {
        const key = normUpdatePath(item);
        return key ? { legacyKey: key } : null;
      }
      if (item && typeof item === 'object') {
        const type = typeof item.type === 'string' ? item.type : '';
        const path = normUpdatePath(item.path);
        const acceptedPath = normUpdatePath(item.acceptedPath);
        const timestamp =
          typeof item.timestamp === 'number' && Number.isFinite(item.timestamp)
            ? item.timestamp
            : null;
        if (path || acceptedPath) {
          return { type, path, acceptedPath, timestamp };
        }
      }
      return null;
    };
    const updateMatchesExpected = (u, exp) => {
      if (exp.legacyKey) {
        return u.path === exp.legacyKey || u.acceptedPath === exp.legacyKey;
      }
      if (exp.type && u.type && exp.type !== u.type) return false;
      if (exp.path && u.path !== exp.path) return false;
      if (exp.acceptedPath && u.acceptedPath !== exp.acceptedPath) return false;
      if (exp.timestamp !== null && u.timestamp !== null && u.timestamp !== exp.timestamp) {
        return false;
      }
      return Boolean(exp.path || exp.acceptedPath);
    };
    import.meta.hot.on('dotwork:hmr-full-reload', (detail) => {
      pendingSettlements.length = 0;
      sentCount = 0;
      window.dispatchEvent(new CustomEvent('dotwork:hmr-full-reload', { detail }));
    });
    import.meta.hot.on('dotwork:hmr-settled', (detail) => {
      if (detail && detail.awaitsBrowserApply === true) {
        const rawExpected = Array.isArray(detail.expectedUpdates) ? detail.expectedUpdates : [];
        const expected = rawExpected.map(normalizeExpectedEntry).filter(Boolean);
        if (pendingSettlements.length >= 32) {
          const droppedCount = pendingSettlements.length;
          pendingSettlements.length = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-overflow', {
              detail: { droppedCount, latestDetail: detail },
            }),
          );
        }
        pendingSettlements.push({ detail, expected });
        return;
      }
      sentCount = 0;
      window.dispatchEvent(new CustomEvent('dotwork:hmr-settled', { detail }));
    });
    import.meta.hot.on('vite:afterUpdate', (payload) => {
      if (pendingSettlements.length === 0) return;
      const updates = payload && Array.isArray(payload.updates) ? payload.updates : [];
      const availableUpdates = [];
      for (const u of updates) {
        if (!u || typeof u !== 'object') continue;
        const type = typeof u.type === 'string' ? u.type : '';
        const path = normUpdatePath(u.path);
        const acceptedPath = normUpdatePath(u.acceptedPath);
        const timestamp =
          typeof u.timestamp === 'number' && Number.isFinite(u.timestamp) ? u.timestamp : null;
        if (path || acceptedPath) {
          availableUpdates.push({ type, path, acceptedPath, timestamp, consumed: false });
        }
      }
      const remaining = [];
      for (const entry of pendingSettlements) {
        if (entry.expected.length === 0) {
          sentCount = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-settled', {
              detail: Object.assign({}, entry.detail, { browserApplied: true }),
            }),
          );
          continue;
        }
        for (const u of availableUpdates) {
          if (u.consumed) continue;
          const matchIdx = entry.expected.findIndex((exp) => updateMatchesExpected(u, exp));
          if (matchIdx !== -1) {
            entry.expected.splice(matchIdx, 1);
            u.consumed = true;
          }
        }
        if (entry.expected.length === 0) {
          sentCount = 0;
          window.dispatchEvent(
            new CustomEvent('dotwork:hmr-settled', {
              detail: Object.assign({}, entry.detail, { browserApplied: true }),
            }),
          );
        } else {
          remaining.push(entry);
        }
      }
      pendingSettlements.length = 0;
      for (const entry of remaining) pendingSettlements.push(entry);
    });
    import.meta.hot.on('vite:error', (payload) => {
      pendingSettlements.length = 0;
      const err = payload && payload.err ? payload.err : {};
      try {
        window.dispatchEvent(new CustomEvent('dotwork:hmr-error', { detail: { message: err.message || 'Vite HMR transform error' } }));
      } catch {}
      reportError({
        kind: 'vite:error',
        message: err.message || 'Vite HMR transform error',
        source: err.id || (err.loc && err.loc.file) || undefined,
        line: err.loc && err.loc.line ? Number(err.loc.line) : undefined,
        col: err.loc && err.loc.column ? Number(err.loc.column) : undefined,
        stack: err.frame || err.stack || undefined,
      });
    });
  }
}
`;
}
