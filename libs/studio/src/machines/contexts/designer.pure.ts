import {
  defineDesignerPure,
  type DesignerSnapshot,
  type DesignerTurnData,
} from './designer.gen.ts';
import type {
  ChatRunSettings,
  ChatRunSettingsPatch,
  EscalationItem,
  QueuedMessage,
  QueuedMessageAttachment,
  ThreadAnchor,
} from './types.gen.ts';

export interface DesignerKernel {
  readonly shouldBuiltInHandle: (
    mode: 'auto' | 'built-in' | 'external-agent' | 'room-only',
    hasLiveAgent: boolean,
    text: string,
  ) => boolean;
  readonly coalesceNextBatch: (
    queue: ReadonlyArray<QueuedMessage>,
    activeProjectId: string | null,
  ) => {
    readonly matched: ReadonlyArray<QueuedMessage>;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly combinedText: string;
    readonly combinedAttachments: ReadonlyArray<QueuedMessageAttachment>;
  } | null;
  readonly defaultRunSettings: ChatRunSettings;
  readonly mergeRunSettings: (
    current: ChatRunSettings,
    patch: ChatRunSettingsPatch,
  ) => ChatRunSettings;
}

function enqueueMessage(
  data: DesignerTurnData,
  ev: {
    readonly id: string;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly text: string;
    readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
    readonly queuedAt: string;
  },
) {
  if (!ev.text.trim() && ev.attachments.length === 0) return;
  data.queuedMessages = [
    ...data.queuedMessages,
    {
      id: ev.id,
      projectId: ev.projectId,
      entityId: ev.entityId,
      pinId: ev.pinId,
      text: ev.text,
      attachments: [...ev.attachments],
      queuedAt: ev.queuedAt,
    },
  ];
}

function removeQueuedById(data: DesignerTurnData, id: string) {
  data.queuedMessages = data.queuedMessages.filter((m) => m.id !== id);
}

function upsertEscalation(data: DesignerTurnData, item: EscalationItem) {
  const idx = data.escalations.findIndex((e) => e.id === item.id);
  if (idx >= 0) {
    const next = [...data.escalations];
    next[idx] = item;
    data.escalations = next;
  } else {
    data.escalations = [item, ...data.escalations];
  }
}

function loadActiveTurnData(
  data: DesignerTurnData,
  payload: {
    readonly at: string;
    readonly text: string;
    readonly anchor: ThreadAnchor | null;
    readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
    readonly projectId: string;
  },
) {
  data.activeText = payload.text;
  data.activeAt = payload.at;
  data.activeAnchor = payload.anchor;
  data.activeAttachments = [...payload.attachments];
  data.activeFrames = [];
  data.activeProjectIdForDrain = payload.projectId;
}

function drainOrGoIdle(
  data: DesignerTurnData,
  next: {
    readonly capturingFrames: (fields: {
      readonly callId: string;
      readonly projectId: string;
      readonly targetEntityId: string | null;
      readonly pinId: string | null;
      readonly phase: 'drafting' | 'watching' | 'refining';
    }) => unknown;
    readonly idle: () => unknown;
  },
  kernels: { readonly designerKernel: DesignerKernel },
  evId: string,
  evAt: number,
) {
  if (data.queuedMessages.length > 0) {
    const batch = kernels.designerKernel.coalesceNextBatch(
      data.queuedMessages,
      data.activeProjectIdForDrain,
    );
    if (batch) {
      const drainedIds = new Set(batch.matched.map((m) => m.id));
      data.queuedMessages = data.queuedMessages.filter((m) => !drainedIds.has(m.id));
      const callId = batch.matched[0]?.id || evId || 'drained-turn';
      loadActiveTurnData(data, {
        at: String(evAt),
        text: batch.combinedText,
        anchor: null,
        attachments: batch.combinedAttachments,
        projectId: batch.projectId,
      });
      return next.capturingFrames({
        callId,
        projectId: batch.projectId,
        targetEntityId: batch.entityId,
        pinId: batch.pinId,
        phase: 'drafting',
      });
    }
  }
  return next.idle();
}

