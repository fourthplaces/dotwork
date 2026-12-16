// Pipeline domain engine — thin `.machine` bridge backed 100% by `pipeline.machine`
// (`leading` initial bootstrap, `latest` Playbook CRUD, `leading` Stage 2 re-choreography).
// Zero hand-rolled `loadedInitial` flags or raw un-fenced fetch chains.

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { LayerProviderStatus, PlaybookEntry } from './state.ts';
import { createPipelineContext } from '../../machines/contexts/pipeline.gen.ts';
import { pipelineIo, type PipelineHostPort } from '../../machines/contexts/pipeline.io.ts';
import { pipelinePure } from '../../machines/contexts/pipeline.pure.ts';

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
  const doFetch: typeof fetch | undefined = deps.fetchPipeline ?? globalThis.fetch?.bind(globalThis);

  const pipelineHost: PipelineHostPort = {
    async loadInitial(signal) {
      if (!doFetch) return { status: null, entries: null };
      const [statusRes, pbRes] = await Promise.all([
        doFetch('/api/layers/status', { signal }).catch(() => null),
        doFetch('/api/playbook', { signal }).catch(() => null),
      ]);
      let status: LayerProviderStatus | null = null;
      let entries: PlaybookEntry[] | null = null;
      if (statusRes?.ok) {
        const data = (await statusRes.json()) as LayerProviderStatus & { ok?: boolean };
        if (data?.activeProvider) status = data;
      }
      if (pbRes?.ok) {
        const data = (await pbRes.json()) as { entries?: PlaybookEntry[] };
        if (Array.isArray(data?.entries)) entries = data.entries;
      }
      return { status, entries };
    },
    async savePlaybook(req, signal) {
      if (!doFetch) throw new Error('Pipeline fetch unavailable.');
      const { id: _ignoredId, ...entryBody } = req.entry;
      const resp = await doFetch('/api/playbook', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          ...entryBody,
          projectTitle: req.projectTitle,
          layerId: req.layerId,
        }),
        signal,
      });
      const data = (await resp.json()) as {
        ok?: boolean;
        entries?: PlaybookEntry[];
        error?: string;
      };
      if (!resp.ok || !data?.ok) {
        throw new Error(data?.error || 'Could not save to Playbook.');
      }
      return data.entries ?? [];
    },
    async rechoreograph(req, signal) {
      if (!doFetch) throw new Error('Pipeline fetch unavailable.');
      const resp = await doFetch('/api/layers/rechoreograph', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ cacheKey: req.cacheKey, label: req.label }),
        signal,
      });
      const data = (await resp.json()) as { ok?: boolean; error?: string };
      if (!resp.ok || !data?.ok) {
        throw new Error(data?.error || 'Could not re-direct layers.');
      }
    },
  };

  const ctx = createPipelineContext({
    pure: pipelinePure,
    io: pipelineIo,
    ports: { pipelineHost },
    onEvent(ev) {
      if (ev.type === 'loadInitial.ok') {
        if (ev.status) {
          dispatch({ type: 'pipeline/statusLoaded', status: ev.status });
        }
        if (ev.entries) {
          dispatch({ type: 'pipeline/playbookLoaded', entries: [...ev.entries] });
        }
      } else if (ev.type === 'loadInitial.fail' || ev.type === 'savePlaybook.fail') {
        dispatch({ type: 'pipeline/playbookFailed', said: ev.said });
      } else if (ev.type === 'savePlaybook.ok') {
        dispatch({ type: 'pipeline/playbookSaved', entries: [...ev.entries] });
      } else if (ev.type === 'runRechoreograph.ok') {
        dispatch({ type: 'pipeline/rechoreographFinished' });
      } else if (ev.type === 'runRechoreograph.fail') {
        dispatch({ type: 'pipeline/rechoreographFailed', said: ev.said });
      }
    },
  });

  return {
    handleEvent(event) {
      if (event.type === 'ui/appOpened') {
        ctx.in.appOpened({ enabled: Boolean(enabled && doFetch) });
        return;
      }
      if (event.type === 'ui/playbookLayerSaved' && Boolean(doFetch)) {
        ctx.in.playbookLayerSaved({
          projectTitle: event.projectTitle,
          layerId: event.layerId,
          entry: { id: event.layerId, ...event.entry },
        });
        return;
      }
      if (event.type === 'ui/layersRechoreographRequested' && Boolean(doFetch)) {
        if (ctx.getSnapshot().rechoreograph.state === 'idle') {
          dispatch({ type: 'pipeline/rechoreographStarted' });
        }
        ctx.in.rechoreographRequested({
          cacheKey: event.cacheKey,
          label: event.label,
        });
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
