import type { ResponderMode } from '../../domains/designer/state.ts';
import { defineRightPanelPure, type RightPanelFlowData } from './rightPanel.gen.ts';

const RESPONDER_OPTIONS = Object.freeze([
  Object.freeze({ id: 'auto' as ResponderMode, label: 'Auto' }),
  Object.freeze({ id: 'built-in' as ResponderMode, label: 'Fast' }),
  Object.freeze({ id: 'external-agent' as ResponderMode, label: 'Agent' }),
  Object.freeze({ id: 'room-only' as ResponderMode, label: 'Note' }),
]);

const RUN_MODE_OPTIONS = Object.freeze([
  Object.freeze({ id: 'auto', label: 'Auto' }),
  Object.freeze({ id: 'divide_and_conquer', label: 'Divide' }),
  Object.freeze({ id: 'separate_versions', label: 'Versions' }),
  Object.freeze({ id: 'explore_variations', label: 'Variations' }),
]);

const RUN_COUNT_OPTIONS = Object.freeze([2, 3, 4, 5, 6]);

const RUN_AXIS_OPTIONS = Object.freeze([
  Object.freeze({ id: 'layout', label: 'Layout' }),
  Object.freeze({ id: 'style', label: 'Style' }),
  Object.freeze({ id: 'creative', label: 'Creative' }),
]);

const CHAT_STARTER_PROMPTS = Object.freeze([
  Object.freeze({
    id: 'starter-refine',
    label: 'Refine spacing & hierarchy',
    prompt: 'Refine the spacing, contrast, and visual hierarchy while keeping the structure intact.',
  }),
  Object.freeze({
    id: 'starter-variations',
    label: 'Explore 3 visual directions',
    prompt: 'Explore 3 distinct visual directions for this design with different mood and palette.',
  }),
  Object.freeze({
    id: 'starter-motion',
    label: 'Add subtle motion',
    prompt: 'Add tasteful entrance and hover motion tuned to the current visual tone.',
  }),
  Object.freeze({
    id: 'starter-dark',
    label: 'Create dark mode polish',
    prompt: 'Audit and polish contrast, borders, and surfaces for dark appearance.',
  }),
]);

function asResponderMode(id: string): ResponderMode {
  if (id === 'auto' || id === 'built-in' || id === 'external-agent' || id === 'room-only') {
    return id;
  }
  return 'auto';
}

