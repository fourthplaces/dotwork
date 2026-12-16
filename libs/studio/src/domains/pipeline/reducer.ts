import type { Recipe } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export const pipelineReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  switch (event.type) {
    case 'ui/pipelineStageSelected':
      draft.pipeline.activeStage = event.stage;
      return;

    case 'ui/projectOpened':
    case 'ui/homePressed':
      draft.pipeline.activeStage = 'canvas';
      return;

    case 'ui/layerRenderModeChanged': {
      const key = `${event.projectId}::${event.branchId}`;
      if (!draft.pipeline.layerModesByKey[key]) {
        draft.pipeline.layerModesByKey[key] = {};
      }
      draft.pipeline.layerModesByKey[key][event.layerId] = event.mode;
      return;
    }

    case 'ui/playbookLayerSaved':
      draft.pipeline.savingLayerId = event.layerId;
      return;

    case 'pipeline/statusLoaded':
      draft.pipeline.providerStatus = event.status;
      return;

    case 'pipeline/playbookLoaded':
      draft.pipeline.playbookEntries = event.entries;
      return;

    case 'pipeline/playbookSaved':
      draft.pipeline.savingLayerId = null;
      draft.pipeline.playbookEntries = event.entries;
      return;

    case 'pipeline/playbookFailed':
      draft.pipeline.savingLayerId = null;
      return;

    case 'pipeline/rechoreographStarted':
      draft.pipeline.rechoreographing = true;
      return;

    case 'pipeline/rechoreographFinished':
      draft.pipeline.rechoreographing = false;
      draft.pipeline.reloadNonce += 1;
      return;

    case 'pipeline/rechoreographFailed':
      draft.pipeline.rechoreographing = false;
      return;
  }
};
