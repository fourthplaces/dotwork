// Window domain engine: keyboard shortcuts, URL ?project= sync, document.title, clipboard.
// The ONLY engine permitted to dispatch ui/* events (strictly for physical keyboard acts).

import type { EngineCreator } from '@fourthplaces/machine';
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
  | 'ToggleAllPanels'
  | 'ToggleGraph'
  | 'ToggleDrawer'
  | 'ShowActivity'
  | 'ShowLog'
  | 'Save';

/** A key handler answers true when it acted, so the browser's own shortcut is held back. */
export type WindowKeyHandler = (key: { key: WindowKeyAction; isTyping: boolean }) => boolean | void;

export type WindowEngineDeps = {
  setTitle?: (title: string) => void;
  setProjectQuery?: (projectId: string | null) => void;
  /** `?board=<abs path>` for the open workspace board, look or bundle, so a reload reopens it. */
  setBoardQuery?: (path: string | null) => void;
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
    setBoardQuery: (path) => {
      const url = new URL(window.location.href);
      if (url.searchParams.get('board') === path) return;
      if (path) url.searchParams.set('board', path);
      else url.searchParams.delete('board');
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
        // Board shortcuts read e.code: Option changes e.key on macOS (⌥G is ©).
        const boardKey: WindowKeyAction | null = !mod
          ? null
          : e.altKey && !e.shiftKey && e.code === 'KeyG'
            ? 'ToggleGraph'
            : e.shiftKey && !e.altKey && e.code === 'KeyY'
              ? 'ToggleDrawer'
              : e.altKey && !e.shiftKey && e.code === 'KeyA'
                ? 'ShowActivity'
                : e.altKey && !e.shiftKey && e.code === 'KeyL'
                  ? 'ShowLog'
                  : !e.altKey && !e.shiftKey && e.code === 'KeyS'
                    ? 'Save'
                    : null;
        if (boardKey) {
          if (handler({ key: boardKey, isTyping }) === true) e.preventDefault();
        } else if (e.key === 'Escape') {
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
    const now = getState();
    const onBoard = now.workspace.screen === 'board' && now.board.open !== null;
    if (key === 'ToggleGraph' || key === 'ToggleDrawer' || key === 'ShowActivity' || key === 'ShowLog' || key === 'Save') {
      if (!onBoard) return false;
      if (key === 'ToggleGraph') dispatch({ type: 'ui/boardViewToggled' });
      else if (key === 'ToggleDrawer') dispatch({ type: 'ui/boardDrawerToggled' });
      else if (key === 'ShowActivity') dispatch({ type: 'ui/boardDrawerTabSelected', tab: 'activity', fromKey: true });
      else if (key === 'ShowLog') dispatch({ type: 'ui/boardDrawerTabSelected', tab: 'log', fromKey: true });
      else if (now.board.open?.live) dispatch({ type: 'ui/boardSavePressed' });
      return true;
    }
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
      const boardShown = (s: DotworkState) => s.board.open?.path ?? s.board.opening?.path ?? null;
      const boardTitle = (s: DotworkState) => s.board.open?.title ?? s.board.opening?.title ?? null;
      if (
        state.workspace.screen !== before.workspace.screen ||
        state.workspace.openProjectId !== before.workspace.openProjectId ||
        boardShown(state) !== boardShown(before) ||
        boardTitle(state) !== boardTitle(before)
      ) {
        const proj = selectActiveProject(state);
        const onBoard = state.workspace.screen === 'board';
        const named = onBoard ? boardTitle(state) : state.workspace.screen === 'workspace' ? proj?.title : null;
        deps.setTitle?.(named ? `${named} — Dotwork` : 'Dotwork');
        deps.setProjectQuery?.(
          state.workspace.screen === 'workspace' ? state.workspace.openProjectId : null,
        );
        deps.setBoardQuery?.(onBoard ? boardShown(state) : null);
      }
    },
    dispose() {
      stopKey?.();
    },
  };
};
