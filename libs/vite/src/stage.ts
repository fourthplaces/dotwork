import path from 'node:path';

export interface DotworkViteStageOptions {
  /** Route path serving the isolated stage HTML (defaults to `'/__dotwork/stage'`). */
  path?: string;
  /**
   * Optional host-app wrapper module path relative to Vite root (e.g. `'./src/dotwork-stage.tsx'`).
   * May export `StageWrapper` or `default` receiving `{ children, mode, variants, selectedNodeId }`
   * — ideal for mounting theme/router/i18n providers such as `<PrismTheme>`.
   */
  wrapper?: string;
  /** Optional side-effect imports loaded before stage mount (e.g. font or global CSS stylesheets). */
  imports?: string[];
}

export const VIRTUAL_STAGE_ENTRY_ID = '/@dotwork/stage-entry.tsx';
export const VIRTUAL_STAGE_BRIDGE_ID = '/@dotwork/canvas-bridge.ts';

/**
 * Validate a `?entry=` query parameter as a safe relative `.pc` path inside the project.
 * Rejects path traversal (`..`), absolute paths, backslashes, and URL schemes.
 */
export function sanitizeStageEntryPath(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim().replace(/^\/+/, '');
  if (!trimmed || !trimmed.endsWith('.pc')) return null;
  if (trimmed.includes('\\') || /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(trimmed)) return null;
  const parts = trimmed.split('/');
  if (parts.some((seg) => !seg || seg === '.' || seg === '..')) return null;
  return parts.join('/');
}

/**
 * Validate an optional `?component=` export name as a safe JS identifier.
 */
export function sanitizeComponentName(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(trimmed)) return null;
  return trimmed;
}

/**
 * Resolve the Vite-loadable URL path (relative to Vite `rootDir`) for a `.pc` entry inside `pcDir`.
 */
export function resolveStageEntryViteUrl(
  rootDir: string,
  pcDir: string,
  entryRel: string,
): string | null {
  const safeRel = sanitizeStageEntryPath(entryRel);
  if (!safeRel) return null;
  const absPc = path.resolve(pcDir, safeRel);
  const absPcDir = path.resolve(pcDir);
  if (!absPc.startsWith(absPcDir + path.sep) && absPc !== absPcDir) {
    return null;
  }
  const relToRoot = path.relative(path.resolve(rootDir), absPc).replace(/\\/g, '/');
  if (relToRoot.startsWith('..')) {
    return `/@fs/${absPc.replace(/\\/g, '/').replace(/^\/+/, '')}`;
  }
  return `/${relToRoot.replace(/^\/+/, '')}`;
}

/**
 * Render the minimal HTML shell for `/__dotwork/stage`.
 * Loads Vite's HMR client and the virtual `/@dotwork/stage-entry.tsx` module — zero inline app code.
 */
