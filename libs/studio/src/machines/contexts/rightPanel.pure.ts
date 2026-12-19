import type { ResponderMode } from '../../domains/designer/state.ts';
import { defineRightPanelPure } from './rightPanel.gen.ts';

const RESPONDER_OPTIONS = Object.freeze([
  Object.freeze({ id: 'auto' as ResponderMode, label: 'Auto' }),
  Object.freeze({ id: 'built-in' as ResponderMode, label: 'Fast' }),
  Object.freeze({ id: 'external-agent' as ResponderMode, label: 'Agent' }),
  Object.freeze({ id: 'room-only' as ResponderMode, label: 'Note' }),
]);

function asResponderMode(id: string): ResponderMode {
  if (id === 'auto' || id === 'built-in' || id === 'external-agent' || id === 'room-only') {
    return id;
  }
  return 'auto';
}

export const rightPanelPure = defineRightPanelPure({
  flow: {
    active: {
      synced: (_st, ev, data) => {
        data.width = ev.width;
        data.activeTab = ev.activeTab;
        data.hideChat = ev.hideChat;
        data.scopeTitle = ev.scopeTitle;
        data.canStepBack = ev.canStepBack;
        data.designSections = ev.designSections;
        data.propertiesSections = ev.propertiesSections;
        data.hasStatesSection = ev.hasStatesSection;
        data.hasMultiSelect = ev.hasMultiSelect;
        data.hasPcDesignOrFooter = ev.hasPcDesignOrFooter;
        data.hasTransitionSection = ev.hasTransitionSection;
        data.hasPcPropsFooter = ev.hasPcPropsFooter;
        data.hasTriggersSection = ev.hasTriggersSection;
        data.hasDesignPopover = ev.hasDesignPopover;
        data.hasPinnedThread = ev.hasPinnedThread;
        data.messageCount = ev.messageCount;
        data.pendingAttachments = ev.pendingAttachments;
        data.liveAgentSteps = ev.liveAgentSteps;
        data.workingPhase = ev.workingPhase ?? null;
        data.agentBusy = ev.agentBusy;
        data.queuedMessages = ev.queuedMessages;
        data.activeSwarm = ev.activeSwarm ?? null;
        data.runSettings = ev.runSettings ?? null;
        data.availableModels = ev.availableModels;
        data.responderMode = ev.responderMode ?? null;
        data.responderStatusLabel = ev.responderStatusLabel ?? null;
        data.typingLabels = ev.typingLabels;
        data.seenBy = ev.seenBy;
        data.selectedLayerLabel = ev.selectedLayerLabel ?? null;
        data.doodleStrokeCount = ev.doodleStrokeCount;
        data.doodlesDimmed = ev.doodlesDimmed;
        data.canSendFeedback = ev.canSendFeedback;
        data.slotRev = ev.slotRev;
      },
      selectDesignTab: (_st, _ev, next, data) => {
        data.emitTab = 'design';
        return next.stay();
      },
      selectPropertiesTab: (_st, _ev, next, data) => {
        data.emitTab = 'properties';
        return next.stay();
      },
      selectChatTab: (_st, _ev, next, data) => {
        data.emitTab = 'chat';
        return next.stay();
      },
      collapseClicked: (_st, _ev, next) => next.stay(),
      stepBackClicked: (_st, _ev, next) => next.stay(),
      openPropsFromEmpty: (_st, _ev, next, data) => {
        data.emitTab = 'properties';
        return next.stay();
      },
      stopTurnClicked: (_st, _ev, next) => next.stay(),
      clearSelectedLayerClicked: (_st, _ev, next) => next.stay(),
      toggleDoodlesDimmedClicked: (_st, _ev, next) => next.stay(),
      clearDoodlesClicked: (_st, _ev, next) => next.stay(),
      toggleRunSettingsClicked: (_st, _ev, data) => {
        data.runSettingsOpen = !data.runSettingsOpen;
      },
      toggleExperimentBoldClicked: (_st, _ev, next, data) => {
        data.emitBold = !Boolean(data.runSettings?.experimentBold);
        return next.stay();
      },
      toggleFeedbackModeClicked: (_st, _ev, data) => {
        data.feedbackMode = !data.feedbackMode;
        data.feedbackNotice = '';
      },
      composerDraftChanged: (_st, ev, data) => {
        data.composerDraft = ev.value;
      },
      composerSubmitted: (_st, _ev, next, data) => {
        const clean = data.composerDraft.trim();
        data.emitText = clean;
        data.emitAsQueue = Boolean(data.agentBusy && !data.feedbackMode);
        data.emitAsFeedback = data.feedbackMode;
        if (clean) {
          data.composerDraft = '';
          if (data.feedbackMode) {
            data.feedbackMode = false;
            data.feedbackNotice = 'Sent';
          }
        }
        return next.stay();
      },
      sendBtnClicked: (_st, _ev, next, data) => {
        const clean = data.composerDraft.trim();
        data.emitText = clean;
        data.emitAsQueue = Boolean(data.agentBusy && !data.feedbackMode);
        data.emitAsFeedback = data.feedbackMode;
        if (clean) {
          data.composerDraft = '';
          if (data.feedbackMode) {
            data.feedbackMode = false;
            data.feedbackNotice = 'Sent';
          }
        }
        return next.stay();
      },
      queuedSendNowClicked: (_st, ev, next, data) => {
        data.emitId = ev.id;
        return next.stay();
      },
      queuedRemoveClicked: (_st, ev, next, data) => {
        data.emitId = ev.id;
        return next.stay();
      },
      swarmStopWorkerClicked: (_st, ev, next, data) => {
        data.emitRunId = ev.runId;
        data.emitWorkerId = ev.workerId;
        return next.stay();
      },
      attachmentRemoveClicked: (_st, ev, next, data) => {
        data.emitId = ev.id;
        return next.stay();
      },
      responderModeClicked: (_st, ev, next, data) => {
        data.emitResponderMode = asResponderMode(ev.id);
        return next.stay();
      },
      modelClicked: (_st, ev, next, data) => {
        data.emitModelId = ev.id;
        return next.stay();
      },
      lightboxOpened: (_st, ev, data) => {
        data.lightboxUrl = ev.url;
        data.lightboxLabel = ev.label;
      },
      closeLightboxClicked: (_st, _ev, data) => {
        data.lightboxUrl = '';
        data.lightboxLabel = '';
      },
    },
  },
  views: {
    ui: (_st, d) => {
      const tab = d.activeTab ?? 'design';
      const effectiveTab = d.hideChat && tab === 'chat' ? 'design' : tab;
      const hasDesignInspector = d.designSections.length > 0;
      const hasPropsInspector = d.propertiesSections.length > 0;
      const showDesignEmpty =
        !hasDesignInspector && !d.hasMultiSelect && !d.hasPcDesignOrFooter;
      const showPropsEmpty =
        !d.hasTransitionSection &&
        !hasPropsInspector &&
        !d.hasPcPropsFooter &&
        !d.hasTriggersSection;

      const workers = d.activeSwarm?.workers ?? [];
      const showLiveWorking =
        Boolean(d.workingPhase) || d.liveAgentSteps.length > 0 || workers.length > 0;
      const workingTitle =
        d.workingPhase === 'watching'
          ? 'Watching…'
          : d.workingPhase === 'refining'
            ? 'Refining…'
            : 'Working…';

      const activeModel = d.runSettings?.workerModels?.[0] ?? '';

      return {
        panelWidth: `${Math.max(240, Math.min(560, d.width || 300))}px`,
        scopeTitle: d.scopeTitle,
        designEmptyTitle: hasPropsInspector
          ? 'Component properties available'
          : 'No visual styles',
        designEmptyHint: hasPropsInspector
          ? 'This selection exposes component inputs rather than direct visual styles.'
          : 'Select a layer on the canvas or in Layers to edit its visual styles.',
        workingTitle,
        typingText: d.typingLabels.join(' · '),
        seenByText: d.seenBy.length > 0 ? `Seen by ${d.seenBy.join(', ')}` : '',
        selectedLayerLabel: d.selectedLayerLabel ?? '',
        responderStatusLabel: d.responderStatusLabel ?? '',
        doodleLabel:
          d.doodleStrokeCount === 1
            ? '1 sketch stroke attached'
            : `${d.doodleStrokeCount} sketch strokes attached`,
        doodleDimLabel: d.doodlesDimmed ? 'Show' : 'Dim',
        composerDraft: d.composerDraft,
        composerPlaceholder: d.feedbackMode
          ? 'Share bug report or product feedback…'
          : d.agentBusy
            ? 'Queue follow-up message…'
            : 'Ask Designer to edit or explore…',
        sendBtnLabel: d.feedbackMode ? 'Send' : d.agentBusy ? 'Queue' : 'Send',
        feedbackNotice: d.feedbackNotice,
        lightboxUrl: d.lightboxUrl,
        lightboxLabel: d.lightboxLabel,

        tabDesign: effectiveTab === 'design',
        tabProperties: effectiveTab === 'properties',
        tabChat: effectiveTab === 'chat',
        showChatTab: !d.hideChat,
        canStepBack: d.canStepBack,

        hasStatesSection: d.hasStatesSection,
        hasDesignInspector,
        showDesignEmpty,
        designEmptyHasProps: hasPropsInspector,
        hasMultiSelect: d.hasMultiSelect,
        hasDesignPopover: d.hasDesignPopover,

        hasTransitionSection: d.hasTransitionSection,
        hasPropsInspector,
        hasTriggersSection: d.hasTriggersSection,
        showPropsEmpty,

        showChatEmpty: d.messageCount === 0 && !d.hasPinnedThread && !showLiveWorking,
        hasPinnedThread: d.hasPinnedThread,
        showLiveWorking,
        hasSwarmWorkers: workers.length > 0,
        hasTyping: d.typingLabels.length > 0,
        hasSeenBy: d.seenBy.length > 0,
        feedbackMode: d.feedbackMode,
        hasSelectedLayerChip: Boolean(d.selectedLayerLabel),
        showResponderBar: Boolean(d.responderMode || d.responderStatusLabel),
        hasDoodleContext: d.doodleStrokeCount > 0,
        hasQueuedMessages: d.queuedMessages.length > 0,
        hasAttachments: d.pendingAttachments.length > 0,
        runSettingsOpen: d.runSettingsOpen,
        experimentBold: Boolean(d.runSettings?.experimentBold),
        canSendFeedback: d.canSendFeedback,
        showRunSettingsBtn: d.availableModels.length > 0 || Boolean(d.runSettings),
        lightboxOpen: d.lightboxUrl.length > 0,

        panelWidthNum: d.width || 300,
        designSections: d.designSections,
        propertiesSections: d.propertiesSections,
        slotRev: d.slotRev,

        queuedRows: d.queuedMessages.map((q) => ({
          id: q.id,
          textVal: q.text,
          badgeText: q.attachmentCount ? `${q.attachmentCount} att` : '',
          rowTestId: `chat-queued-item-${q.id}`,
          sendNowTestId: `chat-queued-send-now-${q.id}`,
          hasBadge: Boolean(q.attachmentCount && q.attachmentCount > 0),
        })),
        swarmWorkers: workers.map((w) => ({
          id: `${d.activeSwarm?.runId ?? ''}:${w.workerId}`,
          runId: d.activeSwarm?.runId ?? '',
          workerId: w.workerId,
          label: w.model ? `${w.name} (${w.model})` : w.name,
          statusText: w.status,
          rowTestId: `swarm-worker-${w.workerId}`,
          stopTestId: `swarm-stop-worker-${w.workerId}`,
          running: w.status === 'running',
        })),
        liveSteps: d.liveAgentSteps.map((s) => ({
          id: `${s.step}:${s.action}`,
          label: s.label,
          statusGlyph: s.ok ? '✓' : '…',
        })),
        attachments: d.pendingAttachments.map((a) => ({
          id: a.id,
          name: a.name,
        })),
        responderModes: RESPONDER_OPTIONS.map((opt) => ({
          id: opt.id,
          label: opt.label,
          testId: `responder-mode-${opt.id}`,
          active: (d.responderMode ?? 'auto') === opt.id,
        })),
        models: d.availableModels.map((m, idx) => ({
          id: m.id,
          label: m.label,
          testId: `run-model-${idx}`,
          active: activeModel === m.id,
        })),
      };
    },
  },
});
