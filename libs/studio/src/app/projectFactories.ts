import { HTML_ENGINE_CAPABILITIES } from '@dotwork/html-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import { skinEnginePlugin, STARTER_RENDER_PROJECTS } from '@dotwork/render-host';
import type { DropSource, EngineSurfaceKind, StageHost } from '@dotwork/stage-protocol';
import type { ProjectSummary } from '../domains/workspace/state.ts';

export type StudioShellState = {
  isDragging: boolean;
  shortcutsOpen: boolean;
  activeHost: StageHost | null;
  activeDragSource: DropSource | null;
  focusFilesSearchNonce: number;
  directPromptFocusNonce: number;
  machineBump: number;
};

export type StudioShellAction =
  | { type: 'setDragging'; dragging: boolean }
  | { type: 'setShortcutsOpen'; open: boolean }
  | { type: 'toggleShortcuts' }
  | { type: 'setActiveHost'; host: StageHost | null }
  | { type: 'setActiveDragSource'; source: DropSource | null }
  | { type: 'bumpFocusFilesSearch' }
  | { type: 'bumpDirectPromptFocus' }
  | { type: 'bumpMachine' };

export const INITIAL_STUDIO_SHELL: StudioShellState = {
  isDragging: false,
  shortcutsOpen: false,
  activeHost: null,
  activeDragSource: null,
  focusFilesSearchNonce: 0,
  directPromptFocusNonce: 0,
  machineBump: 0,
};

export function studioShellReducer(
  state: StudioShellState,
  action: StudioShellAction,
): StudioShellState {
  switch (action.type) {
    case 'setDragging':
      return state.isDragging === action.dragging ? state : { ...state, isDragging: action.dragging };
    case 'setShortcutsOpen':
      return state.shortcutsOpen === action.open
        ? state
        : { ...state, shortcutsOpen: action.open };
    case 'toggleShortcuts':
      return { ...state, shortcutsOpen: !state.shortcutsOpen };
    case 'setActiveHost':
      return state.activeHost === action.host ? state : { ...state, activeHost: action.host };
    case 'setActiveDragSource':
      return state.activeDragSource === action.source
        ? state
        : { ...state, activeDragSource: action.source };
    case 'bumpFocusFilesSearch':
      return { ...state, focusFilesSearchNonce: state.focusFilesSearchNonce + 1 };
    case 'bumpDirectPromptFocus':
      return { ...state, directPromptFocusNonce: state.directPromptFocusNonce + 1 };
    case 'bumpMachine':
      return { ...state, machineBump: state.machineBump + 1 };
  }
}

/** Public project descriptor accepted by `<DotworkStudio />`. */
export type StudioProject = ProjectSummary;

/** Create a WGSL/Render-Module project descriptor for `<DotworkStudio />` without touching internal fields. */
export function createRenderProject(options: {
  id: string;
  title: string;
  renderModuleId: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  const starter = STARTER_RENDER_PROJECTS.find((s) => s.moduleId === options.renderModuleId);
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? starter?.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'render-module',
    targetId: skinEnginePlugin.targetId,
    surfaceKind: skinEnginePlugin.capabilities.surfaceKind ?? 'canvas',
    renderModuleId: options.renderModuleId,
    engineBadge: options.badge ?? starter?.badge ?? skinEnginePlugin.capabilities.categoryLabel ?? 'Skin',
    pipeline: { canvas: true },
  };
}

/** Create a Brushwork/particle project descriptor for `<DotworkStudio />` without touching internal fields. */
export function createBrushworkProject(options: {
  id: string;
  title: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'particle',
    targetId: brushworkEnginePlugin.targetId,
    surfaceKind: brushworkEnginePlugin.capabilities.surfaceKind ?? 'canvas',
    engineBadge: options.badge ?? brushworkEnginePlugin.capabilities.categoryLabel ?? 'Brushwork',
    pipeline: { canvas: true },
  };
}

/** Create a Paperclip `target html` project descriptor for `<DotworkStudio />` with live Shadow DOM patching. */
export function createHtmlProject(options: {
  id: string;
  title: string;
  pcPath?: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'html',
    targetId: HTML_ENGINE_CAPABILITIES.targetId,
    surfaceKind: HTML_ENGINE_CAPABILITIES.surfaceKind ?? 'dom',
    pcPath: options.pcPath ?? HTML_ENGINE_CAPABILITIES.defaultEntryFile ?? 'card.pc',
    engineBadge: options.badge ?? HTML_ENGINE_CAPABILITIES.categoryLabel ?? 'HTML',
    pipeline: { canvas: true },
  };
}

/** Create an engine-agnostic project descriptor from any registered target's declarative capabilities. */
export function createTargetProject(options: {
  id: string;
  title: string;
  targetId: string;
  surfaceKind?: EngineSurfaceKind;
  pcPath?: string;
  renderModuleId?: string | null;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  const surfaceKind = options.surfaceKind ?? 'dom';
  const isCustomEngine = surfaceKind !== 'dom' && !options.renderModuleId;
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    ...(isCustomEngine ? { isCustom: true } : {}),
    engine: surfaceKind === 'dom' ? 'html' : options.renderModuleId ? 'render-module' : 'custom',
    targetId: options.targetId,
    surfaceKind,
    ...(options.pcPath ? { pcPath: options.pcPath } : {}),
    ...(options.renderModuleId ? { renderModuleId: options.renderModuleId } : {}),
    engineBadge: options.badge ?? options.targetId,
    pipeline: { canvas: true },
  };
}