function handleTurnRequested(
  ev: {
    readonly $id: string;
    readonly callId: string;
    readonly at: string;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly text: string;
    readonly anchor: ThreadAnchor | null;
    readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
    readonly hasLiveAgent: boolean;
    readonly noteOnly: boolean;
  },
  next: {
    readonly capturingFrames: (fields: {
      readonly callId: string;
      readonly projectId: string;
      readonly targetEntityId: string | null;
      readonly pinId: string | null;
      readonly phase: 'drafting' | 'watching' | 'refining';
    }) => unknown;
    readonly stay: () => unknown;
  },
  data: DesignerTurnData,
  kernels: { readonly designerKernel: DesignerKernel },
) {
  if (ev.noteOnly) return next.stay();
  if (!kernels.designerKernel.shouldBuiltInHandle(data.responderMode, ev.hasLiveAgent, ev.text)) {
    return next.stay();
  }
  const callId = ev.callId || ev.$id;
  loadActiveTurnData(data, {
    at: ev.at,
    text: ev.text,
    anchor: ev.anchor,
    attachments: ev.attachments,
    projectId: ev.projectId,
  });
  return next.capturingFrames({
    callId,
    projectId: ev.projectId,
    targetEntityId: ev.entityId,
    pinId: ev.pinId,
    phase: 'drafting',
  });
}

function handleQueueDrained(
  ev: {
    readonly $id: string;
    readonly callId: string;
    readonly at: string;
    readonly drainedIds: ReadonlyArray<string>;
    readonly projectId: string;
    readonly entityId: string | null;
    readonly pinId: string | null;
    readonly text: string;
    readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
    readonly hasLiveAgent: boolean;
  },
  next: {
    readonly capturingFrames: (fields: {
      readonly callId: string;
      readonly projectId: string;
      readonly targetEntityId: string | null;
      readonly pinId: string | null;
      readonly phase: 'drafting' | 'watching' | 'refining';
    }) => unknown;
    readonly stay: () => unknown;
  },
  data: DesignerTurnData,
  kernels: { readonly designerKernel: DesignerKernel },
) {
  const drained = new Set(ev.drainedIds);
  data.queuedMessages = data.queuedMessages.filter((m) => !drained.has(m.id));
  if (!kernels.designerKernel.shouldBuiltInHandle(data.responderMode, ev.hasLiveAgent, ev.text)) {
    return next.stay();
  }
  const callId = ev.callId || ev.$id;
  loadActiveTurnData(data, {
    at: ev.at,
    text: ev.text,
    anchor: null,
    attachments: ev.attachments,
    projectId: ev.projectId,
  });
  return next.capturingFrames({
    callId,
    projectId: ev.projectId,
    targetEntityId: ev.entityId,
    pinId: ev.pinId,
    phase: 'drafting',
  });
}

function commonTurnPassiveHandlers() {
  return {
    messageQueued(
      _st: unknown,
      ev: {
        readonly id: string;
        readonly projectId: string;
        readonly entityId: string | null;
        readonly pinId: string | null;
        readonly text: string;
        readonly attachments: ReadonlyArray<QueuedMessageAttachment>;
        readonly queuedAt: string;
      },
      data: DesignerTurnData,
    ) {
      enqueueMessage(data, ev);
    },
    queuedMessageRemoved(
      _st: unknown,
      ev: { readonly id: string },
      data: DesignerTurnData,
    ) {
      removeQueuedById(data, ev.id);
    },
    runSettingsChanged(
      _st: unknown,
      ev: { readonly runSettings: ChatRunSettings },
      data: DesignerTurnData,
    ) {
      data.runSettings = ev.runSettings;
    },
    runSettingsPatched(
      _st: unknown,
      ev: { readonly patch: ChatRunSettingsPatch },
      data: DesignerTurnData,
      kernels: { readonly designerKernel: DesignerKernel },
    ) {
      const current = data.runSettings ?? kernels.designerKernel.defaultRunSettings;
      data.runSettings = kernels.designerKernel.mergeRunSettings(current, ev.patch);
    },
    responderModeChanged(
      _st: unknown,
      ev: { readonly mode: 'auto' | 'built-in' | 'external-agent' | 'room-only' },
      data: DesignerTurnData,
    ) {
      data.responderMode = ev.mode;
    },
    escalationsLoaded(
      _st: unknown,
      ev: { readonly items: ReadonlyArray<EscalationItem> },
      data: DesignerTurnData,
    ) {
      data.escalations = [...ev.items];
    },
    escalationSaved(
      _st: unknown,
      ev: { readonly item: EscalationItem },
      data: DesignerTurnData,
    ) {
      upsertEscalation(data, ev.item);
    },
  };
}