export function renderStageHtml(title = 'Dotwork Stage'): string {
  const safeTitle = title.replace(/[<>&"]/g, (ch) =>
    ch === '<' ? '&lt;' : ch === '>' ? '&gt;' : ch === '&' ? '&amp;' : '&quot;',
  );
  return `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>${safeTitle}</title>
    <style>
      html, body, #dw-stage-root {
        margin: 0;
        padding: 0;
        min-height: 100%;
        box-sizing: border-box;
      }
    </style>
    <script type="module" src="/@vite/client"></script>
  </head>
  <body>
    <div id="dw-stage-root"></div>
    <script type="module" src="${VIRTUAL_STAGE_ENTRY_ID}"></script>
  </body>
</html>`;
}

/**
 * Generate the dev-only virtual React stage module (`/@dotwork/stage-entry.tsx`) executed inside
 * the host app's Vite dev server. Uses the host app's own React/ReactDOM and optional `<StageWrapper>`
 * (e.g. `<PrismTheme>`) while speaking the single-source `dotwork.canvas-bridge/v1` protocol.
 */
export function renderStageEntryModule(opts: {
  pcDirVitePrefix: string;
  bridgeModuleId?: string;
  wrapperModuleId?: string | null;
  extraImports?: string[];
}): string {
  const bridgeId = opts.bridgeModuleId ?? VIRTUAL_STAGE_BRIDGE_ID;
  const extraImportLines = (opts.extraImports ?? [])
    .filter((s) => typeof s === 'string' && s.trim().length > 0)
    .map((s) => `import ${JSON.stringify(s.trim())};`)
    .join('\n');

  const wrapperImportLine = opts.wrapperModuleId
    ? `import * as UserStageWrapperModule from ${JSON.stringify(opts.wrapperModuleId)};`
    : 'const UserStageWrapperModule = null;';

  return `import React, { Component, createContext, useContext, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { attachDomCanvasBridge, computeRevealOverrides } from ${JSON.stringify(bridgeId)};
${extraImportLines}
${wrapperImportLine}

const PC_DIR_PREFIX = ${JSON.stringify(opts.pcDirVitePrefix)};

export interface DotworkStageContextValue {
  mode: 'design' | 'preview';
  variants: Record<string, boolean>;
  selectedNodeId: string | null;
  nodeOverrides: Record<string, Record<string, unknown>>;
}

const DotworkStageContext = createContext<DotworkStageContextValue>({
  mode: 'design',
  variants: {},
  selectedNodeId: null,
  nodeOverrides: {},
});

export function useDotworkStageMode(): 'design' | 'preview' {
  return useContext(DotworkStageContext).mode;
}

export function usePcLiveOverride(nodeId: string): Record<string, unknown> {
  return useContext(DotworkStageContext).nodeOverrides[nodeId] ?? {};
}

class PcStageErrorBoundary extends Component<
  {
    resetKey: number;
    onError: (err: Error) => void;
    children: React.ReactNode;
  },
  { error: Error | null }
> {
  constructor(props: { resetKey: number; onError: (err: Error) => void; children: React.ReactNode }) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    this.props.onError(error);
  }

  componentDidUpdate(prevProps: { resetKey: number }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  render() {
    if (this.state.error) {
      return React.createElement(
        'div',
        {
          'data-dw-stage-error': '1',
          style: {
            padding: '16px',
            margin: '12px',
            borderRadius: '8px',
            border: '1px solid #ef4444',
            background: '#fef2f2',
            color: '#991b1b',
            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
            fontSize: '12px',
            whiteSpace: 'pre-wrap',
          },
        },
        'Dotwork Stage render error:\\n' + (this.state.error.stack || this.state.error.message),
      );
    }
    return this.props.children;
  }
}

function isReactComponentExport(
  val: unknown,
): val is React.ComponentType<Record<string, unknown>> {
  return (
    typeof val === 'function' ||
    (typeof val === 'object' &&
      val !== null &&
      typeof (val as Record<string, unknown>).$$typeof === 'symbol')
  );
}

function resolveStageComponent(
  mod: Record<string, unknown>,
  requestedName: string | null,
): React.ComponentType<Record<string, unknown>> | null {
  if (requestedName && isReactComponentExport(mod[requestedName])) {
    return mod[requestedName];
  }
  if (isReactComponentExport(mod.default)) {
    return mod.default;
  }
  for (const [key, val] of Object.entries(mod)) {
    if (/^[A-Z]/.test(key) && isReactComponentExport(val)) {
      return val;
    }
  }
  return null;
}

function resolveEntryUrl(entryParam: string | null): string | null {
  if (!entryParam) return null;
  const clean = entryParam.trim().replace(/^\\/+/, '');
  if (!clean || !clean.endsWith('.pc') || clean.includes('..') || clean.includes('\\\\')) {
    return null;
  }
  const base = PC_DIR_PREFIX.endsWith('/') ? PC_DIR_PREFIX : PC_DIR_PREFIX + '/';
  return base + clean;
}

function DotworkStageApp() {
  const params = new URLSearchParams(window.location.search);
  const entryParam = params.get('entry');
  const componentParam = params.get('component');
  const takeParam = params.get('take');

  const [mode, setMode] = useState<'design' | 'preview'>(() =>
    params.get('mode') === 'preview' ? 'preview' : 'design',
  );
  const [variants, setVariants] = useState<Record<string, boolean>>({});
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [nodeOverrides, setNodeOverrides] = useState<Record<string, Record<string, unknown>>>({});
  const [revealOverrides, setRevealOverrides] = useState<Record<string, Record<string, unknown>>>({});
  const [Comp, setComp] = useState<React.ComponentType<Record<string, unknown>> | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadSeq, setReloadSeq] = useState(0);
  const [bridgeRef] = useState<{ current: ReturnType<typeof attachDomCanvasBridge> | null }>({
    current: null,
  });

  // Publish merged @reveal + live 60fps patchNodeOverrides to dev-only compiled .pc.tsx spreads
  // before rendering children so external components (e.g. Prism Dialog) react instantaneously!
  const mergedOverrides: Record<string, Record<string, unknown>> = {};
  for (const [k, v] of Object.entries(revealOverrides)) {
    mergedOverrides[k] = { ...v };
  }
  for (const [k, v] of Object.entries(nodeOverrides)) {
    mergedOverrides[k] = { ...(mergedOverrides[k] ?? {}), ...v };
  }
  (globalThis as Record<string, unknown>).__dwStageOverrides = mergedOverrides;
  const overrideKey = JSON.stringify(mergedOverrides);

  useEffect(() => {
    if (typeof document === 'undefined' || !document.body) return;
    const nextReveal = computeRevealOverrides(document.body, selectedNodeId);
    setRevealOverrides((prev) =>
      JSON.stringify(prev) === JSON.stringify(nextReveal) ? prev : nextReveal,
    );
    bridgeRef.current?.scheduleRects();
  }, [selectedNodeId, Comp, reloadSeq]);

  useEffect(() => {
    const bridge = attachDomCanvasBridge({
      root: document.getElementById('dw-stage-root'),
      targetId: 'html',
      settleDebounceMs: 16,
      onModeChange: (nextMode) => setMode(nextMode),
      onVariantsChange: (nextVariants) => {
        const normalized: Record<string, boolean> = {};
        for (const [k, v] of Object.entries(nextVariants)) {
          normalized[k] = Boolean(v);
          const bare = k.includes('::') ? k.slice(k.lastIndexOf('::') + 2) : k.includes('.') ? k.slice(k.lastIndexOf('.') + 1) : k;
          if (bare && !(bare in normalized)) {
            normalized[bare] = Boolean(v);
          }
        }
        setVariants(normalized);
      },
      onPatchNodeOverrides: (nodeId, overrides) => {
        setNodeOverrides((prev) => ({
          ...prev,
          [nodeId]: { ...(prev[nodeId] ?? {}), ...overrides },
        }));
      },
      onSelectNode: (nodeId) => setSelectedNodeId(nodeId),
      onReset: () => {
        setVariants({});
        setNodeOverrides({});
        setSelectedNodeId(null);
        setReloadSeq((n) => n + 1);
      },
    });
    bridgeRef.current = bridge;

    const onHmrSettled = () => {
      setReloadSeq((n) => n + 1);
      bridge.notifyUpdated('hot');
    };
    window.addEventListener('dotwork:hmr-settled', onHmrSettled);
    const hot = (import.meta as unknown as {
      hot?: {
        on?: (event: string, cb: () => void) => void;
        off?: (event: string, cb: () => void) => void;
      };
    }).hot;
    hot?.on?.('dotwork:hmr-settled', onHmrSettled);
    return () => {
      window.removeEventListener('dotwork:hmr-settled', onHmrSettled);
      hot?.off?.('dotwork:hmr-settled', onHmrSettled);
      bridge.dispose();
      bridgeRef.current = null;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const url = resolveEntryUrl(entryParam);
    if (!url) {
      setComp(null);
      setLoadError(
        entryParam
          ? 'Invalid stage entry path: ' + entryParam
          : 'Missing ?entry=<path.pc> query parameter.',
      );
      return;
    }

    const queryParts: string[] = [];
    if (takeParam) queryParts.push('take=' + encodeURIComponent(takeParam));
    if (reloadSeq > 0) queryParts.push('t=' + String(reloadSeq));
    const fullUrl = queryParts.length > 0 ? url + '?' + queryParts.join('&') : url;

    import(/* @vite-ignore */ fullUrl)
      .then((mod) => {
        if (cancelled) return;
        const resolved = resolveStageComponent(mod as Record<string, unknown>, componentParam);
        if (!resolved) {
          const msg = 'No React component export found in ' + entryParam;
          setComp(null);
          setLoadError(msg);
          bridgeRef.current?.reportError({ message: msg, file: entryParam ?? undefined });
          return;
        }
        setLoadError(null);
        setComp(() => resolved);
        bridgeRef.current?.scheduleRects();
      })
      .catch((err) => {
        if (cancelled) return;
        const msg = err instanceof Error ? err.message : String(err);
        setComp(null);
        setLoadError(msg);
        bridgeRef.current?.reportError({
          message: msg,
          file: entryParam ?? undefined,
          stack: err instanceof Error ? err.stack : undefined,
        });
      });

    return () => {
      cancelled = true;
    };
  }, [entryParam, componentParam, takeParam, reloadSeq]);

  const Wrapper =
    (UserStageWrapperModule &&
      ((UserStageWrapperModule as Record<string, unknown>).StageWrapper ||
        (UserStageWrapperModule as Record<string, unknown>).default)) as
      | React.ComponentType<
          DotworkStageContextValue & { children?: React.ReactNode }
        >
      | undefined;

  const ctxValue: DotworkStageContextValue = {
    mode,
    variants,
    selectedNodeId,
    nodeOverrides,
  };

  let body: React.ReactNode;
  if (loadError) {
    body = React.createElement(
      'div',
      {
        'data-dw-stage-error': '1',
        style: {
          padding: '16px',
          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
          fontSize: '12px',
          color: '#b91c1c',
        },
      },
      loadError,
    );
  } else if (!Comp) {
    body = React.createElement(
      'div',
      {
        'data-dw-stage-loading': '1',
        style: {
          padding: '16px',
          fontFamily: 'system-ui, sans-serif',
          fontSize: '13px',
          color: '#6b7280',
        },
      },
      'Loading ' + (entryParam ?? 'stage') + '…',
    );
  } else {
    const compProps: Record<string, unknown> =
      overrideKey !== '{}' ? { 'data-dw-override-key': overrideKey } : {};
    const dwVariants = (Comp as unknown as {
      __dwVariants?: { flags?: string[]; groups?: Record<string, string[]> };
    }).__dwVariants;
    if (dwVariants) {
      for (const flag of dwVariants.flags ?? []) {
        if (variants[flag]) compProps[flag] = true;
      }
      for (const [group, states] of Object.entries(dwVariants.groups ?? {})) {
        for (const st of states) {
          if (variants[st]) {
            compProps[group] = st;
            break;
          }
        }
      }
    }
    body = React.createElement(
      PcStageErrorBoundary,
      {
        resetKey: reloadSeq,
        onError: (err: Error) => {
          bridgeRef.current?.reportError({
            message: err.message,
            file: entryParam ?? undefined,
            stack: err.stack,
          });
        },
      },
      React.createElement(Comp, compProps),
    );
  }

  const wrapped = Wrapper
    ? React.createElement(Wrapper, ctxValue, body)
    : body;

  return React.createElement(DotworkStageContext.Provider, { value: ctxValue }, wrapped);
}

const mountEl = document.getElementById('dw-stage-root');
if (mountEl) {
  createRoot(mountEl).render(React.createElement(DotworkStageApp));
}
`;
}
