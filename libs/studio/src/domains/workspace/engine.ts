// Workspace side-effect engine — thin `.machine` bridge backed 100% by `studioShell.machine`:
// 1. Keyed `appearanceSync` resource owns `document.documentElement`'s `data-pc-variant` attribute
//    (zero redundant DOM writes on 120Hz events, deterministic HMR cleanup on dispose).
// 2. `latest`-fenced `aiStandards` machine (`idle | loading | saving`) eliminates manual `loadSeq`/`saveSeq`.
// 3. Declared `copyText` effect owns clipboard writes (`ui/textCopied`).

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import {
  DEFAULT_WORKSPACE_AI_STANDARDS,
  formatWorkspaceStandardsToml,
  MAX_SIDEBAR_WIDTH,
  MIN_SIDEBAR_WIDTH,
  type StudioDensity,
  type StudioTheme,
  type WorkspaceAiStandardsConfig,
} from './state.ts';
import { createStudioShellContext } from '../../machines/contexts/studioShell.gen.ts';
import {
  studioShellIo,
  type StudioShellHostPort,
} from '../../machines/contexts/studioShell.io.ts';
import {
  studioShellPure,
  type WorkspaceKernel,
} from '../../machines/contexts/studioShell.pure.ts';

export type WorkspaceEngineDeps = {
  enableSelfHostHmr?: boolean;
  /** Optional explicit AI Standards endpoint (defaults to resolving from `window.location`). */
  standardsEndpoint?: string | null;
  /** Optional custom fetch implementation (for tests / Tauri / embedded hosts). */
  fetchImpl?: typeof globalThis.fetch;
  /** Optional clipboard writer override (for tests / native hosts). */
  writeClipboardText?: (text: string) => Promise<void> | void;
};

const APPEARANCE_TOKENS = new Set(['light', 'atelier', 'compact']);

function resolveDefaultStandardsEndpoint(): string | null {
  if (typeof window === 'undefined' || !window.location) return null;
  const params = new URLSearchParams(window.location.search ?? '');
  const serverParam = params.get('server')?.replace(/\/+$/, '') ?? '';
  const sessionParam = params.get('session') ?? '';
  const base = serverParam || window.location.origin || '';
  if (!base.startsWith('http://') && !base.startsWith('https://')) return null;
  return sessionParam
    ? `${base}/api/dotwork/sessions/${encodeURIComponent(sessionParam)}/standards`
    : `${base}/api/dotwork/standards`;
}

function readInitialDomAppearance(): { theme: StudioTheme; density: StudioDensity } {
  if (typeof document === 'undefined' || !document.documentElement) {
    return { theme: 'dark', density: 'default' };
  }
  const tokens = (document.documentElement.getAttribute('data-pc-variant') ?? '')
    .split(/\s+/)
    .filter(Boolean);
  const theme: StudioTheme = tokens.includes('light')
    ? 'light'
    : tokens.includes('atelier')
      ? 'atelier'
      : 'dark';
  const density: StudioDensity = tokens.includes('compact') ? 'compact' : 'default';
  return { theme, density };
}

function buildAppearanceAttr(
  theme: StudioTheme,
  density: StudioDensity,
  docVariants: readonly string[],
  enableSelfHostHmr: boolean,
  preservedExternalTokens: readonly string[],
): string {
  const out: string[] = [];
  const pushUnique = (tok: string) => {
    const t = tok.trim();
    if (t && !out.includes(t)) out.push(t);
  };
  for (const tok of preservedExternalTokens) pushUnique(tok);
  if (enableSelfHostHmr) {
    for (const tok of docVariants) {
      if (!APPEARANCE_TOKENS.has(tok)) pushUnique(tok);
    }
  }
  if (theme === 'light') pushUnique('light');
  if (theme === 'atelier') pushUnique('atelier');
  if (density === 'compact') pushUnique('compact');
  return out.join(' ');
}

