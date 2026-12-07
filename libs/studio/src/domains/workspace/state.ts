import type { EngineSurfaceKind } from '@dotwork/stage-protocol';

export type PipelineVariation = {
  label: string;
  url: string;
};

export type ProjectPipeline = {
  sketch?: string | null;
  illustration?: string | null;
  illustrations?: PipelineVariation[];
  canvas?: boolean;
};

export type ProjectSummary = {
  id: string;
  title: string;
  collectionTitle: string;
  bookId: string | null;
  sceneIndex: number;
  preserveAllScenes?: boolean;
  defaultLook: string;
  isDrawingsOnly?: boolean;
  isCustom?: boolean;
  engine?: 'particle' | 'render-module' | 'html';
  targetId?: string;
  /** Mount surface declared by the engine plugin (`'canvas' | 'dom' | 'remote'`). */
  surfaceKind?: EngineSurfaceKind;
  pcPath?: string;
  renderModuleId?: string;
  engineBadge?: string;
  pipeline: ProjectPipeline;
};

export type DesignPopoverId = 'explore' | 'transition';

export type RightPanelTab = 'design' | 'properties' | 'chat';

export type PreviewViewport = 'fill' | '16:9' | 'desktop' | 'mobile';

export const DEFAULT_SIDEBAR_WIDTH = 280;
export const MIN_SIDEBAR_WIDTH = 220;
export const MAX_SIDEBAR_WIDTH = 480;

export type WorkspaceState = {
  /** `board`: a Dotwork board, look, `.dotwork` or other workspace project from the gallery. */
  screen: 'home' | 'workspace' | 'board';
  projects: ProjectSummary[];
  thumbnails: Record<string, string>;
  openProjectId: string | null;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  leftPanelWidth: number;
  rightPanelWidth: number;
  viewportWidth: number;
  rightPanelTab: RightPanelTab;
  designPopover: DesignPopoverId | null;
  /** Interactive full-canvas Preview mode (Framer / Webflow / playable game mode). */
  previewMode: boolean;
  previewViewport: PreviewViewport;
  /** Saved panel visibility before entering Preview mode so exiting restores layout cleanly. */
  prePreviewPanels: { left: boolean; right: boolean } | null;
  now: string | null;
};

export const initialWorkspaceState: WorkspaceState = {
  screen: 'home',
  projects: [],
  thumbnails: {},
  openProjectId: null,
  leftPanelOpen: true,
  rightPanelOpen: true,
  leftPanelWidth: DEFAULT_SIDEBAR_WIDTH,
  rightPanelWidth: DEFAULT_SIDEBAR_WIDTH,
  viewportWidth: 1280,
  rightPanelTab: 'design',
  designPopover: null,
  previewMode: false,
  previewViewport: 'fill',
  prePreviewPanels: null,
  now: null,
};