function submitComposer(data: RightPanelFlowData): void {
  const raw = data.composerDraft.trim();
  const hasAtts = data.pendingAttachments.length > 0;
  if (!raw && !hasAtts) {
    data.emitText = '';
    data.emitAsQueue = false;
    data.emitAsFeedback = false;
    return;
  }

  const isSlashFeedback = /^\/feedback\b/i.test(raw);
  if ((data.feedbackMode || isSlashFeedback) && data.canSendFeedback) {
    const msg = isSlashFeedback ? raw.replace(/^\/feedback\s*/i, '').trim() : raw;
    data.emitText = msg;
    data.emitAsQueue = false;
    data.emitAsFeedback = Boolean(msg);
    if (msg) {
      data.composerDraft = '';
      data.feedbackMode = false;
      data.feedbackNotice = 'Sent';
    }
    return;
  }

  const clean = raw || data.pendingAttachments.map((a) => a.name).join(', ');
  data.emitText = clean;
  data.emitAsQueue = Boolean((data.agentBusy || data.workingPhase) && !data.feedbackMode);
  data.emitAsFeedback = false;
  data.composerDraft = '';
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
        data.diagnostics = ev.diagnostics;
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
      diagToggleClicked: (_st, _ev, data) => {
        data.diagOpen = !data.diagOpen;
      },
      diagRowClicked: (_st, ev, next, data) => {
        data.emitDiagFile = ev.file;
        return next.stay();
      },
      openPropsFromEmpty: (_st, _ev, next, data) => {
        data.emitTab = 'properties';
        return next.stay();
      },
      starterPromptClicked: (_st, ev, next, data) => {
        data.emitText = ev.prompt;
        data.emitAsQueue = false;
        data.emitAsFeedback = false;
        return next.stay();
      },
      stopTurnClicked: (_st, _ev, next) => next.stay(),
      clearSelectedLayerClicked: (_st, _ev, next) => next.stay(),
      toggleDoodlesDimmedClicked: (_st, _ev, next) => next.stay(),
      clearDoodlesClicked: (_st, _ev, next) => next.stay(),
      toggleRunSettingsClicked: (_st, _ev, data) => {
        data.runSettingsOpen = !data.runSettingsOpen;
      },
      closeRunSettingsClicked: (_st, _ev, data) => {
        data.runSettingsOpen = false;
      },
      runModeClicked: (_st, ev, next, data) => {
        data.emitRunMode = ev.id;
        return next.stay();
      },
      runCountClicked: (_st, ev, next, data) => {
        const parsed = Number(ev.id);
        data.emitRunCount = Number.isFinite(parsed) ? Math.max(2, Math.min(6, Math.round(parsed))) : 2;
        return next.stay();
      },
      runAxisClicked: (_st, ev, next, data) => {
        data.emitRunAxis = ev.id;
        return next.stay();
      },
      agentModelChanged: (_st, ev, next, data) => {
        const nextModels = [...(data.runSettings?.workerModels ?? [])];
        const idx = Math.max(0, Math.min(5, ev.agentIndex));
        while (nextModels.length <= idx) nextModels.push('');
        nextModels[idx] = ev.value;
        data.emitWorkerModels = nextModels;
        return next.stay();
      },
      resetWorkerModelsClicked: (_st, _ev, next, data) => {
        data.emitWorkerModels = [];
        return next.stay();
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
        submitComposer(data);
        return next.stay();
      },
      sendBtnClicked: (_st, _ev, next, data) => {
        submitComposer(data);
        return next.stay();
      },
      queuedEditClicked: (_st, ev, next, data) => {
        data.composerDraft = ev.textVal;
        data.emitId = ev.id;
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
      lightboxOpened: (_st, ev, data) => {
        data.lightboxUrl = ev.url;
        data.lightboxLabel = ev.label;
        data.lightboxChoiceId = ev.choiceId ?? '';
        data.lightboxPicked = Boolean(ev.picked);
      },
      closeLightboxClicked: (_st, _ev, data) => {
        data.lightboxUrl = '';
        data.lightboxLabel = '';
        data.lightboxChoiceId = '';
        data.lightboxPicked = false;
      },
      pickLightboxChoiceClicked: (_st, _ev, next, data) => {
        data.emitChoiceId = data.lightboxChoiceId;
        if (data.lightboxChoiceId) data.lightboxPicked = true;
        return next.stay();
      },
    },
  },
  views: {
    ui: (_st, d) => {
      const tab = d.activeTab ?? 'design';
      const effectiveTab = d.hideChat && tab === 'chat' ? 'design' : tab;
      const clampedW = Math.max(240, Math.min(560, d.width || 300));
      const hasDesignInspector = d.designSections.length > 0;
      const hasPropsInspector = d.propertiesSections.length > 0;
      const showDesignEmpty =
        !hasDesignInspector && !d.hasMultiSelect && !d.hasPcDesignOrFooter;
      const showPropsEmpty =
        !d.hasTransitionSection &&
        !hasPropsInspector &&
        !d.hasPcPropsFooter &&
        !d.hasTriggersSection;

      const errCount = d.diagnostics.filter((x) => x.severity === 'error').length;
      const warnCount = d.diagnostics.length - errCount;
      const diagParts: string[] = [];
      if (errCount > 0) diagParts.push(`${errCount} ${errCount === 1 ? 'error' : 'errors'}`);
      if (warnCount > 0) diagParts.push(`${warnCount} ${warnCount === 1 ? 'warning' : 'warnings'}`);

      const workers = d.activeSwarm?.workers ?? [];
      const showLiveWorking =
        !d.hasPinnedThread &&
        (Boolean(d.workingPhase) || d.liveAgentSteps.length > 0 || workers.length > 0);
      const workingTitle =
        d.workingPhase === 'watching'
          ? 'Watching…'
          : d.workingPhase === 'refining'
            ? 'Refining…'
            : 'Working…';

      const rs = d.runSettings;
      const rsMode = rs?.mode ?? 'auto';
      const rsCount = Math.max(2, Math.min(6, rs?.count ?? 2));
      const rsAxis = rs?.variationAxis ?? 'style';
      const rsModels = rs?.workerModels ?? [];
      const rsBold = Boolean(rs?.experimentBold);
      const runSettingsLabel =
        rsMode === 'divide_and_conquer'
          ? `${rsCount}× Divide`
          : rsMode === 'separate_versions'
            ? `${rsCount}× Versions`
            : rsMode === 'explore_variations'
              ? `${rsCount}× ${rsAxis}`
              : rsBold
                ? 'Swarm · Bold'
                : 'Swarm';

      const showRunModels = rsMode === 'separate_versions' && d.availableModels.length > 0;
      const modelOptions = [
        { id: 'default', value: '', label: 'Default fast model' },
        ...d.availableModels.map((m) => ({ id: m.id, value: m.id, label: m.label })),
      ];
      const agentModels = showRunModels
        ? Array.from({ length: rsCount }, (_, idx) => ({
            id: `agent-${idx}`,
            agentIndex: idx,
            label: `Agent ${idx + 1}`,
            testId: `run-model-${idx}`,
            selectedModelId: rsModels[idx] ?? '',
            options: modelOptions,
          }))
        : [];

      const isBusy = Boolean(d.workingPhase || d.agentBusy);
      const canSendNow = d.composerDraft.trim().length > 0 || d.pendingAttachments.length > 0;
      const showChatComposer = !d.hasPinnedThread;

      return {
        panelWidth: `${clampedW}px`,
        popoverRight: `${clampedW + 24}px`,
        scopeTitle: d.scopeTitle,
        diagSummary: diagParts.join(' · '),
        designEmptyTitle: hasPropsInspector
          ? 'Component properties available'
          : 'No visual styles',
        designEmptyHint: hasPropsInspector
          ? 'This selection exposes component inputs rather than direct visual styles.'
          : 'Select a layer on the canvas or in Layers to edit its visual styles.',
        chatEmptySub: `Direct motion, palette, code, or paint new elements into ${d.scopeTitle || 'this canvas'}.`,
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
          ? 'Describe what to refine in Dotwork (sent to your dev agent)…'
          : isBusy
            ? 'Queue a follow-up while agent works… (Enter to queue)'
            : 'Ask Dotwork to edit, animate, or paint…',
        runSettingsLabel,
        runCountLabel: rsMode === 'explore_variations' ? 'Frames' : 'Agents',
        sendBtnTitle: d.feedbackMode ? 'Send feedback' : isBusy ? 'Queue follow-up' : 'Send',
        sendDisabled: !canSendNow,
        feedbackNotice: d.feedbackNotice,
        lightboxUrl: d.lightboxUrl,
        lightboxLabel: d.lightboxLabel,
        lightboxPickLabel: d.lightboxPicked ? 'Selected' : 'Pick this direction',

        tabDesign: effectiveTab === 'design',
        tabProperties: effectiveTab === 'properties',
        tabChat: effectiveTab === 'chat',
        showChatTab: !d.hideChat,
        canStepBack: d.canStepBack,

        showDiagnostics: effectiveTab !== 'chat' && d.diagnostics.length > 0,
        diagHasErrors: errCount > 0,
        diagOpen: d.diagOpen,

        hasStatesSection: d.hasStatesSection,
        hasDesignInspector,
        showDesignEmpty,
        designEmptyHasProps: hasPropsInspector,
        hasMultiSelect: d.hasMultiSelect,
        hasDesignPopover: effectiveTab === 'design' && d.hasDesignPopover,

        hasTransitionSection: d.hasTransitionSection,
        hasPropsInspector,
        hasTriggersSection: d.hasTriggersSection,
        showPropsEmpty,

        showChatEmpty: d.messageCount === 0 && !d.hasPinnedThread && !showLiveWorking,
        hasPinnedThread: d.hasPinnedThread,
        showChatStream: !d.hasPinnedThread,
        showChatComposer,
        showLiveWorking,
        hasSwarmWorkers: workers.length > 0,
        hasTyping: showChatComposer && d.typingLabels.length > 0,
        hasSeenBy: showChatComposer && d.seenBy.length > 0,
        feedbackMode: d.feedbackMode,
        hasSelectedLayerChip: showChatComposer && Boolean(d.selectedLayerLabel),
        showResponderBar: showChatComposer && Boolean(d.responderMode || d.responderStatusLabel),
        hasDoodleContext: showChatComposer && d.doodleStrokeCount > 0,
        hasQueuedMessages: showChatComposer && d.queuedMessages.length > 0,
        hasAttachments: showChatComposer && d.pendingAttachments.length > 0,
        runSettingsOpen: d.runSettingsOpen && Boolean(rs),
        runSettingsActive: d.runSettingsOpen || rsMode !== 'auto' || rsBold,
        showRunCount: rsMode !== 'auto',
        showRunAxis: rsMode === 'explore_variations',
        showRunModels,
        hasCustomModels: rsModels.some((m) => m.length > 0),
        experimentBold: rsBold,
        canSendFeedback: d.canSendFeedback,
        showRunSettingsBtn: d.availableModels.length > 0 || Boolean(rs),
        canSendNow,
        lightboxOpen: d.lightboxUrl.length > 0,
        hasLightboxChoice: d.lightboxChoiceId.length > 0,
        lightboxPicked: d.lightboxPicked,

        panelWidthNum: clampedW,
        designSections: d.designSections,
        propertiesSections: d.propertiesSections,
        slotRev: d.slotRev,

        diagnostics: d.diagnostics.slice(0, 24).map((diag, idx) => ({
          id: `${idx}:${diag.file}:${diag.line}:${diag.code ?? ''}`,
          message: diag.message,
          code: diag.code ?? '',
          file: diag.file,
          fileLabel: diag.file ? `${diag.file.split('/').pop() ?? diag.file}:${diag.line}` : '',
          isError: diag.severity === 'error',
          hasCode: Boolean(diag.code),
          hasFile: Boolean(diag.file),
        })),
        starters: CHAT_STARTER_PROMPTS.map((s) => ({
          id: s.id,
          label: s.label,
          prompt: s.prompt,
        })),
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
          ok: Boolean(s.ok),
        })),
        attachments: d.pendingAttachments.map((a) => {
          const isImg = Boolean(
            a.url &&
              (a.kind === 'image' ||
                a.url.startsWith('data:image/') ||
                /\.(png|jpe?g|webp|gif|svg)(\?|$)/i.test(a.name)),
          );
          return {
            id: a.id,
            name: a.name,
            thumbUrl: isImg ? a.url : '',
            hasThumb: isImg,
          };
        }),
        responderModes: RESPONDER_OPTIONS.map((opt) => ({
          id: opt.id,
          label: opt.label,
          testId: `responder-mode-${opt.id}`,
          active: (d.responderMode ?? 'auto') === opt.id,
        })),
        runModes: RUN_MODE_OPTIONS.map((opt) => ({
          id: opt.id,
          label: opt.label,
          testId: `run-mode-${opt.id}`,
          active: rsMode === opt.id,
        })),
        runCounts: RUN_COUNT_OPTIONS.map((n) => ({
          id: String(n),
          label: String(n),
          testId: `run-count-${n}`,
          active: rsCount === n,
        })),
        runAxes: RUN_AXIS_OPTIONS.map((opt) => ({
          id: opt.id,
          label: opt.label,
          testId: `run-axis-${opt.id}`,
          active: rsAxis === opt.id,
        })),
        agentModels,
      };
    },
  },
});
