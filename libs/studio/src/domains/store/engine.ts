// Store domain engine — thin `.machine` bridge backed 100% by `studioShell.machine`'s
// `persistence` state machine (`unhydrated | hydrating | ready.{clean, dirty (after 220ms), flushing}`).
// Zero manual `persistTimer`, zero uncancelled timers on dispose.

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { createStudioShellContext } from '../../machines/contexts/studioShell.gen.ts';
import {
  studioShellIo,
  type StudioShellHostPort,
} from '../../machines/contexts/studioShell.io.ts';
import {
  studioShellPure,
  type WorkspaceKernel,
} from '../../machines/contexts/studioShell.pure.ts';

type NoteItem = DotworkState['notes']['items'][number];
type SourceItem = DotworkState['sources']['items'][number];
type EscalationItem = DotworkState['designer']['escalations'][number];

export type StoreEngineDeps = {
  fetchFn?: typeof fetch;
  apiBase?: string;
  /** Set false when the outer host (e.g. Tauri .dotproj) owns persistence instead of HTTP /api/*. */
  enabled?: boolean;
};

const storeWorkspaceKernel: WorkspaceKernel = {
  formatStandardsToml: () => '',
  minSidebarWidth: 220,
  maxSidebarWidth: 480,
  defaultAiStandards: {
    posture: 'crafted',
    readability: 'wcag-aa+apca',
    mediaScrims: true,
    focusErgonomics: true,
    opticalCraft: false,
    tokensAndRestraint: true,
    rtlAndStress: false,
  },
};

export const storeEngine: EngineCreator<DotworkState, DotworkEvent, StoreEngineDeps> = (
  { dispatch },
  deps,
) => {
  const enabled = deps.enabled ?? true;
  const http = deps.fetchFn ?? globalThis.fetch.bind(globalThis);
  const base = deps.apiBase ?? '';

  async function jsonFetch<T>(url: string, init?: RequestInit): Promise<T> {
    const res = await http(`${base}${url}`, init);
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

  const workspaceHost: StudioShellHostPort = {
    async fetchStandards() {
      return null;
    },
    async saveStandards() {
      return { ok: false, tomlSnippet: null, syncedToDisk: false };
    },
    async hydrateStore(signal) {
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
      await jsonFetch('/api/studio-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
        signal,
      });
    },
    async persistNotes(_callId, notes, signal) {
      await jsonFetch('/api/notes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ version: 1, notes }),
        signal,
      });
    },
    async saveDoodle(req, signal) {
      const res = await jsonFetch<{ sources?: SourceItem[] }>('/api/sources', {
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
      const saved = res.sources?.[0];
      if (!saved) throw new Error('Server returned no source record.');
      return saved;
    },
    async saveEscalation(req, signal) {
      const res = await jsonFetch<{ escalation?: EscalationItem }>('/api/escalations', {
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
      if (!res.escalation) throw new Error('Server returned no refinement record.');
      return res.escalation;
    },
    async copyText() {},
    syncAppearance() {
      return () => {};
    },
  };

  const ctx = createStudioShellContext({
    pure: studioShellPure,
    kernels: { workspaceKernel: storeWorkspaceKernel },
    io: studioShellIo,
    ports: { workspaceHost },
    onEvent(ev) {
      if (ev.type === 'hydrateStore.ok') {
        dispatch({
          type: 'store/hydrated',
          overridesByProject: { ...ev.overridesByProject },
          customProjects: [...ev.customProjects],
          renderBoardsByProject: { ...ev.renderBoardsByProject },
        });
        if (ev.notes) dispatch({ type: 'store/notesLoaded', items: [...ev.notes] });
        if (ev.sources) dispatch({ type: 'store/sourcesLoaded', items: [...ev.sources] });
        if (ev.escalations) {
          dispatch({ type: 'store/escalationsLoaded', items: [...ev.escalations] });
        }
      } else if (ev.type === 'hydrateStore.fail') {
        dispatch({
          type: 'store/hydrated',
          overridesByProject: {},
          customProjects: [],
          renderBoardsByProject: {},
        });
      } else if (ev.type === 'flushStudioState.fail') {
        dispatch({ type: 'store/callFailed', callId: 'persist-state', said: ev.said });
      } else if (ev.type === 'persistNotes.ok') {
        dispatch({ type: 'store/notesSaved', callId: ev.callId });
      } else if (ev.type === 'persistNotes.fail') {
        dispatch({ type: 'store/callFailed', callId: ev.callId, said: ev.said });
      } else if (ev.type === 'saveDoodle.ok') {
        dispatch({ type: 'store/sourceSaved', callId: ev.callId, source: ev.source });
      } else if (ev.type === 'saveDoodle.fail') {
        dispatch({ type: 'store/callFailed', callId: ev.callId, said: ev.said });
      } else if (ev.type === 'saveEscalation.ok') {
        dispatch({ type: 'store/escalationSaved', callId: ev.callId, escalation: ev.escalation });
      } else if (ev.type === 'saveEscalation.fail') {
        dispatch({ type: 'store/callFailed', callId: ev.callId, said: ev.said });
      }
    },
  });

  return {
    handleEvent(event, state, before) {
      if (!enabled) {
        if (event.type === 'ui/appOpened') {
          ctx.in.appOpened({
            storeEnabled: false,
            projectId: event.projectId ?? null,
            projects: event.projects,
            now: event.at,
          });
          dispatch({
            type: 'store/hydrated',
            overridesByProject: {},
            customProjects: [],
            renderBoardsByProject: {},
          });
        }
        return;
      }

      if (event.type === 'ui/appOpened') {
        ctx.in.appOpened({
          storeEnabled: true,
          projectId: event.projectId ?? null,
          projects: event.projects,
          now: event.at,
        });
        return;
      }

      if (
        state.store.hydrated &&
        (state.stage.overridesByProject !== before.stage.overridesByProject ||
          state.stage.renderBoardsByProject !== before.stage.renderBoardsByProject ||
          state.workspace.projects !== before.workspace.projects)
      ) {
        ctx.in.studioStateDirtied({
          overrides: state.stage.overridesByProject,
          customProjects: state.workspace.projects.filter((p) => p.isCustom),
          renderBoards: state.stage.renderBoardsByProject,
        });
      }

      if (
        event.type === 'ui/pinSubmitted' ||
        event.type === 'ui/messageSubmitted' ||
        event.type === 'designer/turnFinished'
      ) {
        ctx.in.notesPersistRequested({
          callId: event.id,
          notes: state.notes.items.filter((n) => !n.isSeed),
        });
        return;
      }

      if (event.type === 'ui/doodleSaved') {
        ctx.in.doodleSaveRequested({
          callId: event.id,
          projectId: event.projectId,
          title: event.title,
          dataUrl: event.dataUrl,
        });
        return;
      }

      if (event.type === 'ui/refinementFlagged') {
        ctx.in.escalationSaveRequested({
          callId: event.id,
          projectId: event.projectId,
          projectTitle: event.projectTitle,
          entityId: event.entityId,
          title: event.title,
          userRequest: event.userRequest,
          whyBlocked: event.whyBlocked,
        });
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
