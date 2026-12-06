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
  /** Mount surface declared by the engine plugin (`'canvas'` vs `'dom'`). */
  surfaceKind?: 'canvas' | 'dom';
  pcPath?: string;
  renderModuleId?: string;
  engineBadge?: string;
  pipeline: ProjectPipeline;
};

export type DesignPopoverId = 'explore' | 'transition';

export type WorkspaceState = {
  /** `board`: a Dotwork board, look, `.dotwork` or other workspace project from the gallery. */
  screen: 'home' | 'workspace' | 'board';
  projects: ProjectSummary[];
  thumbnails: Record<string, string>;
  openProjectId: string | null;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  viewportWidth: number;
  rightPanelTab: 'chat' | 'design';
  designPopover: DesignPopoverId | null;
  now: string | null;
};

export const initialWorkspaceState: WorkspaceState = {
  screen: 'home',
  projects: [],
  thumbnails: {},
  openProjectId: null,
  leftPanelOpen: true,
  rightPanelOpen: true,
  viewportWidth: 1280,
  rightPanelTab: 'design',
  designPopover: null,
  now: null,
};
