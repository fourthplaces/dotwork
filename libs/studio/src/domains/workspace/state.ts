import type { DropSource, EngineSurfaceKind } from '@dotwork/stage-protocol';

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
  engine?: 'particle' | 'render-module' | 'html' | 'custom';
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

export type StudioTheme = 'dark' | 'light' | 'atelier';
export type StudioDensity = 'default' | 'compact';

export type WorkspaceContrastPolicy = 'off' | 'wcag-aa' | 'wcag-aa+apca' | 'apca' | 'wcag-aaa';
export type WorkspaceAiStandardsPosture = 'freeform' | 'crafted' | 'strict';

export interface WorkspaceAiStandardsConfig {
  posture: WorkspaceAiStandardsPosture;
  readability: WorkspaceContrastPolicy;
  mediaScrims: boolean;
  focusErgonomics: boolean;
  opticalCraft: boolean;
  tokensAndRestraint: boolean;
  rtlAndStress: boolean;
}

export interface WorkspaceAiStandardsState {
  config: WorkspaceAiStandardsConfig;
  tomlSnippet: string | null;
  saving: boolean;
  syncedToDisk: boolean;
}

export const DEFAULT_WORKSPACE_AI_STANDARDS: WorkspaceAiStandardsConfig = {
  posture: 'crafted',
  readability: 'wcag-aa+apca',
  mediaScrims: true,
  focusErgonomics: true,
  opticalCraft: false,
  tokensAndRestraint: true,
  rtlAndStress: false,
};

/** Pure serializer for `[paperclip.lint]` `dotwork.toml` preview (matches `@dotwork/ui` model). */
export function formatWorkspaceStandardsToml(cfg: WorkspaceAiStandardsConfig): string {
  const preset =
    cfg.posture === 'freeform'
      ? 'relaxed'
      : cfg.posture === 'strict'
        ? 'strict'
        : 'recommended';
  const lines = [
    '[paperclip.lint]',
    `preset = "${preset}"`,
    `contrast_policy = "${cfg.readability}"`,
  ];
  if (cfg.readability === 'off') lines.push('check_wcag_contrast = false');
  if (cfg.rtlAndStress) lines.push('require_logical_properties = true');
  const rules: string[] = [];
  if (!cfg.mediaScrims && cfg.readability !== 'off') {
    rules.push('"a11y-rendered-contrast" = "off"');
  }
  if (!cfg.focusErgonomics) {
    rules.push('"html-focus-visible" = "off"');
    rules.push('"a11y-focus-ring-visible" = "off"');
  }
  if (cfg.opticalCraft) {
    rules.push('"optical-concentric-radius" = "warn"');
  }
  if (cfg.tokensAndRestraint) {
    rules.push('"taste-no-emoji-icons" = "warn"');
  } else {
    rules.push('"no-magic-color" = "off"');
  }
  if (rules.length > 0) {
    lines.push('', '[paperclip.lint.rules]', ...rules);
  }
  return lines.join('\n');
}

export const DEFAULT_SIDEBAR_WIDTH = 280;
export const MIN_SIDEBAR_WIDTH = 220;
export const MAX_SIDEBAR_WIDTH = 480;

export type WorkspaceState = {
  screen: 'home' | 'workspace';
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
  studioTheme: StudioTheme;
  studioDensity: StudioDensity;
  aiStandards: WorkspaceAiStandardsState;
  directPromptFocusNonce: number;
  now: string | null;
  isFileDragging: boolean;
  activeDragSource: DropSource | null;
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
  studioTheme: 'dark',
  studioDensity: 'default',
  aiStandards: {
    config: DEFAULT_WORKSPACE_AI_STANDARDS,
    tomlSnippet: null,
    saving: false,
    syncedToDisk: false,
  },
  directPromptFocusNonce: 0,
  now: null,
  isFileDragging: false,
  activeDragSource: null,
};