const workspaceKernel: WorkspaceKernel = {
  formatStandardsToml: formatWorkspaceStandardsToml,
  minSidebarWidth: MIN_SIDEBAR_WIDTH,
  maxSidebarWidth: MAX_SIDEBAR_WIDTH,
  defaultAiStandards: DEFAULT_WORKSPACE_AI_STANDARDS,
};

export const workspaceEngine: EngineCreator<DotworkState, DotworkEvent, WorkspaceEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const enableSelfHostHmr = Boolean(deps.enableSelfHostHmr);
  const doFetch =
    deps.fetchImpl ??
    (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : null);
  const standardsEndpoint =
    deps.standardsEndpoint !== undefined ? deps.standardsEndpoint : resolveDefaultStandardsEndpoint();

  const preservedExternalTokens: string[] =
    typeof document !== 'undefined' && document.documentElement
      ? (document.documentElement.getAttribute('data-pc-variant') ?? '')
          .split(/\s+/)
          .filter((t) => Boolean(t) && !APPEARANCE_TOKENS.has(t))
      : [];

  const domInitial = readInitialDomAppearance();
  const initialState = getState();
  const seedTheme =
    domInitial.theme !== initialState.workspace.studioTheme
      ? domInitial.theme
      : initialState.workspace.studioTheme;
  const seedDensity =
    domInitial.density !== initialState.workspace.studioDensity
      ? domInitial.density
      : initialState.workspace.studioDensity;

  if (
    seedTheme !== initialState.workspace.studioTheme ||
    seedDensity !== initialState.workspace.studioDensity
  ) {
    dispatch({
      type: 'workspace/appearanceHydrated',
      theme: seedTheme,
      density: seedDensity,
    });
  }

  let latestTheme: StudioTheme = seedTheme;
  let latestDensity: StudioDensity = seedDensity;

  const writeDomAppearance = (
    theme: StudioTheme,
    density: StudioDensity,
    docVariants: readonly string[],
    includeHmr: boolean,
  ) => {
    if (typeof document === 'undefined' || !document.documentElement) return;
    const attr = buildAppearanceAttr(
      theme,
      density,
      docVariants,
      includeHmr,
      preservedExternalTokens,
    );
    if (attr) {
      document.documentElement.setAttribute('data-pc-variant', attr);
    } else {
      document.documentElement.removeAttribute('data-pc-variant');
    }
  };

  const workspaceHost: StudioShellHostPort = {
    async fetchStandards(signal) {
      if (!standardsEndpoint || !doFetch) return null;
      const res = await doFetch(standardsEndpoint, { signal });
      if (!res.ok) return null;
      const data = (await res.json()) as {
        ok?: boolean;
        standards?: WorkspaceAiStandardsConfig;
        tomlSnippet?: string;
      } | null;
      if (!data?.ok || !data.standards) return null;
      return {
        standards: data.standards,
        tomlSnippet: typeof data.tomlSnippet === 'string' ? data.tomlSnippet : null,
        syncedToDisk: true,
      };
    },
    async saveStandards(standards, signal) {
      if (!standardsEndpoint || !doFetch) {
        return { ok: false, tomlSnippet: null, syncedToDisk: false };
      }
      const res = await doFetch(standardsEndpoint, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(standards),
        signal,
      });
      if (!res.ok) return { ok: false, tomlSnippet: null, syncedToDisk: false };
      const data = (await res.json()) as { ok?: boolean; tomlSnippet?: string } | null;
      if (!data?.ok) return { ok: false, tomlSnippet: null, syncedToDisk: false };
      return {
        ok: true,
        tomlSnippet: typeof data.tomlSnippet === 'string' ? data.tomlSnippet : null,
        syncedToDisk: true,
      };
    },
    async hydrateStore() {
      return {
        overridesByProject: {},
        customProjects: [],
        renderBoardsByProject: {},
        notes: null,
        sources: null,
        escalations: null,
      };
    },
    async flushStudioState() {},
    async persistNotes() {},
    async saveDoodle() {
      throw new Error('Store persistence handled by storeEngine');
    },
    async saveEscalation() {
      throw new Error('Store persistence handled by storeEngine');
    },
    async copyText(text) {
      if (deps.writeClipboardText) {
        await deps.writeClipboardText(text);
      } else if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
    },
    syncAppearance(key) {
      const [themeRaw, densityRaw, variantsRaw] = key.split('|');
      const theme = (themeRaw || 'dark') as StudioTheme;
      const density = (densityRaw || 'default') as StudioDensity;
      const variants = variantsRaw ? variantsRaw.split(',').filter(Boolean) : [];
      latestTheme = theme;
      latestDensity = density;
      writeDomAppearance(theme, density, variants, enableSelfHostHmr);
      return () => {};
    },
  };

  let prevAiState = 'idle';
  const ctx = createStudioShellContext({
    pure: studioShellPure,
    kernels: { workspaceKernel },
    io: studioShellIo,
    ports: { workspaceHost },
    initialData: {
      shell: {
        studioTheme: seedTheme,
        studioDensity: seedDensity,
        docVariants: enableSelfHostHmr ? [...initialState.stage.activeDocVariants] : [],
      },
    },
    onEvent(ev, snap) {
      if (snap.aiStandards.state === 'saving' && prevAiState !== 'saving') {
        dispatch({ type: 'workspace/aiStandardsSaveStarted' });
      }
      prevAiState = snap.aiStandards.state;

      if (ev.type === 'fetchStandards.ok' && ev.standards) {
        dispatch({
          type: 'workspace/aiStandardsLoaded',
          standards: ev.standards,
          tomlSnippet: ev.tomlSnippet ?? undefined,
          syncedToDisk: ev.syncedToDisk,
        });
      } else if (ev.type === 'fetchStandards.fail') {
        dispatch({ type: 'workspace/aiStandardsLoadFailed' });
      } else if (ev.type === 'saveStandards.ok') {
        dispatch({
          type: 'workspace/aiStandardsSaved',
          tomlSnippet: ev.tomlSnippet ?? undefined,
          syncedToDisk: ev.syncedToDisk,
        });
      } else if (ev.type === 'saveStandards.fail') {
        dispatch({ type: 'workspace/aiStandardsSaveFailed' });
      }
    },
  });

  if (standardsEndpoint && doFetch) {
    ctx.in.aiStandardsRefreshRequested();
  }

  return {
    handleEvent(event, state) {
      const snap = ctx.getSnapshot().shellData;
      if (state.workspace.studioTheme !== snap.studioTheme) {
        ctx.in.themeSelected({ theme: state.workspace.studioTheme });
      }
      if (state.workspace.studioDensity !== snap.studioDensity) {
        ctx.in.densitySelected({ density: state.workspace.studioDensity });
      }
      if (enableSelfHostHmr) {
        const nextVars = state.stage.activeDocVariants;
        if (
          nextVars.length !== snap.docVariants.length ||
          nextVars.some((v, idx) => snap.docVariants[idx] !== v)
        ) {
          ctx.in.docVariantsUpdated({ variants: nextVars });
        }
      }

      const quickFindOpen = ctx.views.modalsUi().quickFind;
      if (state.modals.quickFind && !quickFindOpen) {
        if (standardsEndpoint && doFetch) {
          ctx.in.quickFindOpened({ initialQuery: state.modals.quickFindInitialQuery });
        }
      } else if (!state.modals.quickFind && quickFindOpen) {
        ctx.in.quickFindClosed();
      }

      if (event.type === 'ui/aiStandardsChanged') {
        if (standardsEndpoint && doFetch) {
          ctx.in.aiStandardsChanged({ standards: event.standards });
        }
      } else if (event.type === 'ui/textCopied') {
        ctx.in.textCopied({ text: event.text });
      }
    },
    dispose() {
      ctx.dispose();
      if (enableSelfHostHmr) {
        writeDomAppearance(latestTheme, latestDensity, [], false);
      }
    },
  };
};
