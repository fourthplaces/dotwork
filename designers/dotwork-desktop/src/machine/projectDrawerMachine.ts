// Scoped local state machine for Desktop's ProjectContextDrawer.
// Pure Immer recipe owns all drawer UI state; `projectDrawerEngine` owns all HTTP fetches,
// Tauri invokes, and the live Shadow DOM HTML StageHost lifecycle + disposal.

import { invoke } from '@tauri-apps/api/core';
import type { EngineCreator, Recipe } from '@fourthplaces/machine';
import type { NodeRect, StageHost } from '@dotwork/stage-protocol';
import type { HtmlCssOutput, HtmlPatch } from '@dotwork/html-host';
import { buildRegistryForSession } from './registry';
import type {
  ConversationMessage,
  HistoryCheckpointItem,
  OpenedTabInfo,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  SourceRole,
  StyleSuggestionSet,
} from '../ProjectMediaPanels.tsx';

export type ProjectDrawerSection = 'sources' | 'pc' | 'log';

export type ProjectDrawerState = {
  section: ProjectDrawerSection;
  sources: ProjectSourceItem[];
  suggestions: StyleSuggestionSet | null;
  pcEntries: PcEntrypoint[];
  pcFiles: Record<string, string>;
  pcIndex: PcIndexSummary | null;
  activePcPath: string;
  pcDraft: string;
  pcDirty: boolean;
  pcDiagnostics: PcDiagnostic[];
  messages: ConversationMessage[];
  historyEntries: HistoryCheckpointItem[];
  historyCursor: number;
  canUndo: boolean;
  canRedo: boolean;
  noteText: string;
  busy: boolean;
  htmlSurfaceMounted: boolean;
  htmlRects: Record<string, NodeRect>;
  htmlVariants: Record<string, boolean>;
  htmlVariantNames: string[];
  htmlPatchCount: number;
};

export const INITIAL_PROJECT_DRAWER_STATE: ProjectDrawerState = {
  section: 'sources',
  sources: [],
  suggestions: null,
  pcEntries: [],
  pcFiles: {},
  pcIndex: null,
  activePcPath: '',
  pcDraft: '',
  pcDirty: false,
  pcDiagnostics: [],
  messages: [],
  historyEntries: [],
  historyCursor: 0,
  canUndo: false,
  canRedo: false,
  noteText: '',
  busy: false,
  htmlSurfaceMounted: false,
  htmlRects: {},
  htmlVariants: {},
  htmlVariantNames: [],
  htmlPatchCount: 0,
};

export type ProjectDrawerEvent =
  // UI intents
  | { type: 'ui/sectionSelected'; section: ProjectDrawerSection }
  | { type: 'ui/pcFileSelected'; path: string }
  | { type: 'ui/pcDraftEdited'; draft: string }
  | { type: 'ui/noteEdited'; text: string }
  | { type: 'ui/htmlVariantToggled'; name: string }
  | { type: 'ui/htmlSurfaceChanged'; mounted: boolean }
  | { type: 'ui/refreshRequested' }
  | { type: 'ui/addMediaRequested' }
  | { type: 'ui/roleChangeRequested'; sourceId: string; role: SourceRole }
  | { type: 'ui/pcSaveRequested' }
  | { type: 'ui/noteSubmitted' }
  | { type: 'ui/createCanvasRequested'; target: string }
  | { type: 'ui/applyStyleRequested'; styleId: string }
  | { type: 'ui/historyActionRequested'; action: 'undo' | 'redo' | 'restore'; checkpointId?: string }
  // Engine facts
  | { type: 'drawer/busyChanged'; busy: boolean }
  | {
      type: 'drawer/loaded';
      sources?: ProjectSourceItem[];
      suggestions?: StyleSuggestionSet | null;
      pcEntries?: PcEntrypoint[];
      pcFiles?: Record<string, string>;
      pcIndex?: PcIndexSummary | null;
      messages?: ConversationMessage[];
      history?: {
        entries: HistoryCheckpointItem[];
        cursor: number;
        canUndo: boolean;
        canRedo: boolean;
      };
    }
  | { type: 'drawer/pcSaved'; diagnostics: PcDiagnostic[]; patchesApplied: number }
  | {
      type: 'drawer/pcCanvasCreated';
      path: string;
      content: string;
      diagnostics: PcDiagnostic[];
    }
  | { type: 'drawer/noteAppended' }
  | {
      type: 'drawer/htmlCompiled';
      variantNames: string[];
      diagnostics?: PcDiagnostic[];
    }
  | { type: 'drawer/htmlRectsUpdated'; rects: Record<string, NodeRect> };

