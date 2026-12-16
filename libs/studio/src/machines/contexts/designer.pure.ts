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

function drainOrGoIdle<TCap, TIdle>(
  data: DesignerTurnData,
  next: {
    readonly 'active.capturingFrames': (fields: {
      readonly callId: string;
      readonly projectId: string;
      readonly targetEntityId: string | null;
      readonly pinId: string | null;
      readonly hostGeneration: number;
      readonly docRevision: number;
      readonly phase: 'drafting' | 'watching' | 'refining';
      readonly isDrained: boolean;
    }) => TCap;
    readonly idle: () => TIdle;
  },
  kernels: { readonly designerKernel: DesignerKernel },
  evId: string,
  evAt: number,
): TCap | TIdle {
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
      return next['active.capturingFrames']({
        callId,
        projectId: batch.projectId,
        targetEntityId: batch.entityId,
        pinId: batch.pinId,
        hostGeneration: data.latestHostGeneration,
        docRevision: data.latestDocRevision,
        phase: 'drafting',
        isDrained: true,
      });
    }
  }
  return next.idle();
}

function resolveFreshToken(
  st: {
    readonly projectId: string;
    readonly hostGeneration: number;
    readonly docRevision: number;
    readonly isDrained: boolean;
  },
  data: DesignerTurnData,
): { readonly hostGeneration: number; readonly docRevision: number } {
  if (st.isDrained && data.latestStageProjectId === st.projectId) {
    return {
      hostGeneration: data.latestHostGeneration,
      docRevision: data.latestDocRevision,
    };
  }
  return {
    hostGeneration: st.hostGeneration,
    docRevision: st.docRevision,
  };
}

export const designerPure = defineDesignerPure<{ readonly designerKernel: DesignerKernel }>({
  status: {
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
      turnRequested(_st, ev, next, data, kernels) {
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
        return next['active.capturingFrames']({
          callId,
          projectId: ev.projectId,
          targetEntityId: ev.entityId,
          pinId: ev.pinId,
          hostGeneration: ev.hostGeneration,
          docRevision: ev.docRevision,
          phase: 'drafting',
          isDrained: false,
        });
      },
      queueDrained(_st, ev, next, data, kernels) {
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
        return next['active.capturingFrames']({
          callId,
          projectId: ev.projectId,
          targetEntityId: ev.entityId,
          pinId: ev.pinId,
          hostGeneration: ev.hostGeneration,
          docRevision: ev.docRevision,
          phase: 'drafting',
          isDrained: false,
        });
      },
      messageQueued(_st, ev, data) {
        enqueueMessage(data, ev);
      },
      queuedMessageRemoved(_st, ev, data) {
        removeQueuedById(data, ev.id);
      },
      runSettingsPatched(_st, ev, data, kernels) {
        const current = data.runSettings ?? kernels.designerKernel.defaultRunSettings;
        data.runSettings = kernels.designerKernel.mergeRunSettings(current, ev.patch);
      },
      escalationSaved(_st, ev, data) {
        upsertEscalation(data, ev.item);
      },
    },
    idle: {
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
        return next['active.capturingFrames']({
          callId,
          projectId: ev.projectId,
          targetEntityId: ev.entityId,
          pinId: ev.pinId,
          hostGeneration: ev.hostGeneration,
          docRevision: ev.docRevision,
          phase: 'drafting',
          isDrained: false,
        });
      },
    },
    active: {
      queuedMessageSteered(_st, ev, next, data) {
        removeQueuedById(data, ev.id);
        return next.stay();
      },
    },
    'active.capturingFrames': {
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
      'after:4s'(st, _ev, next, data) {
        data.activeFrames = [];
        const tok = resolveFreshToken(st, data);
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
          phase: st.phase,
          isDrained: st.isDrained,
        });
      },
      'captureFrames.ok'(st, ev, next, data) {
        data.activeFrames = [...ev.frames];
        const tok = resolveFreshToken(st, data);
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
          phase: st.phase,
          isDrained: st.isDrained,
        });
      },
      'captureFrames.fail'(st, _ev, next, data) {
        data.activeFrames = [];
        const tok = resolveFreshToken(st, data);
        return next.running({
          callId: st.callId,
          projectId: st.projectId,
          targetEntityId: st.targetEntityId,
          pinId: st.pinId,
          hostGeneration: tok.hostGeneration,
          docRevision: tok.docRevision,
          phase: st.phase,
          isDrained: st.isDrained,
        });
      },
    },
    'active.running': {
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
      'executeTurn.ok'(_st, ev, next, data, kernels) {
        data.lastNoteId = ev.noteId;
        data.lastReply = ev.reply;
        data.lastError = null;
        return drainOrGoIdle(data, next, kernels, ev.$id, ev.$at);
      },
      'executeTurn.fail'(_st, ev, next, data, kernels) {
        data.lastError = ev.said;
        return drainOrGoIdle(data, next, kernels, ev.$id, ev.$at);
      },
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
        if (
          after.turn.state === 'active.capturingFrames' ||
          after.turn.state === 'active.running'
        ) {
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
          ts.state === 'active.capturingFrames'
            ? {
                status: 'capturingFrames',
                callId: ts.callId,
                projectId: ts.projectId,
                targetEntityId: ts.targetEntityId,
                pinId: ts.pinId,
                phase: ts.phase,
              }
            : ts.state === 'active.running'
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
