import { definePipelinePure, type PipelineSnapshot } from './pipeline.gen.ts';

export const pipelinePure = definePipelinePure({
  navigation: {
    ready: {
      stageSelected(_st, ev, data) {
        data.activeStage = ev.stage;
      },
      resetToCanvas(_st, _ev, data) {
        data.activeStage = 'canvas';
      },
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
      'after:15s'(_st, _ev, next) {
        return next.loaded();
      },
      'loadInitial.ok'(_st, ev, next, data) {
        if (ev.status) data.providerStatus = ev.status;
        if (ev.entries) data.initialEntries = [...ev.entries];
        data.lastError = null;
        return next.loaded();
      },
      'loadInitial.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.loaded();
      },
    },
    loaded: {
      appOpened(_st, _ev, next) {
        return next.stay();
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
    idle: {
      playbookLayerSaved(_st, ev, next, data) {
        data.pendingProjectTitle = ev.projectTitle;
        data.pendingLayerId = ev.layerId;
        data.pendingEntry = ev.entry;
        data.lastError = null;
        return next.saving({ layerId: ev.layerId });
      },
    },
    saving: {
      'after:15s'(_st, _ev, next, data) {
        data.lastError = 'Timed out saving Playbook entry.';
        return next.idle();
      },
      playbookLayerSaved(_st, ev, next, data) {
        data.pendingProjectTitle = ev.projectTitle;
        data.pendingLayerId = ev.layerId;
        data.pendingEntry = ev.entry;
        data.lastError = null;
        return next.saving({ layerId: ev.layerId });
      },
      'savePlaybook.ok'(_st, ev, next, data) {
        data.lastEntries = [...ev.entries];
        data.lastError = null;
        return next.idle();
      },
      'savePlaybook.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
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
    idle: {
      rechoreographRequested(_st, ev, next, data) {
        data.pendingCacheKey = ev.cacheKey;
        data.pendingLabel = ev.label;
        data.lastError = null;
        return next.running();
      },
    },
    running: {
      'after:60s'(_st, _ev, next, data) {
        data.lastError = 'Timed out re-directing layers.';
        return next.idle();
      },
      'runRechoreograph.ok'(_st, _ev, next, data) {
        data.completedCount += 1;
        data.lastError = null;
        return next.idle();
      },
      'runRechoreograph.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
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