export function selectActivePcTarget(state: ProjectDrawerState): string {
  return state.pcEntries.find((e) => e.path === state.activePcPath)?.target ?? 'any';
}

export const projectDrawerRecipe: Recipe<ProjectDrawerState, ProjectDrawerEvent> = (
  draft,
  event,
) => {
  switch (event.type) {
    case 'ui/sectionSelected':
      draft.section = event.section;
      return;
    case 'ui/pcFileSelected':
      draft.activePcPath = event.path;
      draft.pcDraft = draft.pcFiles[event.path] ?? '';
      draft.pcDirty = false;
      return;
    case 'ui/pcDraftEdited':
      draft.pcDraft = event.draft;
      draft.pcDirty = true;
      return;
    case 'ui/noteEdited':
      draft.noteText = event.text;
      return;
    case 'ui/htmlVariantToggled':
      draft.htmlVariants[event.name] = !draft.htmlVariants[event.name];
      return;
    case 'ui/htmlSurfaceChanged':
      draft.htmlSurfaceMounted = event.mounted;
      return;
    case 'drawer/busyChanged':
      draft.busy = event.busy;
      return;
    case 'drawer/loaded': {
      if (event.sources !== undefined) draft.sources = event.sources;
      if (event.suggestions !== undefined) draft.suggestions = event.suggestions;
      if (event.pcEntries !== undefined && event.pcFiles !== undefined) {
        draft.pcEntries = event.pcEntries;
        draft.pcFiles = event.pcFiles;
        draft.pcIndex = event.pcIndex ?? null;
        const keys = Object.keys(event.pcFiles);
        if (keys.length > 0 && (!draft.activePcPath || !(draft.activePcPath in event.pcFiles))) {
          const preferred = event.pcEntries.find((e) => e.active)?.path ?? keys[0];
          draft.activePcPath = preferred;
          draft.pcDraft = event.pcFiles[preferred] ?? '';
          draft.pcDirty = false;
        }
      }
      if (event.messages !== undefined) draft.messages = event.messages;
      if (event.history) {
        draft.historyEntries = event.history.entries;
        draft.historyCursor = event.history.cursor;
        draft.canUndo = event.history.canUndo;
        draft.canRedo = event.history.canRedo;
      }
      return;
    }
    case 'drawer/pcSaved':
      draft.pcDiagnostics = event.diagnostics;
      draft.htmlPatchCount += event.patchesApplied;
      draft.pcDirty = false;
      return;
    case 'drawer/pcCanvasCreated':
      draft.activePcPath = event.path;
      draft.pcDraft = event.content;
      draft.pcDirty = false;
      draft.pcDiagnostics = event.diagnostics;
      return;
    case 'drawer/noteAppended':
      draft.noteText = '';
      return;
    case 'drawer/htmlCompiled':
      draft.htmlVariantNames = event.variantNames;
      draft.htmlPatchCount = 0;
      if (event.diagnostics) draft.pcDiagnostics = event.diagnostics;
      return;
    case 'drawer/htmlRectsUpdated':
      draft.htmlRects = event.rects;
      return;
  }
};

export type ProjectDrawerEngineDeps = {
  getTab: () => OpenedTabInfo;
  getHtmlContainer: () => HTMLDivElement | null;
  onStyleApplied: (updated: OpenedTabInfo) => void;
  onHistoryRestored?: (snapshot: Record<string, unknown>) => void;
  onPcHotReloaded: () => void;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
};

export const projectDrawerEngine: EngineCreator<
  ProjectDrawerState,
  ProjectDrawerEvent,
  ProjectDrawerEngineDeps
