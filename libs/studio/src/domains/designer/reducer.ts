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
    case 'ui/messageSubmitted': {
      ds.turn = {
        callId: event.id,
        projectId: event.projectId,
        targetEntityId: event.entityId,
        phase: 'drafting',
      };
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