export const designerPure = defineDesignerPure<{ readonly designerKernel: DesignerKernel }>({
  status: {
    unknown: {
      appOpened(_st, _ev, next) {
        return next.loading();
      },
      statusObserved(_st, ev, next, data) {
        data.ready = ev.ready;
        data.provider = ev.provider;
        data.model = ev.model;
        data.fastModel = ev.fastModel;
        data.availableModels = [...ev.availableModels];
        return next.loaded();
      },
    },
    loading: {
      'after:10s'(_st, _ev, next, data) {
        data.ready = false;
        return next.loaded();
      },
      statusObserved(_st, ev, next, data) {
        data.ready = ev.ready;
        data.provider = ev.provider;
        data.model = ev.model;
        data.fastModel = ev.fastModel;
        data.availableModels = [...ev.availableModels];
        return next.loaded();
      },
      'fetchStatus.ok'(_st, ev, next, data) {
        data.ready = ev.ready;
        data.provider = ev.provider;
        data.model = ev.model;
        data.fastModel = ev.fastModel;
        data.availableModels = [...ev.availableModels];
        return next.loaded();
      },
      'fetchStatus.fail'(_st, _ev, next, data) {
        data.ready = false;
        data.provider = null;
        data.model = null;
        return next.loaded();
      },
    },
    loaded: {
      appOpened(_st, _ev, next) {
        return next.stay();
      },
      statusObserved(_st, ev, next, data) {
        data.ready = ev.ready;
        data.provider = ev.provider;
        data.model = ev.model;
        data.fastModel = ev.fastModel;
        data.availableModels = [...ev.availableModels];
        return next.stay();
      },
    },
    properties: {
      'status never regresses from loaded to unknown'(
        before: DesignerSnapshot,
        after: DesignerSnapshot,
      ) {
        if (before.status.state === 'loaded') {
          return after.status.state === 'loaded';
        }
        return true;
      },
    },
  },
  turn: {
    root: {
      'cancelTurn.ok'() {},
      'cancelTurn.fail'() {},
      'cancelWorker.ok'() {},
      'cancelWorker.fail'() {},
      'steerTurn.ok'() {},
      'steerTurn.fail'() {},
    },
    idle: {
      turnRequested(_st, ev, next, data, kernels) {
        return handleTurnRequested(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      queuedMessageSteered(_st, ev, next, data, kernels) {
        removeQueuedById(data, ev.id);
        if (!kernels.designerKernel.shouldBuiltInHandle(data.responderMode, ev.hasLiveAgent, ev.text)) {
          return next.stay();
        }
        const callId = ev.callId || ev.$id;
        loadActiveTurnData(data, {
          at: ev.at,
          text: ev.text,
          anchor: null,
          attachments: ev.attachments,
          projectId: ev.projectId,
        });
        return next.capturingFrames({
          callId,
          projectId: ev.projectId,
          targetEntityId: ev.entityId,
          pinId: ev.pinId,
          phase: 'drafting',
        });
      },
      queueDrained(_st, ev, next, data, kernels) {
        return handleQueueDrained(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      ...commonTurnPassiveHandlers(),
    },
    capturingFrames: {
      'after:4s'(st, _ev, next, data) {
        data.activeFrames = [];
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          phase: st.phase,
        });
      },
      'captureFrames.ok'(st, ev, next, data) {
        data.activeFrames = [...ev.frames];
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          phase: st.phase,
        });
      },
      'captureFrames.fail'(st, _ev, next, data) {
        data.activeFrames = [];
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          phase: st.phase,
        });
      },
      phaseObserved(st, ev) {
        if (st.callId === ev.callId) {
          st.phase = ev.phase;
        }
      },
      turnSettled(st, ev, next, data) {
        if (st.callId !== ev.callId) return next.stay();
        data.lastError = ev.error;
        return next.idle();
      },
      turnCancelled(_st, _ev, next) {
        return next.idle();
      },
      turnRequested(_st, ev, next, data, kernels) {
        return handleTurnRequested(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      queuedMessageSteered(_st, ev, next, data) {
        removeQueuedById(data, ev.id);
        return next.stay();
      },
      queueDrained(_st, ev, next, data, kernels) {
        return handleQueueDrained(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      ...commonTurnPassiveHandlers(),
    },
    running: {
      'after:180s'(_st, _ev, next, data) {
        data.lastError = 'Designer request timed out.';
        return next.idle();
      },
      'executeTurn.phaseChanged'(st, ev) {
        st.phase = ev.phase;
      },
      'executeTurn.patchProposed'() {},
      'executeTurn.ok'(_st, ev, next, data, kernels) {
        data.lastNoteId = ev.noteId;
        data.lastReply = ev.reply;
        data.lastError = null;
        return drainOrGoIdle(data, next, kernels, ev.$id, ev.$at) as ReturnType<
          typeof next.idle | typeof next.capturingFrames
        >;
      },
      'executeTurn.fail'(_st, ev, next, data, kernels) {
        data.lastError = ev.said;
        return drainOrGoIdle(data, next, kernels, ev.$id, ev.$at) as ReturnType<
          typeof next.idle | typeof next.capturingFrames
        >;
      },
      phaseObserved(st, ev) {
        if (st.callId === ev.callId) {
          st.phase = ev.phase;
        }
      },
      turnSettled(st, ev, next, data) {
        if (st.callId !== ev.callId) return next.stay();
        data.lastError = ev.error;
        return next.idle();
      },
      turnCancelled(_st, _ev, next) {
        return next.idle();
      },
      turnRequested(_st, ev, next, data, kernels) {
        return handleTurnRequested(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      queuedMessageSteered(_st, ev, next, data) {
        removeQueuedById(data, ev.id);
        return next.stay();
      },
      queueDrained(_st, ev, next, data, kernels) {
        return handleQueueDrained(ev, next, data, kernels) as ReturnType<
          typeof next.capturingFrames | typeof next.stay
        >;
      },
      ...commonTurnPassiveHandlers(),
    },
    properties: {
      'turnCancelled always returns turn to idle'(_before, after: DesignerSnapshot, ev) {
        if (ev.type !== 'turnCancelled') return true;
        return after.turn.state === 'idle';
      },
      'active capturingFrames and running always carry non-empty callId'(
        _before,
        after: DesignerSnapshot,
      ) {
        if (after.turn.state === 'capturingFrames' || after.turn.state === 'running') {
          return (
            after.turn.callId.length > 0 &&
            after.turn.projectId === (after.turnData.activeProjectIdForDrain ?? '')
          );
        }
        return true;
      },
    },
  },
  views: {
    ui(reads, kernels) {
      const s = reads.status.data;
      const td = reads.turn.data;
      const ts = reads.turn.state;
      return {
        ready: s.ready,
        provider: s.provider,
        model: s.model,
        fastModel: s.fastModel,
        availableModels: s.availableModels,
        runSettings: td.runSettings ?? kernels.designerKernel.defaultRunSettings,
        responderMode: td.responderMode,
        turn:
          ts.state === 'capturingFrames'
            ? {
                status: 'capturingFrames',
                callId: ts.callId,
                projectId: ts.projectId,
                targetEntityId: ts.targetEntityId,
                pinId: ts.pinId,
                phase: ts.phase,
              }
            : ts.state === 'running'
              ? {
                  status: 'running',
                  callId: ts.callId,
                  projectId: ts.projectId,
                  targetEntityId: ts.targetEntityId,
                  pinId: ts.pinId,
                  phase: ts.phase,
                }
              : {
                  status: 'idle',
                  callId: null,
                  projectId: null,
                  targetEntityId: null,
                  pinId: null,
                  phase: null,
                },
        queuedMessages: td.queuedMessages,
        escalations: td.escalations,
      };
    },
  },
});
