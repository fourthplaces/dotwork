// Scoped `.machine`-backed runtime for Desktop's ProjectContextDrawer.
// All loading/saving/mutation/HTML-preview lifecycles are launch-fenced in `projectDrawer.machine`
// (zero manual `disposed`, `compileGen`, or `busyChanged` flags).

import { invoke } from '@tauri-apps/api/core';
import type { StageHost } from '@dotwork/stage-protocol';
import type { HtmlCssOutput, HtmlPatch } from '@dotwork/html-host';
import { createMachineGroup, type MachineGroup } from '@dotwork/studio/machine-runtime';
import {
  createProjectDrawerContext,
  type ProjectDrawerContextHandle,
} from '../machines/contexts/projectDrawer.gen.ts';
import {
  projectDrawerIo,
  type ProjectDrawerHostPort,
} from '../machines/contexts/projectDrawer.io.ts';
import { projectDrawerPure } from '../machines/contexts/projectDrawer.pure.ts';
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

export function createProjectDrawerMachine(
  deps: ProjectDrawerEngineDeps,
): ProjectDrawerMachineHandle {
  const group = createMachineGroup();
  let ctxRef: ProjectDrawerContextHandle | null = null;
  let activeHtmlHost: StageHost | null = null;

  const saveDotprojIfNeeded = async (tab: OpenedTabInfo) => {
    if (tab.path.endsWith('.dotproj')) {
      await invoke('gallery_save', {
        sessionId: tab.sessionId,
        path: tab.path,
        previewPngBase64: null,
      });
    }
  };

  const drawerHost: ProjectDrawerHostPort = {
    async loadAll(signal) {
      const tab = deps.getTab();
      const [srcRes, pcRes, roomRes, histRes] = await Promise.all([
        fetch(`${tab.endpoint}/sources`, { signal }).then((r) => r.json()),
        fetch(`${tab.endpoint}/pc`, { signal }).then((r) => r.json()),
        fetch(`${tab.endpoint}/room/threads/main/messages`, { signal }).then((r) => r.json()),
        fetch(`${tab.endpoint}/history`, { signal }).then((r) => r.json()),
      ]);
      const roomMessages: ConversationMessage[] | null = roomRes.ok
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
                  : m.author?.name ?? (m.role === 'assistant' ? 'agent' : 'user'),
              text: m.text ?? '',
            }),
          )
        : null;
      return {
        sources: srcRes.ok ? srcRes.sources ?? [] : null,
        suggestions: srcRes.ok ? srcRes.styleSuggestions ?? null : null,
        pcEntries: pcRes.ok ? pcRes.entries ?? [] : null,
        pcFiles: pcRes.ok ? pcRes.files ?? {} : null,
        pcIndex: pcRes.ok ? pcRes.index ?? null : null,
        messages: roomMessages,
        history: histRes.ok
          ? {
              entries: Array.isArray(histRes.entries) ? histRes.entries : [],
              cursor: typeof histRes.cursor === 'number' ? histRes.cursor : 0,
              canUndo: Boolean(histRes.canUndo),
              canRedo: Boolean(histRes.canRedo),
            }
          : null,
      };
    },

    async savePc(activePcPath, draft, signal) {
      const tab = deps.getTab();
      const res = await fetch(`${tab.endpoint}/pc/${activePcPath}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ content: draft, author: 'designer' }),
        signal,
      }).then((r) => r.json());
      if (!res.ok) {
        const msg = res.error ?? 'Failed to save .pc file';
        deps.onError(msg);
        throw new Error(msg);
      }
      let patchesApplied = 0;
      if (activeHtmlHost && Array.isArray(res.htmlPatches)) {
        const patches = res.htmlPatches as HtmlPatch[];
        activeHtmlHost.send({ kind: 'applyPatches', patches });
        patchesApplied = patches.length;
      } else if (
        activeHtmlHost &&
        res.htmlPatchesByCanvas &&
        Array.isArray(res.htmlPatchesByCanvas[activePcPath])
      ) {
        const canvasPatches = res.htmlPatchesByCanvas[activePcPath] as HtmlPatch[];
        activeHtmlHost.send({ kind: 'applyPatches', patches: canvasPatches });
        patchesApplied = canvasPatches.length;
      } else if (activeHtmlHost && res.htmlOutput) {
        activeHtmlHost.send({
          kind: 'applyPayload',
          payload: res.htmlOutput as HtmlCssOutput,
        });
      }
      await saveDotprojIfNeeded(tab);
      if (res.hotReloaded) {
        deps.onPcHotReloaded();
        deps.onNotify(`Saved & hot-reloaded pc/${activePcPath}`);
      } else {
        deps.onNotify(`Saved pc/${activePcPath}`);
      }
      return {
        diagnostics: Array.isArray(res.diagnostics) ? res.diagnostics : [],
        patchesApplied,
      };
    },

    async runMutation(mutation, signal) {
      const tab = deps.getTab();
      const empty = {
        clearedNote: false,
        createdPath: null,
        createdContent: null,
        createdDiagnostics: null,
      };
      try {
        switch (mutation.kind) {
          case 'addMedia': {
            const res = await invoke<Record<string, unknown> | null>('pick_add_media_to_session', {
              sessionId: tab.sessionId,
              path: tab.path,
            });
            if (res && !signal.aborted) deps.onNotify('Added inspiration media to project');
            return empty;
          }
          case 'setRole': {
            await fetch(`${tab.endpoint}/sources/${encodeURIComponent(mutation.sourceId)}/role`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ role: mutation.role }),
              signal,
            });
            return empty;
          }
          case 'submitNote': {
            const res = await fetch(`${tab.endpoint}/room/threads/main/messages`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ text: mutation.text.trim() }),
              signal,
            }).then((r) => r.json());
            if (!res.ok) return empty;
            await saveDotprojIfNeeded(tab);
            return { ...empty, clearedNote: true };
          }
          case 'createCanvas': {
            const res = await fetch(`${tab.endpoint}/pc/canvas`, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ target: mutation.target, author: 'designer' }),
              signal,
            }).then((r) => r.json());
            if (!res.ok) {
              const msg = res.error ?? 'Failed to create canvas';
              deps.onError(msg);
              throw new Error(msg);
            }
            await saveDotprojIfNeeded(tab);
            let content = '';
            if (typeof res.path === 'string') {
              const readRes = await fetch(`${tab.endpoint}/pc/${res.path}`, { signal }).then((r) =>
                r.json(),
              );
              content = readRes.ok ? readRes.content : '';
            }
            deps.onNotify(`Created ${res.path} (${mutation.target})`);
            return {
              clearedNote: false,
              createdPath: typeof res.path === 'string' ? res.path : null,
              createdContent: content,
              createdDiagnostics: Array.isArray(res.diagnostics) ? res.diagnostics : [],
            };
          }
          case 'applyStyle': {
            const updated = await invoke<OpenedTabInfo>('project_apply_style_and_save', {
              sessionId: tab.sessionId,
              path: tab.path,
              styleId: mutation.styleId,
            });
            if (!signal.aborted) {
              deps.onStyleApplied(updated);
              deps.onNotify(`Synthesized ${mutation.styleId}`);
            }
            return empty;
          }
          case 'historyAction': {
            const url =
              mutation.action === 'undo'
                ? `${tab.endpoint}/history/undo`
                : mutation.action === 'redo'
                  ? `${tab.endpoint}/history/redo`
                  : `${tab.endpoint}/history/restore`;
            const res = await fetch(url, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body:
                mutation.action === 'restore'
                  ? JSON.stringify({ checkpointId: mutation.checkpointId })
                  : '{}',
              signal,
            }).then((r) => r.json());
            if (!res.ok) {
              const msg = res.error ?? 'Failed to restore history';
              deps.onError(msg);
              throw new Error(msg);
            }
            if (res.snapshot) deps.onHistoryRestored?.(res.snapshot);
            if (res.restored?.label) deps.onNotify(`Restored: ${res.restored.label}`);
            return empty;
          }
        }
      } catch (err) {
        if (!signal.aborted) {
          deps.onError(err instanceof Error ? err.message : String(err));
        }
        throw err;
      }
    },

    mountHtmlStage(pcPath, signal, callbacks) {
      const tab = deps.getTab();
      const container = deps.getHtmlContainer();
      const state = ctxRef?.views.state();
      const target = state ? selectActivePcTarget(state) : 'any';
      const registry = buildRegistryForSession({}, tab.sessionId);
      const plugin = target ? registry.get(target) : undefined;
      if (!container || plugin?.capabilities.surfaceKind !== 'dom' || !target) {
        return () => {};
      }
      const host = registry.createHost(target);
      if (!host) return () => {};
      activeHtmlHost = host;

      const unsub = host.subscribe((fact) => {
        if (signal.aborted) return;
        if (fact.kind === 'nodeRectsUpdated') {
          callbacks.onRectsUpdated(fact.rects);
        }
      });
      host.authoring?.attachSurfaceElement?.('pc-preview', container);

      void fetch(`${tab.endpoint}/pc-compile/${pcPath}`, { signal })
        .then((r) => r.json())
        .then((res) => {
          if (signal.aborted || !res.ok || !res.compiled?.payload) return;
          const payload = res.compiled.payload as HtmlCssOutput;
          const names = new Set<string>();
          for (const comp of payload.components ?? []) {
            for (const v of comp.variants ?? []) {
              const name = typeof v['name'] === 'string' ? (v['name'] as string) : null;
              if (name) names.add(name);
            }
          }
          callbacks.onCompiled(
            Array.from(names),
            Array.isArray(res.compiled.diagnostics) ? res.compiled.diagnostics : null,
          );
          host.send({ kind: 'applyPayload', payload });
        })
        .catch((err) => {
          if (!signal.aborted) {
            deps.onError(err instanceof Error ? err.message : String(err));
          }
        });

      return () => {
        unsub();
        host.dispose();
        if (activeHtmlHost === host) activeHtmlHost = null;
      };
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

  const dispatch = (event: ProjectDrawerEvent): void => {
    switch (event.type) {
      case 'ui/sectionSelected':
        context.in.sectionSelected({ section: event.section });
        return;
      case 'ui/pcFileSelected':
        context.in.pcFileSelected({ path: event.path });
        return;
      case 'ui/pcDraftEdited':
        context.in.pcDraftEdited({ draft: event.draft });
        return;
      case 'ui/noteEdited':
        context.in.noteEdited({ text: event.text });
        return;
      case 'ui/htmlVariantToggled':
        context.in.htmlVariantToggled({ name: event.name });
        activeHtmlHost?.send({
          kind: 'setVariants',
          variants: context.views.state().htmlVariants,
        });
        return;
      case 'ui/htmlSurfaceChanged':
        context.in.htmlSurfaceChanged({ mounted: event.mounted });
        return;
      case 'ui/refreshRequested':
        context.in.refreshRequested();
        return;
      case 'ui/pcSaveRequested':
        context.in.pcSaveRequested();
        return;
      case 'ui/addMediaRequested':
        context.in.mutationRequested({ mutation: { kind: 'addMedia' } });
        return;
      case 'ui/roleChangeRequested':
        context.in.mutationRequested({
          mutation: { kind: 'setRole', sourceId: event.sourceId, role: event.role },
        });
        return;
      case 'ui/noteSubmitted':
        context.in.mutationRequested({
          mutation: { kind: 'submitNote', text: context.views.state().noteText },
        });
        return;
      case 'ui/createCanvasRequested':
        context.in.mutationRequested({
          mutation: { kind: 'createCanvas', target: event.target },
        });
        return;
      case 'ui/applyStyleRequested':
        context.in.mutationRequested({
          mutation: { kind: 'applyStyle', styleId: event.styleId },
        });
        return;
      case 'ui/historyActionRequested':
        context.in.mutationRequested({
          mutation: {
            kind: 'historyAction',
            action: event.action,
            checkpointId: event.checkpointId ?? null,
          },
        });
        return;
      default:
        return;
    }
  };

  return {
    context,
    group,
    getState: () => context.views.state(),
    subscribe: (listener) => context.subscribeView('state', listener),
    dispatch,
    dispose: () => group.dispose(),
  };
}
