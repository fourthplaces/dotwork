import type { Recipe } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export const modalsReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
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
    case 'ui/homePressed':
    case 'ui/escapePressed': {
      md.doodle = false;
      md.newProject = false;
      return;
    }
  }
};
