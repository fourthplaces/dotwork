// Unified Studio Shell host port adapter for `studioShell.machine` (`reaches: [workspaceHost]`).
// Combines DOM `data-pc-variant` appearance sync, AI Standards HTTP GET/POST, clipboard copy,
// and standalone `/api/*` store persistence in ONE port for the ONE `studioShell` context (Wall 17).

import type { DotworkState } from '../../app/state.ts';
import type { StudioShellHostPort } from '../../machines/contexts/studioShell.io.ts';

type StudioTheme = DotworkState['workspace']['studioTheme'];
type StudioDensity = DotworkState['workspace']['studioDensity'];
type WorkspaceAiStandardsConfig = DotworkState['workspace']['aiStandards']['config'];
type NoteItem = DotworkState['notes']['items'][number];
type SourceItem = DotworkState['sources']['items'][number];
type EscalationItem = DotworkState['designer']['escalations'][number];

export type StudioShellHostOptions = {
  enableSelfHostHmr?: boolean;
  standardsEndpoint?: string | null;
  fetchImpl?: typeof globalThis.fetch;
  writeClipboardText?: (text: string) => Promise<void> | void;
  /** Optional standalone HTTP store fetch override (defaults to `fetchImpl` / `globalThis.fetch`). */
  fetchFn?: typeof fetch;
  apiBase?: string;
  /** Set false when the outer host (e.g. Tauri .dotproj) owns persistence instead of HTTP /api/*. */
  storeEnabled?: boolean;
};

const APPEARANCE_TOKENS = new Set(['light', 'atelier', 'compact']);

export function resolveDefaultStandardsEndpoint(): string | null {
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

export function readInitialDomAppearance(): { theme: StudioTheme; density: StudioDensity } {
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

export function createStudioShellHostPort(opts: StudioShellHostOptions): {
  port: StudioShellHostPort;
  standardsEndpoint: string | null;
  hasStandardsFetch: boolean;
  storeEnabled: boolean;
  cleanupAppearance: () => void;
} {
  const enableSelfHostHmr = Boolean(opts.enableSelfHostHmr);
  const doFetch =
    opts.fetchImpl ??
    opts.fetchFn ??
    (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : null);
  const storeHttp =
    opts.fetchFn ??
    opts.fetchImpl ??
    (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : null);
  const base = opts.apiBase ?? '';
  const storeEnabled = Boolean(opts.storeEnabled ?? false);
  const standardsEndpoint =
    opts.standardsEndpoint !== undefined ? opts.standardsEndpoint : resolveDefaultStandardsEndpoint();

  const preservedExternalTokens: string[] =
    typeof document !== 'undefined' && document.documentElement
      ? (document.documentElement.getAttribute('data-pc-variant') ?? '')
          .split(/\s+/)
          .filter((t) => Boolean(t) && !APPEARANCE_TOKENS.has(t))
      : [];

  const domInitial = readInitialDomAppearance();
  let latestTheme: StudioTheme = domInitial.theme;
  let latestDensity: StudioDensity = domInitial.density;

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

  async function jsonFetch<T>(url: string, init?: RequestInit): Promise<T> {
    if (!storeHttp) throw new Error('HTTP store fetch unavailable.');
    const res = await storeHttp(`${base}${url}`, init);
    if (!res.ok) {
      let msg = `Request failed (${res.status})`;
      const text = await res.text();
      if (text.trim().startsWith('{')) {
        const parsed = JSON.parse(text) as { error?: string };
        if (parsed?.error) msg = parsed.error;
      }
      throw new Error(msg);
    }
    return (await res.json()) as T;
  }

  const port: StudioShellHostPort = {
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
    async hydrateStore(signal) {
      if (!storeEnabled || !storeHttp) {
        return {
          overridesByProject: {},
          customProjects: [],
          renderBoardsByProject: {},
          notes: null,
          sources: null,
          escalations: null,
        };
      }
      const [studioRes, notesRes, sourcesRes, escRes] = await Promise.allSettled([
        jsonFetch<{
          overrides?: DotworkState['stage']['overridesByProject'];
          customProjects?: DotworkState['workspace']['projects'];
          renderBoards?: DotworkState['stage']['renderBoardsByProject'];
        }>('/api/studio-state', { signal }),
        jsonFetch<{ notes?: NoteItem[] }>('/api/notes', { signal }),
        jsonFetch<{ sources?: SourceItem[] }>('/api/sources', { signal }),
        jsonFetch<{ escalations?: EscalationItem[] }>('/api/escalations', { signal }),
      ]);
      return {
        overridesByProject:
          studioRes.status === 'fulfilled' ? (studioRes.value.overrides ?? {}) : {},
        customProjects:
          studioRes.status === 'fulfilled' ? (studioRes.value.customProjects ?? []) : [],
        renderBoardsByProject:
          studioRes.status === 'fulfilled' ? (studioRes.value.renderBoards ?? {}) : {},
        notes: notesRes.status === 'fulfilled' ? (notesRes.value.notes ?? []) : null,
        sources: sourcesRes.status === 'fulfilled' ? (sourcesRes.value.sources ?? []) : null,
        escalations: escRes.status === 'fulfilled' ? (escRes.value.escalations ?? []) : null,
      };
    },
    async flushStudioState(payload, signal) {
      if (!storeEnabled) return;
      await jsonFetch('/api/studio-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          overrides: payload.overrides,
          customProjects: payload.customProjects,
          renderBoards: payload.renderBoards,
        }),
        signal,
      });
    },
    async persistNotes(_callId, notes, signal) {
      if (!storeEnabled) return;
      await jsonFetch('/api/notes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ notes }),
        signal,
      });
    },
    async saveDoodle(req, signal) {
      if (!storeEnabled) {
        throw new Error('Standalone HTTP store disabled.');
      }
      const data = await jsonFetch<{ sources?: SourceItem[]; source?: SourceItem }>('/api/sources', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          projectId: req.projectId,
          name: req.title,
          kind: 'doodle',
          dataUrl: req.dataUrl,
        }),
        signal,
      });
      const saved = data.sources?.[0] ?? data.source;
      if (!saved) throw new Error('Server returned no source record.');
      return saved;
    },
    async saveEscalation(req, signal) {
      if (!storeEnabled) {
        throw new Error('Standalone HTTP store disabled.');
      }
      const data = await jsonFetch<{ escalation: EscalationItem }>('/api/escalations', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          projectId: req.projectId,
          projectTitle: req.projectTitle,
          entityId: req.entityId,
          title: req.title,
          userRequest: req.userRequest,
          whyBlocked: req.whyBlocked,
        }),
        signal,
      });
      return data.escalation;
    },
    async copyText(text) {
      if (opts.writeClipboardText) {
        await opts.writeClipboardText(text);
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

  return {
    port,
    standardsEndpoint,
    hasStandardsFetch: Boolean(standardsEndpoint && doFetch),
    storeEnabled,
    cleanupAppearance() {
      if (enableSelfHostHmr) {
        writeDomAppearance(latestTheme, latestDensity, [], false);
      }
    },
  };
}
