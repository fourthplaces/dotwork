// Scoped `.machine`-backed runtime for Desktop's ProjectContextDrawer.
// Pure state transitions live in `src/machines/contexts/projectDrawer.pure.ts`;
// `projectDrawerHostAdapter` owns all HTTP fetches, Tauri invokes, and the live Shadow DOM HTML StageHost lifecycle.

import { invoke } from '@tauri-apps/api/core';
import type { StageHost } from '@dotwork/stage-protocol';
import type { HtmlCssOutput, HtmlPatch } from '@dotwork/html-host';
import {
  createProjectDrawerContext,
  type ProjectDrawerContextHandle,
} from '../machines/contexts/projectDrawer.gen.ts';
import {
  projectDrawerIo,
  type ProjectDrawerHostPort,
} from '../machines/contexts/projectDrawer.io.ts';
import { projectDrawerPure } from '../machines/contexts/projectDrawer.pure.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import { buildRegistryForSession } from './registry';
import type { ConversationMessage, OpenedTabInfo } from '../ProjectMediaPanels.tsx';
import {
  INITIAL_PROJECT_DRAWER_STATE,
  selectActivePcTarget,
  type ProjectDrawerEvent,
  type ProjectDrawerSection,
  type ProjectDrawerState,
} from './projectDrawerTypes.ts';

export {
  INITIAL_PROJECT_DRAWER_STATE,
  selectActivePcTarget,
  type ProjectDrawerEvent,
  type ProjectDrawerSection,
  type ProjectDrawerState,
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

export interface ProjectDrawerMachineHandle {
  readonly context: ProjectDrawerContextHandle;
  readonly group: MachineGroup;
  readonly getState: () => ProjectDrawerState;
  readonly subscribe: (listener: () => void) => () => void;
  readonly dispatch: (event: ProjectDrawerEvent) => void;
  readonly dispose: () => void;
}

export function dispatchProjectDrawerEvent(
  ctx: ProjectDrawerContextHandle,
  event: ProjectDrawerEvent,
): void {
  switch (event.type) {
    case 'ui/sectionSelected':
      ctx.in.sectionSelected({ section: event.section });
      break;
    case 'ui/pcFileSelected':
      ctx.in.pcFileSelected({ path: event.path });
      break;
    case 'ui/pcDraftEdited':
      ctx.in.pcDraftEdited({ draft: event.draft });
      break;
    case 'ui/noteEdited':
      ctx.in.noteEdited({ text: event.text });
      break;
    case 'ui/htmlVariantToggled':
      ctx.in.htmlVariantToggled({ name: event.name });
      break;
    case 'ui/htmlSurfaceChanged':
      ctx.in.htmlSurfaceChanged({ mounted: event.mounted });
      break;
    case 'drawer/busyChanged':
      ctx.in.busyChanged({ busy: event.busy });
      break;
    case 'drawer/loaded':
      ctx.in.loaded({
        sources: event.sources ?? null,
        suggestions: event.suggestions ?? null,
        pcEntries: event.pcEntries ?? null,
        pcFiles: event.pcFiles ?? null,
        pcIndex: event.pcIndex ?? null,
        messages: event.messages ?? null,
        history: event.history ?? null,
      });
      break;
    case 'drawer/pcSaved':
      ctx.in.pcSaved({
        diagnostics: event.diagnostics,
        patchesApplied: event.patchesApplied,
      });
      break;
    case 'drawer/pcCanvasCreated':
      ctx.in.pcCanvasCreated({
        path: event.path,
        content: event.content,
        diagnostics: event.diagnostics,
      });
      break;
    case 'drawer/noteAppended':
      ctx.in.noteAppended();
      break;
    case 'drawer/htmlCompiled':
      ctx.in.htmlCompiled({
        variantNames: event.variantNames,
        diagnostics: event.diagnostics ?? null,
      });
      break;
    case 'drawer/htmlRectsUpdated':
      ctx.in.htmlRectsUpdated({ rects: event.rects });
      break;
    default:
      break;
  }
  ctx.in.command({ event });
}

function createProjectDrawerHostAdapter(
  { dispatch }: { dispatch: (event: ProjectDrawerEvent) => void },
  deps: ProjectDrawerEngineDeps,
): { handleEvent: (event: ProjectDrawerEvent, state: ProjectDrawerState) => void; dispose: () => void } {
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
}

export function createProjectDrawerMachine(
  deps: ProjectDrawerEngineDeps,
): ProjectDrawerMachineHandle {
  const group = createMachineGroup();
  let ctxRef: ProjectDrawerContextHandle | null = null;
  let adapter: ReturnType<typeof createProjectDrawerHostAdapter> | null = null;

  const drawerHost: ProjectDrawerHostPort = {
    mount(_emitFact) {
      const a = createProjectDrawerHostAdapter(
        {
          dispatch: (ev) => {
            if (ctxRef) dispatchProjectDrawerEvent(ctxRef, ev);
          },
        },
        deps,
      );
      adapter = a;
      return () => {
        a.dispose();
        if (adapter === a) adapter = null;
      };
    },
    handleEvent(event) {
      if (adapter && ctxRef) {
        adapter.handleEvent(event, ctxRef.views.state());
      }
    },
  };

  const context = createProjectDrawerContext({
    pure: projectDrawerPure,
    io: projectDrawerIo,
    ports: { drawerHost },
    group,
    enforceProperties: false,
  });
  ctxRef = context;

  return {
    context,
    group,
    getState: () => context.views.state(),
    subscribe: (listener) => context.subscribeView('state', listener),
    dispatch: (event) => dispatchProjectDrawerEvent(context, event),
    dispose: () => group.dispose(),
  };
}