> = ({ dispatch }, deps) => {
  let disposed = false;
  let htmlHost: StageHost | null = null;
  let htmlUnsub: (() => void) | null = null;
  let mountedKey: string | null = null;
  let compileGen = 0;

  const disposeHtmlHost = () => {
    compileGen += 1;
    htmlUnsub?.();
    htmlUnsub = null;
    htmlHost?.dispose();
    htmlHost = null;
    mountedKey = null;
  };

  const syncHtmlHost = (state: ProjectDrawerState) => {
    if (disposed) return;
    const tab = deps.getTab();
    const target = selectActivePcTarget(state);
    const container = state.htmlSurfaceMounted ? deps.getHtmlContainer() : null;
    const registry = buildRegistryForSession({}, tab.sessionId);
    const targetPlugin = target ? registry.get(target) : undefined;
    const shouldMount =
      state.section === 'pc' &&
      targetPlugin?.capabilities.surfaceKind === 'dom' &&
      Boolean(state.activePcPath) &&
      Boolean(container);
    const nextKey = shouldMount ? `${tab.endpoint}::${state.activePcPath}` : null;

    if (nextKey === mountedKey) return;
    disposeHtmlHost();
    if (!shouldMount || !container || !nextKey || !target) return;

    const host = registry.createHost(target);
    if (!host) return;
    htmlHost = host;
    mountedKey = nextKey;

    htmlUnsub = host.subscribe((fact) => {
      if (disposed) return;
      if (fact.kind === 'nodeRectsUpdated') {
        dispatch({ type: 'drawer/htmlRectsUpdated', rects: fact.rects });
      }
    });
    host.authoring?.attachSurfaceElement?.('pc-preview', container);

    const gen = ++compileGen;
    void fetch(`${tab.endpoint}/pc-compile/${state.activePcPath}`)
      .then((r) => r.json())
      .then((res) => {
        if (disposed || gen !== compileGen || !res.ok || !res.compiled?.payload) return;
        const payload = res.compiled.payload as HtmlCssOutput;
        const names = new Set<string>();
        for (const comp of payload.components ?? []) {
          for (const v of comp.variants ?? []) {
            const name = typeof v['name'] === 'string' ? (v['name'] as string) : null;
            if (name) names.add(name);
          }
        }
        dispatch({
          type: 'drawer/htmlCompiled',
          variantNames: Array.from(names),
          diagnostics: Array.isArray(res.compiled.diagnostics)
            ? res.compiled.diagnostics
            : undefined,
        });
        host.send({ kind: 'applyPayload', payload });
      })
      .catch((err) => {
        if (!disposed) {
          deps.onError(err instanceof Error ? err.message : String(err));
        }
      });
  };

  const loadAll = async () => {
    const tab = deps.getTab();
    try {
      const [srcRes, pcRes, roomRes, histRes] = await Promise.all([
        fetch(`${tab.endpoint}/sources`).then((r) => r.json()),
        fetch(`${tab.endpoint}/pc`).then((r) => r.json()),
        fetch(`${tab.endpoint}/room/threads/main/messages`).then((r) => r.json()),
        fetch(`${tab.endpoint}/history`).then((r) => r.json()),
      ]);
      if (disposed) return;
      const roomMessages: ConversationMessage[] | undefined = roomRes.ok
        ? (Array.isArray(roomRes.messages) ? roomRes.messages : []).map(
            (m: {
              id?: string;
              ts?: number | string;
              createdAt?: string;
              text?: string;
              author?: string | { name?: string; kind?: string };
              role?: string;
            }) => ({
              id: m.id,
              ts: typeof m.ts === 'string' ? m.ts : m.createdAt ?? String(m.ts ?? ''),
              role:
                m.role ??
                (typeof m.author === 'object' && m.author?.kind === 'agent' ? 'assistant' : 'user'),
              author:
                typeof m.author === 'string'
                  ? m.author
                  : (m.author?.name ?? (m.role === 'assistant' ? 'Agent' : 'Designer')),
              text: m.text ?? '',
            }),
          )
        : undefined;
      dispatch({
        type: 'drawer/loaded',
        sources: srcRes.ok ? (srcRes.sources ?? []) : undefined,
        suggestions: srcRes.ok ? (srcRes.styleSuggestions ?? null) : undefined,
        pcEntries: pcRes.ok ? (pcRes.entries ?? []) : undefined,
        pcFiles: pcRes.ok ? (pcRes.files ?? {}) : undefined,
        pcIndex: pcRes.ok ? (pcRes.index ?? null) : undefined,
        messages: roomMessages,
        history:
          histRes.ok && histRes.history
            ? {
                entries: histRes.history.entries ?? [],
                cursor: histRes.history.cursor ?? 0,
                canUndo: Boolean(histRes.history.canUndo),
                canRedo: Boolean(histRes.history.canRedo),
              }
            : undefined,
      });
    } catch (err) {
      if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
    }
  };

  const saveDotprojIfNeeded = async (tab: OpenedTabInfo) => {
    if (tab.path.endsWith('.dotproj')) {
      await invoke('gallery_save', {
        sessionId: tab.sessionId,
        path: tab.path,
        previewPngBase64: null,
      });
    }
  };

  // Load immediately on engine startup (zero mount useEffect needed in component).
  void loadAll();

  return {
    handleEvent(event, state) {
      if (disposed) return;
      switch (event.type) {
        case 'ui/sectionSelected':
        case 'ui/pcFileSelected':
        case 'ui/htmlSurfaceChanged':
        case 'drawer/loaded':
        case 'drawer/pcCanvasCreated':
          syncHtmlHost(state);
          return;

        case 'ui/htmlVariantToggled':
          htmlHost?.send({ kind: 'setVariants', variants: state.htmlVariants });
          return;

        case 'ui/refreshRequested':
          void loadAll();
          return;

        case 'ui/addMediaRequested': {
          const tab = deps.getTab();
          dispatch({ type: 'drawer/busyChanged', busy: true });
          void (async () => {
            try {
              const res = await invoke<Record<string, unknown> | null>(
                'pick_add_media_to_session',
                { sessionId: tab.sessionId, path: tab.path },
              );
              if (!disposed && res) {
                await loadAll();
                deps.onNotify('Added inspiration media to project');
              }
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            } finally {
              if (!disposed) dispatch({ type: 'drawer/busyChanged', busy: false });
            }
          })();
          return;
        }

        case 'ui/roleChangeRequested': {
          const tab = deps.getTab();
          void (async () => {
            try {
              await fetch(`${tab.endpoint}/sources/${encodeURIComponent(event.sourceId)}/role`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ role: event.role }),
              });
              if (!disposed) await loadAll();
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            }
          })();
          return;
        }

        case 'ui/pcSaveRequested': {
          const tab = deps.getTab();
          const activePcPath = state.activePcPath;
          if (!activePcPath) return;
          dispatch({ type: 'drawer/busyChanged', busy: true });
          void (async () => {
            try {
              const res = await fetch(`${tab.endpoint}/pc/${activePcPath}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ content: state.pcDraft, author: 'designer' }),
              }).then((r) => r.json());
              if (disposed) return;
              if (!res.ok) {
                deps.onError(res.error ?? 'Failed to save .pc file');
                return;
              }
              let patchesApplied = 0;
              if (htmlHost && Array.isArray(res.htmlPatches)) {
                const patches = res.htmlPatches as HtmlPatch[];
                htmlHost.send({ kind: 'applyPatches', patches });
                patchesApplied = patches.length;
              } else if (
                htmlHost &&
                res.htmlPatchesByCanvas &&
                Array.isArray(res.htmlPatchesByCanvas[activePcPath])
              ) {
                const canvasPatches = res.htmlPatchesByCanvas[activePcPath] as HtmlPatch[];
                htmlHost.send({ kind: 'applyPatches', patches: canvasPatches });
                patchesApplied = canvasPatches.length;
              } else if (htmlHost && res.htmlOutput) {
                htmlHost.send({
                  kind: 'applyPayload',
                  payload: res.htmlOutput as HtmlCssOutput,
                });
              }
              await saveDotprojIfNeeded(tab);
              if (disposed) return;
              dispatch({
                type: 'drawer/pcSaved',
                diagnostics: Array.isArray(res.diagnostics) ? res.diagnostics : [],
                patchesApplied,
              });
              await loadAll();
              if (disposed) return;
              if (res.hotReloaded) {
                deps.onPcHotReloaded();
                deps.onNotify(`Saved & hot-reloaded pc/${activePcPath}`);
              } else {
                deps.onNotify(`Saved pc/${activePcPath}`);
              }
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            } finally {
              if (!disposed) dispatch({ type: 'drawer/busyChanged', busy: false });
            }
          })();
          return;
        }

        case 'ui/noteSubmitted': {
          const tab = deps.getTab();
          const trimmed = state.noteText.trim();
          if (!trimmed) return;
          void (async () => {
            try {
              const res = await fetch(`${tab.endpoint}/room/threads/main/messages`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ text: trimmed }),
              }).then((r) => r.json());
              if (disposed || !res.ok) return;
              dispatch({ type: 'drawer/noteAppended' });
              await saveDotprojIfNeeded(tab);
              if (!disposed) await loadAll();
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            }
          })();
          return;
        }

        case 'ui/createCanvasRequested': {
          const tab = deps.getTab();
          dispatch({ type: 'drawer/busyChanged', busy: true });
          void (async () => {
            try {
              const res = await fetch(`${tab.endpoint}/pc/canvas`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ target: event.target, author: 'designer' }),
              }).then((r) => r.json());
              if (disposed) return;
              if (!res.ok) {
                deps.onError(res.error ?? 'Failed to create canvas');
                return;
              }
              await saveDotprojIfNeeded(tab);
              await loadAll();
              if (disposed) return;
              if (typeof res.path === 'string') {
                const readRes = await fetch(`${tab.endpoint}/pc/${res.path}`).then((r) =>
                  r.json(),
                );
                if (disposed) return;
                dispatch({
                  type: 'drawer/pcCanvasCreated',
                  path: res.path,
                  content: readRes.ok ? readRes.content : '',
                  diagnostics: Array.isArray(res.diagnostics) ? res.diagnostics : [],
                });
              }
              deps.onNotify(`Created ${res.path} (${event.target})`);
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            } finally {
              if (!disposed) dispatch({ type: 'drawer/busyChanged', busy: false });
            }
          })();
          return;
        }

        case 'ui/applyStyleRequested': {
          const tab = deps.getTab();
          dispatch({ type: 'drawer/busyChanged', busy: true });
          void (async () => {
            try {
              const updated = await invoke<OpenedTabInfo>('project_apply_style_and_save', {
                sessionId: tab.sessionId,
                path: tab.path,
                styleId: event.styleId,
              });
              if (disposed) return;
              deps.onStyleApplied(updated);
              await loadAll();
              if (!disposed) deps.onNotify(`Synthesized ${event.styleId}`);
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            } finally {
              if (!disposed) dispatch({ type: 'drawer/busyChanged', busy: false });
            }
          })();
          return;
        }

        case 'ui/historyActionRequested': {
          const tab = deps.getTab();
          dispatch({ type: 'drawer/busyChanged', busy: true });
          const url =
            event.action === 'undo'
              ? `${tab.endpoint}/history/undo`
              : event.action === 'redo'
                ? `${tab.endpoint}/history/redo`
                : `${tab.endpoint}/history/restore`;
          void (async () => {
            try {
              const res = await fetch(url, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body:
                  event.action === 'restore'
                    ? JSON.stringify({ checkpointId: event.checkpointId })
                    : '{}',
              }).then((r) => r.json());
              if (disposed) return;
              if (!res.ok) {
                deps.onError(res.error ?? 'Failed to restore history');
                return;
              }
              if (res.snapshot) deps.onHistoryRestored?.(res.snapshot);
              await loadAll();
              if (!disposed && res.restored?.label) {
                deps.onNotify(`Restored: ${res.restored.label}`);
              }
            } catch (err) {
              if (!disposed) deps.onError(err instanceof Error ? err.message : String(err));
            } finally {
              if (!disposed) dispatch({ type: 'drawer/busyChanged', busy: false });
            }
          })();
          return;
        }
      }
    },
    dispose() {
      disposed = true;
      disposeHtmlHost();
    },
  };
};
