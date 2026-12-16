import { definePipelinePure, type PipelineSnapshot } from './pipeline.gen.ts';

export const pipelinePure = definePipelinePure({
  navigation: {
    ready: {
      layerRenderModeChanged(_st, ev, data) {
        const key = `${ev.projectId}::${ev.branchId}`;
        const prev = data.layerModesByKey[key] ?? {};
        data.layerModesByKey = {
          ...data.layerModesByKey,
          [key]: {
            ...prev,
            [ev.layerId]: ev.mode,
          },
        };
      },
    },
    properties: {
      'resetToCanvas restores activeStage to canvas'(_before, after: PipelineSnapshot, ev) {
        if (ev.type !== 'resetToCanvas') return true;
        return after.navigationData.activeStage === 'canvas';
      },
    },
  },
  bootstrap: {
    idle: {
      appOpened(_st, ev, next) {
        return ev.enabled ? next.loading() : next.loaded();
      },
    },
    loading: {
      'loadInitial.ok'(_st, ev, next, data) {
        if (ev.status) data.providerStatus = ev.status;
        if (ev.entries) data.initialEntries = [...ev.entries];
        data.lastError = null;
        return next.loaded();
      },
    },
    properties: {
      'bootstrap never reverts from loaded back to loading'(
        before: PipelineSnapshot,
        after: PipelineSnapshot,
      ) {
        if (before.bootstrap.state === 'loaded') {
          return after.bootstrap.state === 'loaded';
        }
        return true;
      },
    },
  },
  playbookSave: {
    saving: {
      'savePlaybook.ok'(_st, ev, next, data) {
        data.lastEntries = [...ev.entries];
        data.lastError = null;
        return next.idle();
      },
    },
    properties: {
      'saving always tracks a layerId and clears on completion'(
        _before,
        after: PipelineSnapshot,
        ev,
      ) {
        if (ev.type === 'savePlaybook.ok' || ev.type === 'savePlaybook.fail') {
          return after.playbookSave.state === 'idle';
        }
        if (after.playbookSave.state === 'saving') {
          return typeof after.playbookSave.layerId === 'string';
        }
        return true;
      },
    },
  },
  rechoreograph: {
    running: {
      'runRechoreograph.ok'(_st, _ev, next, data) {
        data.completedCount += 1;
        data.lastError = null;
        return next.idle();
      },
    },
    properties: {
      'completedCount only increments on runRechoreograph.ok'(
        before: PipelineSnapshot,
        after: PipelineSnapshot,
        ev,
      ) {
        if (ev.type === 'runRechoreograph.ok') {
          return after.rechoreographData.completedCount === before.rechoreographData.completedCount + 1;
        }
        return after.rechoreographData.completedCount === before.rechoreographData.completedCount;
      },
    },
  },
  views: {
    ui(reads) {
      return {
        activeStage: reads.navigation.data.activeStage,
        providerStatus: reads.bootstrap.data.providerStatus,
        playbookEntries: reads.playbookSave.data.lastEntries ?? reads.bootstrap.data.initialEntries,
        layerModesByKey: reads.navigation.data.layerModesByKey,
        reloadNonce: reads.rechoreograph.data.completedCount,
        savingLayerId:
          reads.playbookSave.state.state === 'saving' ? reads.playbookSave.state.layerId : null,
        rechoreographing: reads.rechoreograph.state.state === 'running',
      };
    },
  },
});
