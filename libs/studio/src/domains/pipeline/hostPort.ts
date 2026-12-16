// Pipeline host port adapter for `pipeline.machine` (`reaches: [pipelineHost]`).
// Isolates standalone `/api/layers/*` & `/api/playbook` HTTP routes under `domains/` (Wall 17).

import type { PipelineHostPort } from '../../machines/contexts/pipeline.io.ts';
import type { LayerProviderStatus, PlaybookEntry } from './state.ts';

export type PipelineHostOptions = {
  fetchPipeline?: typeof fetch;
  /** Set false when the outer host does not expose /api/layers/* or /api/playbook. */
  enabled?: boolean;
};

export function createPipelineHostPort(opts: PipelineHostOptions): PipelineHostPort {
  const doFetch: typeof fetch | undefined =
    opts.fetchPipeline ?? (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : undefined);

  return {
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
}
