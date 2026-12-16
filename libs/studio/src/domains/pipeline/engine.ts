// Pipeline domain engine — single responsibility: sync Layer provider status,
// Living Studio Playbook CRUD (/api/playbook), and Stage 2 re-choreography (/api/layers/rechoreograph).

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { LayerProviderStatus, PlaybookEntry } from './state.ts';

export type PipelineEngineDeps = {
  fetchPipeline?: typeof fetch;
  /** Set false when the outer host does not expose /api/layers/* or /api/playbook. */
  enabled?: boolean;
};

export const pipelineEngine: EngineCreator<DotworkState, DotworkEvent, PipelineEngineDeps> = (
  { dispatch },
  deps,
) => {
  const enabled = deps.enabled ?? true;
  const doFetch = deps.fetchPipeline ?? globalThis.fetch?.bind(globalThis);
  let loadedInitial = false;

  async function loadInitial() {
    if (!enabled || !doFetch || loadedInitial) return;
    loadedInitial = true;
    try {
      const [statusRes, pbRes] = await Promise.all([
        doFetch('/api/layers/status').catch(() => null),
        doFetch('/api/playbook').catch(() => null),
      ]);
      if (statusRes?.ok) {
        const data = (await statusRes.json()) as LayerProviderStatus & { ok?: boolean };
        if (data?.activeProvider) {
          dispatch({ type: 'pipeline/statusLoaded', status: data });
        }
      }
      if (pbRes?.ok) {
        const data = (await pbRes.json()) as { entries?: PlaybookEntry[] };
        if (Array.isArray(data?.entries)) {
          dispatch({ type: 'pipeline/playbookLoaded', entries: data.entries });
        }
      }
    } catch (err) {
      dispatch({
        type: 'pipeline/playbookFailed',
        said: err instanceof Error ? err.message : 'Unable to reach pipeline backend.',
      });
    }
  }

  return {
    handleEvent(event) {
      if (event.type === 'ui/appOpened') {
        void loadInitial();
        return;
      }

      if (event.type === 'ui/playbookLayerSaved' && doFetch) {
        void (async () => {
          try {
            const resp = await doFetch('/api/playbook', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({
                ...event.entry,
                projectTitle: event.projectTitle,
                layerId: event.layerId,
              }),
            });
            const data = (await resp.json()) as { ok?: boolean; entries?: PlaybookEntry[]; error?: string };
            if (!resp.ok || !data?.ok) {
              dispatch({ type: 'pipeline/playbookFailed', said: data?.error || 'Could not save to Playbook.' });
              return;
            }
            dispatch({ type: 'pipeline/playbookSaved', entries: data.entries ?? [] });
          } catch (err) {
            dispatch({
              type: 'pipeline/playbookFailed',
              said: err instanceof Error ? err.message : 'Failed to save Playbook entry.',
            });
          }
        })();
        return;
      }

      if (event.type === 'ui/layersRechoreographRequested' && doFetch) {
        dispatch({ type: 'pipeline/rechoreographStarted' });
        void (async () => {
          try {
            const resp = await doFetch('/api/layers/rechoreograph', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ cacheKey: event.cacheKey, label: event.label }),
            });
            const data = (await resp.json()) as { ok?: boolean; error?: string };
            if (!resp.ok || !data?.ok) {
              dispatch({
                type: 'pipeline/rechoreographFailed',
                said: data?.error || 'Could not re-direct layers.',
              });
              return;
            }
            dispatch({ type: 'pipeline/rechoreographFinished' });
          } catch (err) {
            dispatch({
              type: 'pipeline/rechoreographFailed',
              said: err instanceof Error ? err.message : 'Failed to re-direct layers.',
            });
          }
        })();
      }
    },
  };
};
