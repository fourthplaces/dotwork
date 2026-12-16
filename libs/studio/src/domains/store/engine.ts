// Store domain engine — single responsibility: persist & hydrate Studio data over /api/*.
// Dispatches ONLY store/* facts. Every refusal dispatches store/callFailed (Unplug Rule 5).

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

type NoteItem = DotworkState['notes']['items'][number];
type SourceItem = DotworkState['sources']['items'][number];
type EscalationItem = DotworkState['designer']['escalations'][number];

export type StoreEngineDeps = {
  fetchFn?: typeof fetch;
  apiBase?: string;
  /** Set false when the outer host (e.g. Tauri .dotproj) owns persistence instead of HTTP /api/*. */
  enabled?: boolean;
};

export const storeEngine: EngineCreator<DotworkState, DotworkEvent, StoreEngineDeps> = (
  { dispatch },
  deps,
) => {
  const enabled = deps.enabled ?? true;
  const http = deps.fetchFn ?? globalThis.fetch.bind(globalThis);
  const base = deps.apiBase ?? '';
  let persistTimer: ReturnType<typeof setTimeout> | null = null;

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

  async function hydrateAll() {
    const [studioRes, notesRes, sourcesRes, escRes] = await Promise.allSettled([
      jsonFetch<{
        overrides?: DotworkState['stage']['overridesByProject'];
        customProjects?: DotworkState['workspace']['projects'];
        renderBoards?: DotworkState['stage']['renderBoardsByProject'];
      }>('/api/studio-state'),
      jsonFetch<{ notes?: NoteItem[] }>('/api/notes'),
      jsonFetch<{ sources?: SourceItem[] }>('/api/sources'),
      jsonFetch<{ escalations?: EscalationItem[] }>('/api/escalations'),
    ]);

    if (studioRes.status === 'fulfilled') {
      dispatch({
        type: 'store/hydrated',
        overridesByProject: studioRes.value.overrides ?? {},
        customProjects: studioRes.value.customProjects ?? [],
        renderBoardsByProject: studioRes.value.renderBoards ?? {},
      });
    } else {
      dispatch({
        type: 'store/hydrated',
        overridesByProject: {},
        customProjects: [],
        renderBoardsByProject: {},
      });
    }

    if (notesRes.status === 'fulfilled') {
      dispatch({ type: 'store/notesLoaded', items: notesRes.value.notes ?? [] });
    }
    if (sourcesRes.status === 'fulfilled') {
      dispatch({ type: 'store/sourcesLoaded', items: sourcesRes.value.sources ?? [] });
    }
    if (escRes.status === 'fulfilled') {
      dispatch({ type: 'store/escalationsLoaded', items: escRes.value.escalations ?? [] });
    }
  }

  function schedulePersistState(state: DotworkState) {
    if (!state.store.hydrated) return;
    if (persistTimer) clearTimeout(persistTimer);
    persistTimer = setTimeout(() => {
      persistTimer = null;
      const customProjects = state.workspace.projects.filter((p) => p.isCustom);
      void jsonFetch('/api/studio-state', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          overrides: state.stage.overridesByProject,
          customProjects,
          renderBoards: state.stage.renderBoardsByProject,
        }),
      }).catch((err) => {
        dispatch({
          type: 'store/callFailed',
          callId: 'persist-state',
          said: err instanceof Error ? err.message : 'Could not save studio state.',
        });
      });
    }, 220);
  }

  function persistNotes(callId: string, notes: NoteItem[]) {
    void jsonFetch('/api/notes', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ version: 1, notes }),
    })
      .then(() => {
        dispatch({ type: 'store/notesSaved', callId });
      })
      .catch((err) => {
        dispatch({
          type: 'store/callFailed',
          callId,
          said: err instanceof Error ? err.message : 'Could not save notes.',
        });
      });
  }

  return {
    handleEvent(event, state, before) {
      if (!enabled) {
        if (event.type === 'ui/appOpened') {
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
        void hydrateAll();
        return;
      }

      if (
        state.store.hydrated &&
        (state.stage.overridesByProject !== before.stage.overridesByProject ||
          state.stage.renderBoardsByProject !== before.stage.renderBoardsByProject ||
          state.workspace.projects !== before.workspace.projects)
      ) {
        schedulePersistState(state);
      }

      // Persist user notes/pins/replies (never persist transient catalog seed previews)
      if (
        event.type === 'ui/pinSubmitted' ||
        event.type === 'ui/messageSubmitted' ||
        event.type === 'designer/turnFinished'
      ) {
        persistNotes(
          event.id,
          state.notes.items.filter((n) => !n.isSeed),
        );
        return;
      }

      if (event.type === 'ui/doodleSaved') {
        void jsonFetch<{ sources?: SourceItem[] }>('/api/sources', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            projectId: event.projectId,
            name: event.title,
            kind: 'doodle',
            dataUrl: event.dataUrl,
          }),
        })
          .then((res) => {
            const saved = res.sources?.[0];
            if (!saved) throw new Error('Server returned no source record.');
            dispatch({ type: 'store/sourceSaved', callId: event.id, source: saved });
          })
          .catch((err) => {
            dispatch({
              type: 'store/callFailed',
              callId: event.id,
              said: err instanceof Error ? err.message : 'Could not save doodle source.',
            });
          });
        return;
      }

      if (event.type === 'ui/refinementFlagged') {
        void jsonFetch<{ escalation?: EscalationItem }>('/api/escalations', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            projectId: event.projectId,
            projectTitle: event.projectTitle,
            entityId: event.entityId,
            title: event.title,
            userRequest: event.userRequest,
            whyBlocked: event.whyBlocked,
          }),
        })
          .then((res) => {
            if (!res.escalation) throw new Error('Server returned no refinement record.');
            dispatch({
              type: 'store/escalationSaved',
              callId: event.id,
              escalation: res.escalation,
            });
          })
          .catch((err) => {
            dispatch({
              type: 'store/callFailed',
              callId: event.id,
              said: err instanceof Error ? err.message : 'Could not save refinement.',
            });
          });
        return;
      }
    },
    dispose() {
      if (persistTimer) clearTimeout(persistTimer);
    },
  };
};
