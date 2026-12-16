// Window domain engine: keyboard shortcuts, URL ?project= sync, document.title, clipboard.
// The ONLY engine permitted to dispatch ui/* events (strictly for physical keyboard acts).

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveProject } from '../../app/selectors.ts';

export type WindowKeyAction =
  | 'Escape'
  | 'Space'
  | 'DeleteSelected'
  | 'Undo'
  | 'Redo'
  | 'ZoomIn'
  | 'ZoomOut'
  | 'ZoomReset'
  | 'ToggleLeftPanel'
  | 'ToggleRightPanel'
  | 'ToggleAllPanels';

/** A key handler answers true when it acted, so the browser's own shortcut is held back. */
export type WindowKeyHandler = (key: { key: WindowKeyAction; isTyping: boolean }) => boolean | void;

export type WindowEngineDeps = {
  setTitle?: (title: string) => void;
  setProjectQuery?: (projectId: string | null) => void;
  onKey?: (handler: WindowKeyHandler) => () => void;
};

export function createBrowserWindowDeps(): WindowEngineDeps {
  return {
    setTitle: (title) => {
      document.title = title;
    },
    setProjectQuery: (projectId) => {
      const url = new URL(window.location.href);
      if (projectId) url.searchParams.set('project', projectId);
      else url.searchParams.delete('project');
      window.history.replaceState(null, '', url.toString());
    },
    onKey: (handler) => {
      const listener = (e: KeyboardEvent) => {
        const tag = (e.target as HTMLElement | null)?.tagName ?? '';
        const isTyping =
          tag === 'INPUT' ||
          tag === 'TEXTAREA' ||
          Boolean((e.target as HTMLElement | null)?.isContentEditable);
        const mod = e.metaKey || e.ctrlKey;
        if (e.key === 'Escape') {
          if (e.defaultPrevented) return;
          handler({ key: 'Escape', isTyping });
        } else if (e.key === ' ' && !isTyping && !mod) {
          e.preventDefault();
          handler({ key: 'Space', isTyping: false });
        } else if ((e.key === 'Backspace' || e.key === 'Delete') && !isTyping && !mod) {
          e.preventDefault();
          handler({ key: 'DeleteSelected', isTyping: false });
        } else if (mod && !isTyping && e.key.toLowerCase() === 'z' && !e.shiftKey) {
          e.preventDefault();
          handler({ key: 'Undo', isTyping: false });
        } else if (mod && !isTyping && ((e.key.toLowerCase() === 'z' && e.shiftKey) || e.key.toLowerCase() === 'y')) {
          e.preventDefault();
          handler({ key: 'Redo', isTyping: false });
        } else if (mod && (e.key === '=' || e.key === '+')) {
          e.preventDefault();
          handler({ key: 'ZoomIn', isTyping });
        } else if (mod && e.key === '-') {
          e.preventDefault();
          handler({ key: 'ZoomOut', isTyping });
        } else if (mod && e.key === '0') {
          e.preventDefault();
          handler({ key: 'ZoomReset', isTyping });
        } else if (mod && e.key === '[') {
          e.preventDefault();
          handler({ key: 'ToggleLeftPanel', isTyping });
        } else if (mod && e.key === ']') {
          e.preventDefault();
          handler({ key: 'ToggleRightPanel', isTyping });
        } else if (mod && e.key === '\\') {
          e.preventDefault();
          handler({ key: 'ToggleAllPanels', isTyping });
        }
      };
      document.addEventListener('keydown', listener);
      return () => document.removeEventListener('keydown', listener);
    },
  };
}

export const windowEngine: EngineCreator<DotworkState, DotworkEvent, WindowEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const stopKey = deps.onKey?.(({ key }) => {
    if (key === 'Escape') dispatch({ type: 'ui/escapePressed' });
    else if (key === 'Space') dispatch({ type: 'ui/playToggled' });
    else if (key === 'DeleteSelected') {
      const s = getState();
      if (s.workspace.screen === 'workspace' && s.selection.entityId && !s.session.pcTree) {
        dispatch({ type: 'ui/entityDeleted', entityId: s.selection.entityId });
      }
    } else if (key === 'Undo') {
      if (getState().workspace.screen === 'workspace') dispatch({ type: 'ui/historyUndone' });
    } else if (key === 'Redo') {
      if (getState().workspace.screen === 'workspace') dispatch({ type: 'ui/historyRedone' });
    } else if (key === 'ZoomIn') dispatch({ type: 'ui/canvasZoomStepped', direction: 'in' });
    else if (key === 'ZoomOut') dispatch({ type: 'ui/canvasZoomStepped', direction: 'out' });
    else if (key === 'ZoomReset') dispatch({ type: 'ui/canvasZoomReset' });
    else if (key === 'ToggleLeftPanel') dispatch({ type: 'ui/panelToggled', side: 'left' });
    else if (key === 'ToggleRightPanel') dispatch({ type: 'ui/panelToggled', side: 'right' });
    else if (key === 'ToggleAllPanels') dispatch({ type: 'ui/panelsAllToggled' });
    return undefined;
  });

  return {
    handleEvent(_event, state, before) {
      if (
        state.workspace.screen !== before.workspace.screen ||
        state.workspace.openProjectId !== before.workspace.openProjectId
      ) {
        const proj = selectActiveProject(state);
        const named = state.workspace.screen === 'workspace' ? proj?.title : null;
        deps.setTitle?.(named ? `${named} — Dotwork` : 'Dotwork');
        deps.setProjectQuery?.(
          state.workspace.screen === 'workspace' ? state.workspace.openProjectId : null,
        );
      }
    },
    dispose() {
      stopKey?.();
    },
  };
};
