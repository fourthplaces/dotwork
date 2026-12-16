import {
  defineDesktopMediaPure,
  type DesktopMediaPipelineState,
  type MediaUiView,
  type SynthesisTarget,
} from './desktopMedia.gen.ts';

function labelForFileCount(count: number, firstName: string | undefined): string {
  return count === 1 ? (firstName ?? 'media') : `${count} files`;
}

function isMediaBusyState(state: DesktopMediaPipelineState['state']): boolean {
  return state === 'ingesting' || state === 'synthesizing' || state === 'settling';
}

function isIdleState(state: DesktopMediaPipelineState['state']): boolean {
  return state.startsWith('idle.');
}

export const desktopMediaPure = defineDesktopMediaPure({
  pipeline: {
    idle: {
    createFromMediaDialogRequested(_s, _ev, next) {
      return next.ingesting({
        label: 'media',
        request: { kind: 'fromMediaDialog' },
      });
    },
    droppedMediaReceived(_s, ev, next) {
      if (ev.files.length === 0) return next.stay();
      return next.ingesting({
        label: labelForFileCount(ev.files.length, ev.files[0]?.name),
        request: { kind: 'droppedGalleryFiles', files: ev.files },
      });
    },
    tabFilesDropped(_s, ev, next) {
      const nonDotwork = ev.files.filter(
        (f) => typeof f?.name === 'string' && !f.name.toLowerCase().endsWith('.dotwork'),
      );
      if (nonDotwork.length === 0) return next.stay();
      return next.ingesting({
        label: labelForFileCount(nonDotwork.length, nonDotwork[0]?.name),
        request: { kind: 'droppedTabFiles', tab: ev.tab, files: nonDotwork },
      });
    },
    tabMediaPickRequested(_s, ev, next) {
      return next.ingesting({
        label: 'media',
        request: { kind: 'pickTabMedia', tab: ev.tab },
      });
    },
    nativeFilesDropped(_s, ev, next) {
      if (ev.paths.length === 0) return next.stay();
      const first = ev.paths[0] ?? '';
      const firstName = first.split('/').pop() ?? 'attachment.bin';
      return next.ingesting({
        label: labelForFileCount(ev.paths.length, firstName),
        request: { kind: 'nativeDroppedPaths', paths: ev.paths, activeTab: ev.activeTab },
      });
    },
    'clearPendingSources.ok'(_s, _ev, data) {
      data.pendingClearEndpoint = null;
    },
    'clearPendingSources.fail'(_s, _ev, data) {
      data.pendingClearEndpoint = null;
    },
  },

  ingesting: {
    'ingestMedia.ok'(_s, ev, next) {
      if (ev.outcome === 'stylePicker' && ev.pendingMedia) {
        return next.confirmingStyle({ pending: ev.pendingMedia });
      }
      if (ev.outcome === 'dropPrompt' && ev.pendingDrop) {
        return next.confirmingDropAction({ pending: ev.pendingDrop });
      }
      if (
        ev.outcome === 'autoPipeline' &&
        ev.autoTab &&
        ev.autoSessionId &&
        ev.autoAction
      ) {
        return next.runningPipeline({
          sessionId: ev.autoSessionId,
          label: ev.autoLabel ?? ev.autoAction.label ?? 'Pipeline',
          stages: ev.autoStages,
          tab: ev.autoTab,
          action: ev.autoAction,
          activeIdx: 0,
        });
      }
      if (ev.outcome === 'openedTab' && ev.openedTab && ev.openedSessionId) {
        return next['idle.tabOpened']({
          updated: ev.openedTab,
          sessionId: ev.openedSessionId,
          setChatTab: false,
          bumpDrawer: false,
        });
      }
      if (ev.outcome === 'attachedOnly') {
        return next['idle.attached']();
      }
      return next['idle.ready']();
    },
  },

  confirmingStyle: {
    pendingStyleApplyRequested(s, ev, next) {
      const options = Array.isArray(s.pending?.styleSuggestions?.options)
        ? s.pending.styleSuggestions.options
        : [];
      const opt = options.find((o) => o.id === ev.styleId);
      const styleLabel = opt?.label ?? ev.styleId;
      const expectedTarget = opt?.target ?? null;
      const endpoint =
        typeof s.pending?.opened?.endpoint === 'string' ? s.pending.opened.endpoint : '';
      return next.synthesizing({
        pending: s.pending,
        endpoint,
        styleId: ev.styleId,
        styleLabel,
        artDirection: ev.artDirection,
        expectedTarget,
        progress: {
          styleId: ev.styleId,
          styleLabel,
          stages: ['Starting engine pipeline…'],
          activeIdx: 0,
          progress: 0.08,
          detail: 'Waiting for engine progress',
        },
      });
    },
    pendingMediaClosed(s, _ev, next, data) {
      const opened = s.pending?.opened;
      const endpoint = typeof opened?.endpoint === 'string' ? opened.endpoint : null;
      data.pendingClearEndpoint = endpoint;
      if (opened && typeof opened.sessionId === 'string' && opened.sessionId.length > 0) {
        return next['idle.tabBlanked']({
          opened,
          sessionId: opened.sessionId,
        });
      }
      return next['idle.ready']();
    },
  },

  synthesizing: {
    'after:180s'(s, _ev, next) {
      return next.confirmingStyle({ pending: s.pending });
    },
    'synthesisStream.progress'(s, ev) {
      s.progress = ev.state;
    },
    'applyStyle.ok'(s, ev, next) {
      return next.settling({
        pending: s.pending,
        progress: s.progress,
        notice: ev.notice,
      });
    },
  },

  settling: {
    'after:260ms'(s, _ev, next) {
      return next['idle.notified']({ notice: s.notice });
    },
  },

  runningPipeline: {
    'executeDropAction.ok'(_s, ev, next) {
      if (ev.synthesized) {
        return next['idle.synthesized']({ sessionId: ev.sessionId, notice: ev.notice });
      }
      return next['idle.notified']({ notice: ev.notice });
    },
  },

  'runningPipeline.stepping': {
    'after:700ms'(s, _ev, next) {
      const maxIdx = Math.max(0, s.stages.length - 1);
      const nextIdx = Math.min(s.activeIdx + 1, maxIdx);
      return next.stepping({ activeIdx: nextIdx });
    },
  },

  properties: {
    'mediaBusy is true only in ingesting, synthesizing, or settling and dropActionDismissed exits confirmingDropAction'(
      before,
      after,
      ev,
    ) {
      if (
        before.pipeline.state === 'confirmingDropAction' &&
        ev.type === 'dropActionDismissed' &&
        !isIdleState(after.pipeline.state)
      ) {
        return false;
      }
      const busy = isMediaBusyState(after.pipeline.state);
      if (isIdleState(after.pipeline.state) || after.pipeline.state === 'confirmingDropAction') {
        return !busy;
      }
      if (
        after.pipeline.state === 'ingesting' ||
        after.pipeline.state === 'synthesizing' ||
        after.pipeline.state === 'settling'
      ) {
        return busy;
      }
      return true;
    },
  },
  },

  views: {
    synthesisTargets(state): readonly SynthesisTarget[] {
      if (state.state !== 'synthesizing' || !state.endpoint) return [];
      return [
        {
          id: `${state.endpoint}::${state.styleId}`,
          endpoint: state.endpoint,
          styleId: state.styleId,
          styleLabel: state.styleLabel,
        },
      ];
    },

    ui(state): MediaUiView {
      if (state.state === 'ingesting') {
        return {
          ingestingLabel: state.label,
          pendingMedia: null,
          synthesisProgress: null,
          mediaBusy: true,
          pendingDropAction: null,
          pipelineRun: null,
        };
      }
      if (state.state === 'confirmingStyle') {
        return {
          ingestingLabel: null,
          pendingMedia: state.pending,
          synthesisProgress: null,
          mediaBusy: false,
          pendingDropAction: null,
          pipelineRun: null,
        };
      }
      if (state.state === 'synthesizing' || state.state === 'settling') {
        return {
          ingestingLabel: null,
          pendingMedia: state.pending,
          synthesisProgress: state.progress,
          mediaBusy: true,
          pendingDropAction: null,
          pipelineRun: null,
        };
      }
      if (state.state === 'confirmingDropAction') {
        return {
          ingestingLabel: null,
          pendingMedia: null,
          synthesisProgress: null,
          mediaBusy: false,
          pendingDropAction: state.pending,
          pipelineRun: null,
        };
      }
      if (state.state === 'runningPipeline.stepping') {
        return {
          ingestingLabel: null,
          pendingMedia: null,
          synthesisProgress: null,
          mediaBusy: false,
          pendingDropAction: null,
          pipelineRun:
            state.stages.length > 0
              ? {
                  sessionId: state.sessionId,
                  label: state.label,
                  stages: state.stages.slice(),
                  activeIdx: state.activeIdx,
                }
              : null,
        };
      }
      return {
        ingestingLabel: null,
        pendingMedia: null,
        synthesisProgress: null,
        mediaBusy: false,
        pendingDropAction: null,
        pipelineRun: null,
      };
    },
  },
});
