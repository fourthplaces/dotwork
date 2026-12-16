import type { PipelineStage, PlaybookEntry } from './state.ts';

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
  | { type: 'ui/layersRechoreographRequested'; cacheKey: string; label: string };
