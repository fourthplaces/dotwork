// Workspace side-effect engine.
// Owns ALL host-environment side effects for the `workspace` domain:
// 1. Single authoritative writer of `document.documentElement`'s `data-pc-variant` attribute
//    (composing `workspace.studioTheme`, `workspace.studioDensity`, and optional self-host HMR
//    `stage.activeDocVariants` so they never clobber each other).
// 2. Bidirectional HTTP sync for AI Standards (`/api/dotwork/sessions/{id}/standards` or
//    `/api/dotwork/standards` -> `dotwork.toml`), with sequence cancellation against stale responses.
// 3. Clipboard copy (`navigator.clipboard.writeText`) on `ui/textCopied`.

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type {
  StudioDensity,
  StudioTheme,
  WorkspaceAiStandardsConfig,
} from './state.ts';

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
const EMPTY_DOC_VARIANTS: readonly string[] = [];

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

export const workspaceEngine: EngineCreator<DotworkState, DotworkEvent, WorkspaceEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  let disposed = false;
  let loadSeq = 0;
  let saveSeq = 0;
  let lastTheme: StudioTheme | null = null;
  let lastDensity: StudioDensity | null = null;
  let lastDocVariants: readonly string[] | null = null;
  let lastQuickFindOpen = getState().modals.quickFind;

  const enableSelfHostHmr = Boolean(deps.enableSelfHostHmr);
  const doFetch = deps.fetchImpl ?? (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : null);
  const standardsEndpoint =
    deps.standardsEndpoint !== undefined ? deps.standardsEndpoint : resolveDefaultStandardsEndpoint();

  // Capture any host-supplied non-appearance tokens on `<html>` once so we never clobber them.
  const preservedExternalTokens: string[] =
    typeof document !== 'undefined' && document.documentElement
      ? (document.documentElement.getAttribute('data-pc-variant') ?? '')
          .split(/\s+/)
          .filter((t) => Boolean(t) && !APPEARANCE_TOKENS.has(t))
      : [];

  // Hydrate initial theme/density once from `<html data-pc-variant="...">` if the host page
  // pre-configured one (e.g. `dotwork board --theme light`), keeping React components 100% pure.
  const domInitial = readInitialDomAppearance();
  const initialState = getState();
  if (
    domInitial.theme !== initialState.workspace.studioTheme ||
    domInitial.density !== initialState.workspace.studioDensity
  ) {
    dispatch({
      type: 'workspace/appearanceHydrated',
      theme: domInitial.theme,
      density: domInitial.density,
    });
  }

  const syncDocumentAppearance = (state: DotworkState) => {
    if (typeof document === 'undefined' || !document.documentElement) return;
    const theme = state.workspace.studioTheme;
    const density = state.workspace.studioDensity;
    const docVariants = enableSelfHostHmr ? state.stage.activeDocVariants : EMPTY_DOC_VARIANTS;
    if (theme === lastTheme && density === lastDensity && docVariants === lastDocVariants) return;
    lastTheme = theme;
    lastDensity = density;
    lastDocVariants = docVariants;
    const attr = buildAppearanceAttr(
      theme,
      density,
      docVariants,
      enableSelfHostHmr,
      preservedExternalTokens,
    );
    if (attr) {
      document.documentElement.setAttribute('data-pc-variant', attr);
    } else {
      document.documentElement.removeAttribute('data-pc-variant');
    }
  };

  const fetchStandards = () => {
    if (!standardsEndpoint || !doFetch || disposed) return;
    const seq = ++loadSeq;
    void doFetch(standardsEndpoint)
      .then((res) => (res.ok ? res.json() : null))
      .then((data: { ok?: boolean; standards?: WorkspaceAiStandardsConfig; tomlSnippet?: string } | null) => {
        if (disposed || seq !== loadSeq || !data?.ok || !data.standards) return;
        dispatch({
          type: 'workspace/aiStandardsLoaded',
          standards: data.standards,
          tomlSnippet: typeof data.tomlSnippet === 'string' ? data.tomlSnippet : undefined,
          syncedToDisk: true,
        });
      })
      .catch(() => {
        if (disposed || seq !== loadSeq) return;
        dispatch({ type: 'workspace/aiStandardsLoadFailed' });
      });
  };

  const saveStandards = (standards: WorkspaceAiStandardsConfig) => {
    // Invalidate any in-flight GET so an older disk read cannot overwrite a newer user edit.
    loadSeq += 1;
    if (!standardsEndpoint || !doFetch || disposed) return;
    const seq = ++saveSeq;
    dispatch({ type: 'workspace/aiStandardsSaveStarted' });
    void doFetch(standardsEndpoint, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(standards),
    })
      .then((res) => (res.ok ? res.json() : null))
      .then((data: { ok?: boolean; tomlSnippet?: string } | null) => {
        if (disposed || seq !== saveSeq) return;
        if (data?.ok) {
          dispatch({
            type: 'workspace/aiStandardsSaved',
            tomlSnippet: typeof data.tomlSnippet === 'string' ? data.tomlSnippet : undefined,
            syncedToDisk: true,
          });
        } else {
          dispatch({ type: 'workspace/aiStandardsSaveFailed' });
        }
      })
      .catch(() => {
        if (disposed || seq !== saveSeq) return;
        dispatch({ type: 'workspace/aiStandardsSaveFailed' });
      });
  };

  syncDocumentAppearance(getState());
  fetchStandards();

  return {
    handleEvent(event, state) {
      syncDocumentAppearance(state);

      // Refresh AI Standards from disk whenever Quick Find opens (replaces `useAiStandards(quickFindOpen)`).
      const quickFindOpen = state.modals.quickFind;
      if (quickFindOpen && !lastQuickFindOpen) {
        fetchStandards();
      }
      lastQuickFindOpen = quickFindOpen;

      if (event.type === 'ui/aiStandardsChanged') {
        saveStandards(event.standards);
      } else if (event.type === 'ui/textCopied') {
        if (deps.writeClipboardText) {
          void Promise.resolve(deps.writeClipboardText(event.text)).catch((err) => {
            console.warn('[dotwork] clipboard copy failed:', err);
          });
        } else if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
          void navigator.clipboard.writeText(event.text).catch((err) => {
            console.warn('[dotwork] clipboard copy failed:', err);
          });
        }
      }
    },
    dispose() {
      disposed = true;
      loadSeq += 1;
      saveSeq += 1;
      // On dispose, strip any self-host HMR document variants while preserving Studio theme/density.
      if (enableSelfHostHmr && typeof document !== 'undefined' && document.documentElement) {
        const st = getState();
        const attr = buildAppearanceAttr(
          st.workspace.studioTheme,
          st.workspace.studioDensity,
          [],
          false,
          preservedExternalTokens,
        );
        if (attr) {
          document.documentElement.setAttribute('data-pc-variant', attr);
        } else {
          document.documentElement.removeAttribute('data-pc-variant');
        }
      }
    },
  };
};
