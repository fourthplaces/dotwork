import type { Stamped } from '../../app/machineTypes.ts';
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
      if (event.modal === 'quickFind') {
        md.quickFindInitialQuery = '';
      }
      return;
    }
    case 'ui/modalClosed': {
      md[event.modal] = false;
      if (event.modal === 'quickFind') {
        md.quickFindInitialQuery = '';
      }
      return;
    }
    case 'ui/shortcutsToggled': {
      md.shortcuts = !md.shortcuts;
      return;
    }
    case 'ui/quickFindOpened': {
      md.quickFind = true;
      md.quickFindInitialQuery = event.initialQuery ?? '';
      return;
    }
    case 'ui/quickFindClosed': {
      md.quickFind = false;
      md.quickFindInitialQuery = '';
      return;
    }
    case 'ui/quickFindToggled': {
      const targetQuery = event.initialQuery?.trim() ?? '';
      if (targetQuery) {
        if (md.quickFind && md.quickFindInitialQuery.trim().toLowerCase() === targetQuery.toLowerCase()) {
          md.quickFind = false;
          md.quickFindInitialQuery = '';
        } else {
          md.quickFind = true;
          md.quickFindInitialQuery = event.initialQuery ?? '';
        }
        return;
      }
      md.quickFind = !md.quickFind;
      md.quickFindInitialQuery = '';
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
      md.quickFind = false;
      md.quickFindInitialQuery = '';
      md.shortcuts = false;
      return;
    }
    case 'ui/escapePressed': {
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(draft));
      if (decision.kind === 'closeShortcutsModal') {
        md.shortcuts = false;
      } else if (decision.kind === 'closeBlockingModal') {
        md.doodle = false;
        md.newProject = false;
        md.quickFind = false;
        md.quickFindInitialQuery = '';
      }
      return;
    }
  }
};
