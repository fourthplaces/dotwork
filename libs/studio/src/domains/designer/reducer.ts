import type { Recipe } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export const designerReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const ds = draft.designer;
  switch (event.type) {
    case 'designer/statusLoaded': {
      ds.ready = event.ready;
      ds.provider = event.provider;
      ds.model = event.model;
      return;
    }
    case 'ui/pinSubmitted': {
      if (event.isRule) return;
      const hasLiveAgent = draft.session.collaborators.some((c) => c.kind === 'agent');
      const explicitInvoke = /\B@(chat|designer)\b/i.test(event.text);
      if (!hasLiveAgent || explicitInvoke) {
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
      const explicitInvoke = /\B@(chat|designer)\b/i.test(event.text);
      const handledByBuiltIn = !hasLiveAgent || explicitInvoke;
      if (handledByBuiltIn) {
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
      const explicitInvoke = /\B@(chat|designer)\b/i.test(event.text);
      if (!ds.turn && (!hasLiveAgent || explicitInvoke)) {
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
      const explicitInvoke = /\B@(chat|designer)\b/i.test(event.text);
      const handledByBuiltIn = !hasLiveAgent || explicitInvoke;
      if (handledByBuiltIn) {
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
    case 'designer/escalationLogged': {
      if (!ds.escalations.some((e) => e.id === event.escalation.id)) {
        ds.escalations.unshift(event.escalation);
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
