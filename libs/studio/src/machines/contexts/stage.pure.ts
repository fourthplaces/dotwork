import { defineStagePure, type StageSnapshot } from './stage.gen.ts';

export const stagePure = defineStagePure({
  capabilities: {
    unknown: {
      booted(_st, _ev, next) {
        return next.checking();
      },
    },
    checking: {
      'after:10s'(_st, _ev, next, data) {
        data.coreMLAvailable = false;
        return next.ready();
      },
      'checkCapabilities.ok'(_st, ev, next, data) {
        data.coreMLAvailable = ev.coreMLAvailable;
        return next.ready();
      },
      'checkCapabilities.fail'(_st, _ev, next, data) {
        data.coreMLAvailable = false;
        return next.ready();
      },
    },
    ready: {
      booted(_st, _ev, next) {
        return next.stay();
      },
    },
    properties: {
      'capabilities never regresses from ready to unknown'(
        before: StageSnapshot,
        after: StageSnapshot,
      ) {
        if (before.capabilities.state === 'ready') {
          return after.capabilities.state === 'ready';
        }
        return true;
      },
    },
  },
  cutout: {
    idle: {
      cutoutRequested(_st, ev, next, data) {
        data.pendingDataUrl = ev.dataUrl;
        return next.running();
      },
    },
    running: {
      'after:60s'(_st, _ev, next, data) {
        data.lastOk = false;
        data.lastText = 'Vision cutout timed out.';
        return next.idle();
      },
      cutoutRequested(_st, ev, next, data) {
        data.pendingDataUrl = ev.dataUrl;
        return next.running();
      },
      'runCutout.ok'(_st, ev, next, data) {
        data.lastOk = true;
        data.lastText = ev.text;
        return next.idle();
      },
      'runCutout.fail'(_st, ev, next, data) {
        data.lastOk = false;
        data.lastText = ev.text;
        return next.idle();
      },
    },
    properties: {
      'cutout settlement always returns cutout to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runCutout.ok' || ev.type === 'runCutout.fail') {
          return after.cutout.state === 'idle';
        }
        if (ev.type === 'cutoutRequested') {
          return after.cutout.state === 'running';
        }
        return true;
      },
    },
  },
  exportJob: {
    idle: {
      exportRequested(_st, ev, next, data) {
        data.pendingBundleJson = ev.bundleJson;
        data.pendingFilename = ev.filename;
        data.pendingDestination = ev.destination;
        return next.running();
      },
    },
    running: {
      'after:60s'(_st, _ev, next, data) {
        data.lastOk = false;
        data.lastText = 'Bundle export timed out.';
        return next.idle();
      },
      exportRequested(_st, ev, next, data) {
        data.pendingBundleJson = ev.bundleJson;
        data.pendingFilename = ev.filename;
        data.pendingDestination = ev.destination;
        return next.running();
      },
      'runExport.ok'(_st, ev, next, data) {
        data.lastOk = true;
        data.lastText = ev.text;
        return next.idle();
      },
      'runExport.fail'(_st, ev, next, data) {
        data.lastOk = false;
        data.lastText = ev.text;
        return next.idle();
      },
    },
    properties: {
      'exportJob settlement always returns exportJob to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runExport.ok' || ev.type === 'runExport.fail') {
          return after.exportJob.state === 'idle';
        }
        if (ev.type === 'exportRequested') {
          return after.exportJob.state === 'running';
        }
        return true;
      },
    },
  },
  sessionHistory: {
    idle: {
      sessionUndoRequested(_st, _ev, next, data) {
        data.opKind = 'undo';
        data.lastError = null;
        return next.busy();
      },
      sessionRedoRequested(_st, _ev, next, data) {
        data.opKind = 'redo';
        data.lastError = null;
        return next.busy();
      },
      sessionHistoryRestoreRequested(_st, ev, next, data) {
        data.opKind = 'restore';
        data.targetCursor = ev.cursor;
        data.lastError = null;
        return next.busy();
      },
    },
    busy: {
      'after:30s'(_st, _ev, next, data) {
        data.lastError = 'History operation timed out.';
        return next.idle();
      },
      sessionUndoRequested(_st, _ev, next, data) {
        data.opKind = 'undo';
        data.lastError = null;
        return next.busy();
      },
      sessionRedoRequested(_st, _ev, next, data) {
        data.opKind = 'redo';
        data.lastError = null;
        return next.busy();
      },
      sessionHistoryRestoreRequested(_st, ev, next, data) {
        data.opKind = 'restore';
        data.targetCursor = ev.cursor;
        data.lastError = null;
        return next.busy();
      },
      'runHistoryOp.ok'(_st, _ev, next, data) {
        data.lastError = null;
        return next.idle();
      },
      'runHistoryOp.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.idle();
      },
    },
    properties: {
      'sessionHistory settlement always returns to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'runHistoryOp.ok' || ev.type === 'runHistoryOp.fail') {
          return after.sessionHistory.state === 'idle';
        }
        if (
          ev.type === 'sessionUndoRequested' ||
          ev.type === 'sessionRedoRequested' ||
          ev.type === 'sessionHistoryRestoreRequested'
        ) {
          return after.sessionHistory.state === 'busy';
        }
        return true;
      },
    },
  },
  snapshotBoot: {
    idle: {
      booted(_st, ev, next) {
        return ev.hasSessionClient ? next.loading() : next.done();
      },
    },
    loading: {
      'after:15s'(_st, _ev, next) {
        return next.done();
      },
      'loadInitialSnapshot.ok'(_st, ev, next, data) {
        data.snapshot = ev.snapshot;
        data.lastError = null;
        return next.done();
      },
      'loadInitialSnapshot.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.done();
      },
    },
    done: {
      booted(_st, _ev, next) {
        return next.stay();
      },
    },
    properties: {
      'snapshotBoot never reverts from done back to loading'(
        before: StageSnapshot,
        after: StageSnapshot,
      ) {
        if (before.snapshotBoot.state === 'done') {
          return after.snapshotBoot.state === 'done';
        }
        return true;
      },
    },
  },
  pcInterfaceSync: {
    idle: {
      booted(_st, ev, next, data) {
        if (!ev.hasSessionClient) return next.stay();
        data.hasFetched = true;
        data.lastEntry = ev.initialEntry;
        data.lastRev = ev.initialRev;
        return next.fetching({ entry: ev.initialEntry, rev: ev.initialRev });
      },
      pcInterfaceRequested(_st, ev, next, data) {
        const sameEntry = data.hasFetched && ev.entry === data.lastEntry;
        const sameRev = ev.rev === 0 || ev.rev === data.lastRev;
        if (sameEntry && sameRev) return next.stay();
        data.hasFetched = true;
        data.lastEntry = ev.entry;
        data.lastRev = ev.rev;
        return next.fetching({ entry: ev.entry, rev: ev.rev });
      },
    },
    fetching: {
      'after:15s'(_st, _ev, next, data) {
        data.lastError = 'Timed out fetching Paperclip interface.';
        return next.idle();
      },
      pcInterfaceRequested(_st, ev, next, data) {
        const sameEntry = data.hasFetched && ev.entry === data.lastEntry;
        const sameRev = ev.rev === 0 || ev.rev === data.lastRev;
        if (sameEntry && sameRev) return next.stay();
        data.hasFetched = true;
        data.lastEntry = ev.entry;
        data.lastRev = ev.rev;
        return next.fetching({ entry: ev.entry, rev: ev.rev });
      },
      'fetchPcInterface.ok'(_st, ev, next, data) {
        if (ev.pcInterface !== null) {
          data.pcInterface = ev.pcInterface;
        }
        data.lastError = null;
        return next.idle();
      },
      'fetchPcInterface.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.idle();
      },
    },
    properties: {
      'fetchPcInterface completion always returns pcInterfaceSync to idle'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type === 'fetchPcInterface.ok' || ev.type === 'fetchPcInterface.fail') {
          return after.pcInterfaceSync.state === 'idle';
        }
        return true;
      },
    },
  },
  pcInspectSync: {
    idle: {
      pcInspectRequested(_st, ev, next, data) {
        if (!ev.evalKey || ev.evalKey === data.lastEvalKey) return next.stay();
        data.lastEvalKey = ev.evalKey;
        data.pendingEntry = ev.entry;
        data.pendingVirtId = ev.virtId;
        data.pendingVariants = [...ev.activeVariants];
        data.pendingEnvironment = ev.environment;
        return next.inspecting({ evalKey: ev.evalKey });
      },
      pcInspectCleared(_st, _ev, data) {
        data.lastEvalKey = '';
        data.pcInspectedNode = null;
      },
    },
    inspecting: {
      'after:15s'(_st, _ev, next, data) {
        data.pcInspectedNode = null;
        return next.idle();
      },
      pcInspectRequested(_st, ev, next, data) {
        if (!ev.evalKey || ev.evalKey === data.lastEvalKey) return next.stay();
        data.lastEvalKey = ev.evalKey;
        data.pendingEntry = ev.entry;
        data.pendingVirtId = ev.virtId;
        data.pendingVariants = [...ev.activeVariants];
        data.pendingEnvironment = ev.environment;
        return next.inspecting({ evalKey: ev.evalKey });
      },
      pcInspectCleared(_st, _ev, next, data) {
        data.lastEvalKey = '';
        data.pcInspectedNode = null;
        return next.idle();
      },
      'inspectPcNode.ok'(_st, ev, next, data) {
        data.pcInspectedNode = ev.pcInspectedNode;
        return next.idle();
      },
      'inspectPcNode.fail'(_st, _ev, next, data) {
        data.pcInspectedNode = null;
        return next.idle();
      },
    },
    properties: {
      'pcInspectCleared always returns pcInspectSync to idle and clears inspected node'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type !== 'pcInspectCleared') return true;
        return (
          after.pcInspectSync.state === 'idle' &&
          after.pcInspectSyncData.pcInspectedNode === null &&
          after.pcInspectSyncData.lastEvalKey === ''
        );
      },
    },
  },
  pcStyleMixinSync: {
    idle: {
      pcStyleMixinRequested(_st, ev, next, data) {
        if (!ev.styleKey || ev.styleKey === data.lastStyleKey) return next.stay();
        data.lastStyleKey = ev.styleKey;
        data.pendingEntry = ev.entry;
        data.pendingFile = ev.file;
        data.pendingName = ev.name;
        data.pendingVariants = [...ev.activeVariants];
        return next.inspecting({ styleKey: ev.styleKey });
      },
      pcStyleMixinCleared(_st, _ev, data) {
        data.lastStyleKey = '';
        data.pcInspectedStyleMixin = null;
      },
    },
    inspecting: {
      'after:15s'(_st, _ev, next, data) {
        data.pcInspectedStyleMixin = null;
        return next.idle();
      },
      pcStyleMixinRequested(_st, ev, next, data) {
        if (!ev.styleKey || ev.styleKey === data.lastStyleKey) return next.stay();
        data.lastStyleKey = ev.styleKey;
        data.pendingEntry = ev.entry;
        data.pendingFile = ev.file;
        data.pendingName = ev.name;
        data.pendingVariants = [...ev.activeVariants];
        return next.inspecting({ styleKey: ev.styleKey });
      },
      pcStyleMixinCleared(_st, _ev, next, data) {
        data.lastStyleKey = '';
        data.pcInspectedStyleMixin = null;
        return next.idle();
      },
      'inspectPcStyleMixin.ok'(_st, ev, next, data) {
        data.pcInspectedStyleMixin = ev.pcInspectedStyleMixin;
        return next.idle();
      },
      'inspectPcStyleMixin.fail'(_st, _ev, next, data) {
        data.pcInspectedStyleMixin = null;
        return next.idle();
      },
    },
    properties: {
      'pcStyleMixinCleared always returns pcStyleMixinSync to idle and clears mixin'(
        _before,
        after: StageSnapshot,
        ev,
      ) {
        if (ev.type !== 'pcStyleMixinCleared') return true;
        return (
          after.pcStyleMixinSync.state === 'idle' &&
          after.pcStyleMixinSyncData.pcInspectedStyleMixin === null &&
          after.pcStyleMixinSyncData.lastStyleKey === ''
        );
      },
    },
  },
  views: {
    ui(reads) {
      return {
        coreMLAvailable: reads.capabilities.data.coreMLAvailable,
        cutoutRunning: reads.cutout.state.state === 'running',
        exportRunning: reads.exportJob.state.state === 'running',
        historyBusy: reads.sessionHistory.state.state === 'busy',
        pcInterfaceLoading: reads.pcInterfaceSync.state.state === 'fetching',
        pcInspectLoading: reads.pcInspectSync.state.state === 'inspecting',
        pcStyleMixinLoading: reads.pcStyleMixinSync.state.state === 'inspecting',
        pcInterface: reads.pcInterfaceSync.data.pcInterface,
        pcInspectedNode: reads.pcInspectSync.data.pcInspectedNode,
        pcInspectedStyleMixin: reads.pcStyleMixinSync.data.pcInspectedStyleMixin,
      };
    },
  },
});
