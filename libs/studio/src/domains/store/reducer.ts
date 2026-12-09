import type { Recipe } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

export const storeReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const st = draft.store;
  switch (event.type) {
    case 'store/hydrated': {
      st.hydrated = true;
      return;
    }
    case 'ui/pinSubmitted':
    case 'ui/messageSubmitted':
    case 'ui/doodleSaved':
    case 'ui/refinementFlagged': {
      st.pending[event.id] = { what: event.type };
      st.notice = null;
      return;
    }
    case 'store/notesSaved':
    case 'store/sourceSaved':
    case 'store/escalationSaved':
    case 'designer/turnFinished': {
      delete st.pending[event.callId];
      return;
    }
    case 'store/callFailed':
    case 'designer/turnFailed': {
      delete st.pending[event.callId];
      st.notice = { kind: 'error', text: event.said };
      return;
    }
    case 'stage/loadFailed':
    case 'catalog/bookLoadFailed': {
      st.notice = { kind: 'error', text: event.said };
      return;
    }
    case 'stage/cutoutFinished':
    case 'stage/exportFinished': {
      st.notice = { kind: event.ok ? 'info' : 'error', text: event.text };
      return;
    }
    case 'store/noticeShown': {
      st.notice = { kind: event.kind, text: event.text };
      return;
    }
    case 'ui/projectOpened':
    case 'catalog/bookLoadStarted':
    case 'stage/loaded':
    case 'ui/noticeDismissed': {
      st.notice = null;
      return;
    }
  }
};
