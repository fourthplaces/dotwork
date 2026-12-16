// Scoped `.machine`-backed runtime for Desktop's ProjectContextDrawer.
// All loading/saving/mutation/HTML-preview lifecycles are launch-fenced in `projectDrawer.machine`.

import { invoke } from '@tauri-apps/api/core';
import type { RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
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
import type { ConversationMessage, OpenedTabInfo, PcEntrypoint } from '../ProjectMediaPanels.tsx';
import {
  selectActivePcTarget,
  type ProjectDrawerEvent,
  type ProjectDrawerSection,
  type ProjectDrawerState,
} from './projectDrawerTypes.ts';

export {
  selectActivePcTarget,
  type ProjectDrawerEvent,
  type ProjectDrawerSection,
  type ProjectDrawerState,
};

export type ProjectDrawerEngineDeps = {
  getTab: () => OpenedTabInfo;
  getCustomPlugins?: () => readonly RenderEnginePlugin[];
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
  readonly boot: () => void;
  readonly dispatch: (event: ProjectDrawerEvent) => void;
  readonly dispose: () => void;
}

async function fetchJsonChecked<T>(
  url: string,
  init: RequestInit | undefined,
  fallbackError: string,
): Promise<T> {
  const res = await fetch(url, init);
  let body: unknown = null;
  try {
    body = await res.json();
  } catch {
    if (!res.ok) throw new Error(`${fallbackError} (${res.status})`);
    throw new Error(`${fallbackError}: invalid JSON response`);
  }
  if (!res.ok) {
    const errMsg =
      typeof body === 'object' && body !== null && 'error' in body && typeof (body as { error?: unknown }).error === 'string'
        ? (body as { error: string }).error
        : `${fallbackError} (${res.status})`;
    throw new Error(errMsg);
  }
  return body as T;
}

function parseStageKey(stageKey: string): { pcPath: string; target: string } {
  const parts = stageKey.split('::');
  const target = parts.length >= 3 ? parts[parts.length - 2]! : 'any';
  const pcPath = parts.length >= 3 ? parts.slice(0, -2).join('::') : stageKey;
  return { pcPath, target };
}

export function createProjectDrawerMachine(
  deps: ProjectDrawerEngineDeps,
): ProjectDrawerMachineHandle {
  const group = createMachineGroup();
  let activeHtmlHost: StageHost | null = null; // @wall-allow: io-handle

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
    async loadAll(activePcPath, signal) {
      const tab = deps.getTab();
      const [srcRes, pcRes, roomRes, histRes] = await Promise.all([
        fetchJsonChecked<Record<string, unknown>>(
          `${tab.endpoint}/sources`,
          { signal },
          'Failed to load project sources',
        ),
        fetchJsonChecked<Record<string, unknown>>(
          `${tab.endpoint}/pc`,
          { signal },
          'Failed to load .pc files',
        ),
        fetchJsonChecked<Record<string, unknown>>(
          `${tab.endpoint}/room/threads/main/messages`,
          { signal },
          'Failed to load conversation messages',
        ),
        fetchJsonChecked<Record<string, unknown>>(
          `${tab.endpoint}/history`,
          { signal },
          'Failed to load history',
        ),
      ]);
      const roomMessages: ConversationMessage[] | null = roomRes.ok
        ? (Array.isArray(roomRes.messages) ? roomRes.messages : []).map(
            (m: {
              id?: string;
              atMs?: number;
              ts?: number | string;
              createdAt?: string;
              text?: string;
              author?: string | { name?: string; kind?: string };
              role?: string;
            }) => ({
              id: m.id ?? `${m.atMs ?? m.ts ?? ''}`,
              atMs: typeof m.atMs === 'number' ? m.atMs : typeof m.ts === 'number' ? m.ts : 0,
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
      const pcEntries = pcRes.ok
        ? ((Array.isArray(pcRes.entries) ? pcRes.entries : []) as PcEntrypoint[])
        : null;
      const pcFiles = pcRes.ok
        ? ((pcRes.files ?? {}) as Record<string, string>)
        : null;
      const resolvedPath =
        activePcPath && pcFiles && activePcPath in pcFiles
          ? activePcPath
          : pcFiles
            ? (Object.keys(pcFiles).find((k) => k.endsWith('main.pc')) ??
              Object.keys(pcFiles).find((k) => k.endsWith('.pc')) ??
              Object.keys(pcFiles)[0] ??
              '')
            : activePcPath;
      const activePcTarget =
        pcEntries && resolvedPath
          ? (pcEntries.find((e) => e.path === resolvedPath)?.target ?? 'any')
          : null;
      const customPlugins = deps.getCustomPlugins?.() ?? [];
      const pluginMap = customPlugins.length > 0 ? { [tab.sessionId]: customPlugins } : {};
      const registry = buildRegistryForSession(pluginMap, tab.sessionId);
      const activePcIsDom =
        activePcTarget !== null &&
        activePcTarget !== 'any' &&
        registry.get(activePcTarget)?.capabilities.surfaceKind === 'dom';
      return {
        sources: srcRes.ok ? ((srcRes.sources ?? []) as never[]) : null,
        suggestions: srcRes.ok ? ((srcRes.styleSuggestions ?? null) as never) : null,
        pcEntries,
        pcFiles,
        pcIndex: pcRes.ok ? ((pcRes.index ?? null) as never) : null,
        messages: roomMessages,
        history: histRes.ok
          ? {
              entries: Array.isArray(histRes.entries) ? histRes.entries : [],
              cursor: typeof histRes.cursor === 'number' ? histRes.cursor : 0,
              canUndo: Boolean(histRes.canUndo),
              canRedo: Boolean(histRes.canRedo),
            }
          : null,
        activePcTarget,
        activePcIsDom,
      };
    },

    async savePc(activePcPath, draft, signal) {
      const tab = deps.getTab();
      const targetHost = activeHtmlHost;
      const res = await fetchJsonChecked<Record<string, unknown>>(
        `${tab.endpoint}/pc/${activePcPath}`,
        {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ content: draft, author: 'designer' }),
          signal,
        },
        'Failed to save .pc file',
      );
      if (!res.ok) {
        throw new Error(typeof res.error === 'string' ? res.error : 'Failed to save .pc file');
      }
      let patchesApplied = 0;
      const hostStillCurrent = Boolean(targetHost && targetHost === activeHtmlHost && !signal.aborted);
      if (hostStillCurrent && targetHost && Array.isArray(res.htmlPatches)) {
        const patches = res.htmlPatches as HtmlPatch[];
        targetHost.send({ kind: 'applyPatches', patches });
        patchesApplied = patches.length;
      } else if (
        hostStillCurrent &&
        targetHost &&
        res.htmlPatchesByCanvas &&
        typeof res.htmlPatchesByCanvas === 'object' &&
        Array.isArray((res.htmlPatchesByCanvas as Record<string, unknown>)[activePcPath])
      ) {
        const canvasPatches = (res.htmlPatchesByCanvas as Record<string, HtmlPatch[]>)[
          activePcPath
        ]!;
        targetHost.send({ kind: 'applyPatches', patches: canvasPatches });
        patchesApplied = canvasPatches.length;
      } else if (hostStillCurrent && targetHost && res.htmlOutput) {
        targetHost.send({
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
          const res = await fetchJsonChecked<Record<string, unknown>>(
            `${tab.endpoint}/sources/${encodeURIComponent(mutation.sourceId)}/role`,
            {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ role: mutation.role }),
              signal,
            },
            'Failed to update source role',
          );
          if (res.ok === false) {
            throw new Error(
              typeof res.error === 'string' ? res.error : 'Failed to update source role',
            );
          }
          return empty;
        }
        case 'submitNote': {
          const res = await fetchJsonChecked<Record<string, unknown>>(
            `${tab.endpoint}/room/threads/main/messages`,
            {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ text: mutation.text.trim() }),
              signal,
            },
            'Failed to post note',
          );
          if (!res.ok) {
            throw new Error(typeof res.error === 'string' ? res.error : 'Failed to post note');
          }
          await saveDotprojIfNeeded(tab);
          return { ...empty, clearedNote: true };
        }
        case 'createCanvas': {
          const res = await fetchJsonChecked<Record<string, unknown>>(
            `${tab.endpoint}/pc/canvas`,
            {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ target: mutation.target, author: 'designer' }),
              signal,
            },
            'Failed to create canvas',
          );
          if (!res.ok) {
            throw new Error(typeof res.error === 'string' ? res.error : 'Failed to create canvas');
          }
          await saveDotprojIfNeeded(tab);
          let content = '';
          if (typeof res.path === 'string') {
            const readRes = await fetchJsonChecked<Record<string, unknown>>(
              `${tab.endpoint}/pc/${res.path}`,
              { signal },
              'Failed to read created canvas',
            );
            content = readRes.ok && typeof readRes.content === 'string' ? readRes.content : '';
          }
          deps.onNotify(`Created ${String(res.path ?? '')} (${mutation.target})`);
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
          const res = await fetchJsonChecked<Record<string, unknown>>(
            url,
            {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body:
                mutation.action === 'restore'
                  ? JSON.stringify({ checkpointId: mutation.checkpointId })
                  : '{}',
              signal,
            },
            'Failed to restore history',
          );
          if (!res.ok) {
            throw new Error(
              typeof res.error === 'string' ? res.error : 'Failed to restore history',
            );
          }
          if (res.snapshot && typeof res.snapshot === 'object') {
            deps.onHistoryRestored?.(res.snapshot as Record<string, unknown>);
          }
          const restored = res.restored as { label?: string } | undefined;
          if (restored?.label) deps.onNotify(`Restored: ${restored.label}`);
          return empty;
        }
      }
    },

    syncHtmlVariants(variants) {
      activeHtmlHost?.send({
        kind: 'setVariants',
        variants: { ...variants },
      });
    },

    mountHtmlStage(stageKey, signal, callbacks) {
      const tab = deps.getTab();
      const container = deps.getHtmlContainer();
      const { pcPath, target } = parseStageKey(stageKey);
      const customPlugins = deps.getCustomPlugins?.() ?? [];
      const pluginMap = customPlugins.length > 0 ? { [tab.sessionId]: customPlugins } : {};
      const registry = buildRegistryForSession(pluginMap, tab.sessionId);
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

      void fetchJsonChecked<Record<string, unknown>>(
        `${tab.endpoint}/pc-compile/${pcPath}`,
        { signal },
        'Failed to compile .pc preview',
      )
        .then((res) => {
          const compiled = res.compiled as
            | { payload?: HtmlCssOutput; diagnostics?: unknown[] }
            | undefined;
          if (signal.aborted || !res.ok || !compiled?.payload) return;
          const payload = compiled.payload;
          const names = new Set<string>();
          for (const comp of payload.components ?? []) {
            for (const v of comp.variants ?? []) {
              const name = typeof v['name'] === 'string' ? (v['name'] as string) : null;
              if (name) names.add(name);
            }
          }
          callbacks.onCompiled(
            Array.from(names),
            Array.isArray(compiled.diagnostics) ? (compiled.diagnostics as never[]) : null,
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
    enforceProperties:
      typeof process === 'undefined' || process.env?.NODE_ENV !== 'production',
    onEvent(ev) {
      if (
        ev.type === 'loadAll.fail' ||
        ev.type === 'savePc.fail' ||
        ev.type === 'runMutation.fail'
      ) {
        deps.onError(ev.msg);
      }
    },
  });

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
    }
  };

  return {
    context,
    group,
    getState: () => context.views.state(),
    subscribe: (listener) => context.subscribeView('state', listener),
    boot: () => context.in.booted(),
    dispatch,
    dispose: () => group.dispose(),
  };
}
