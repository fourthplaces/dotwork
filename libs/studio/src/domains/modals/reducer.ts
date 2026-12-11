import type { Stamped } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { buildEscapeContext, decideEscapeCore, type EscapeDecision } from '../../app/designerCore.ts';

export const modalsReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  escapeDecision?: EscapeDecision,
): void => {
  const md = draft.modals;
  switch (event.type) {
    case 'ui/modalOpened': {
      md[event.modal] = true;
      return;
    }
    case 'ui/modalClosed': {
      md[event.modal] = false;
      return;
    }
    case 'ui/doodleSaved': {
      md.doodle = false;
      return;
    }
    case 'ui/newProjectSubmitted':
    case 'ui/projectOpened':
    case 'ui/homePressed': {
      md.doodle = false;
      md.newProject = false;
      return;
    }
    case 'ui/escapePressed': {
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(draft));
      if (decision.kind === 'closeBlockingModal') {
        md.doodle = false;
        md.newProject = false;
      }
      return;
    }
  }
};
