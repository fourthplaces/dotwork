import type { Recipe } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { shouldBuiltInDesignerHandle } from './state.ts';

export const designerReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const ds = draft.designer;
  switch (event.type) {
    case 'designer/statusLoaded': {
      ds.ready = event.ready;
      ds.provider = event.provider;
      ds.model = event.model;
      ds.fastModel = event.fastModel ?? null;
      ds.availableModels = event.availableModels ? [...event.availableModels] : [];
      return;
    }
    case 'ui/swarmSettingsUpdated': {
      ds.runSettings = {
        ...ds.runSettings,
        ...event.patch,
        count: Math.max(1, Math.min(6, event.patch.count ?? ds.runSettings.count)),
        workerModels: event.patch.workerModels
          ? [...event.patch.workerModels]
          : ds.runSettings.workerModels,
      };
      return;
    }
    case 'ui/responderModeSelected': {
      ds.responderMode = event.mode;
      return;
    }
    case 'ui/pinSubmitted': {
      if (event.isRule) return;
      const hasLiveAgent = draft.session.collaborators.some((c) => c.kind === 'agent');
      if (shouldBuiltInDesignerHandle(ds.responderMode, hasLiveAgent, event.text)) {
        ds.turn = {
          callId: event.id,
          projectId: event.projectId,
          targetEntityId: event.entityId,
          pinId: `pin-${event.id}`,
          phase: 'drafting',
        };
      }
      return;
    }
    case 'ui/messageSubmitted': {
      const hasLiveAgent = draft.session.collaborators.some((c) => c.kind === 'agent');
      if (shouldBuiltInDesignerHandle(ds.responderMode, hasLiveAgent, event.text)) {
        ds.turn = {
          callId: event.id,
          projectId: event.projectId,
          targetEntityId: event.entityId,
          pinId: event.pinId ?? null,
          phase: 'drafting',
        };
      }
      return;
    }
    case 'ui/messageQueued': {
      ds.queuedMessages.push({
        id: `queue-${event.id}`,
        projectId: event.projectId,
        entityId: event.entityId,
        pinId: event.pinId,
        text: event.text,
        attachments: event.attachments ? [...event.attachments] : [],
        queuedAt: event.at,
      });
      return;
    }
    case 'ui/queuedMessageRemoved': {
      ds.queuedMessages = ds.queuedMessages.filter((m) => m.id !== event.queueId);
      return;
    }
    case 'ui/queuedMessageSteered': {
      ds.queuedMessages = ds.queuedMessages.filter((m) => m.id !== event.queueId);
      const hasLiveAgent = draft.session.collaborators.some((c) => c.kind === 'agent');
      if (!ds.turn && shouldBuiltInDesignerHandle(ds.responderMode, hasLiveAgent, event.text)) {
        ds.turn = {
          callId: event.id,
          projectId: event.projectId,
          targetEntityId: event.entityId,
          pinId: event.pinId ?? null,
          phase: 'drafting',
        };
      }
      return;
    }
    case 'designer/queueDrained': {
      const drained = new Set(event.drainedIds);
      ds.queuedMessages = ds.queuedMessages.filter((m) => !drained.has(m.id));
      const hasLiveAgent = draft.session.collaborators.some((c) => c.kind === 'agent');
      if (shouldBuiltInDesignerHandle(ds.responderMode, hasLiveAgent, event.text)) {
        ds.turn = {
          callId: event.id,
          projectId: event.projectId,
          targetEntityId: event.entityId,
          pinId: event.pinId ?? null,
          phase: 'drafting',
        };
      }
      return;
    }
    case 'ui/turnCancelled': {
      ds.turn = null;
      return;
    }
    case 'designer/phaseChanged': {
      if (ds.turn && ds.turn.callId === event.callId) {
        ds.turn.phase = event.phase;
      }
      return;
    }
    case 'designer/turnFinished':
    case 'designer/turnFailed': {
      if (ds.turn && ds.turn.callId === event.callId) {
        ds.turn = null;
      }
      return;
    }
    case 'store/escalationsLoaded': {
      ds.escalations = event.items;
      return;
    }
    case 'store/escalationSaved': {
      if (!ds.escalations.some((e) => e.id === event.escalation.id)) {
        ds.escalations.unshift(event.escalation);
      }
      return;
    }
  }
};
