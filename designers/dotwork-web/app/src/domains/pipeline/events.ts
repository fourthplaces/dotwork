import type { LayerProviderStatus, PipelineStage, PlaybookEntry } from './state.ts';

export type PipelineEvent =
  | { type: 'ui/pipelineStageSelected'; stage: PipelineStage }
  | {
      type: 'ui/layerRenderModeChanged';
      projectId: string;
      branchId: string;
      layerId: string;
      mode: 'plane' | 'particles';
    }
  | {
      type: 'ui/layerDepthAdjusted';
      projectId: string;
      layerId: string;
      depth: number;
    }
  | {
      type: 'ui/playbookLayerSaved';
      projectId: string;
      projectTitle: string;
      layerId: string;
      entry: Omit<PlaybookEntry, 'id' | 'createdAt'>;
    }
  | { type: 'ui/layersRechoreographRequested'; cacheKey: string; label: string }
  | { type: 'pipeline/statusLoaded'; status: LayerProviderStatus }
  | { type: 'pipeline/playbookLoaded'; entries: PlaybookEntry[] }
  | { type: 'pipeline/playbookSaved'; entries: PlaybookEntry[] }
  | { type: 'pipeline/playbookFailed'; said: string }
  | { type: 'pipeline/rechoreographStarted' }
  | { type: 'pipeline/rechoreographFinished' }
  | { type: 'pipeline/rechoreographFailed'; said: string };
