import type {
  DesignPopoverId,
  PreviewViewport,
  ProjectSummary,
  RightPanelTab,
  StudioDensity,
  StudioTheme,
  WorkspaceAiStandardsConfig,
} from './state.ts';

export type WorkspaceEvent =
  | {
      type: 'ui/appOpened';
      projectId?: string | null;
      projects: ProjectSummary[];
    }
  | { type: 'ui/projectOpened'; projectId: string }
  | { type: 'ui/homePressed' }
  | { type: 'ui/panelToggled'; side: 'left' | 'right' }
  | { type: 'ui/panelResized'; side: 'left' | 'right'; width: number }
  | { type: 'ui/rightTabSelected'; tab: RightPanelTab }
  | { type: 'ui/designPopoverToggled'; popover: DesignPopoverId | null }
  | { type: 'ui/panelsAllToggled' }
  | { type: 'ui/previewToggled'; active?: boolean }
  | { type: 'ui/previewViewportChanged'; viewport: PreviewViewport }
  | { type: 'ui/studioThemeSelected'; theme: StudioTheme }
  | { type: 'ui/studioDensitySelected'; density: StudioDensity }
  | { type: 'workspace/appearanceHydrated'; theme: StudioTheme; density: StudioDensity }
  | { type: 'ui/aiStandardsChanged'; standards: WorkspaceAiStandardsConfig }
  | {
      type: 'workspace/aiStandardsLoaded';
      standards: WorkspaceAiStandardsConfig;
      tomlSnippet?: string | null;
      syncedToDisk?: boolean;
    }
  | { type: 'workspace/aiStandardsLoadFailed' }
  | { type: 'workspace/aiStandardsSaveStarted' }
  | { type: 'workspace/aiStandardsSaved'; tomlSnippet?: string | null; syncedToDisk?: boolean }
  | { type: 'workspace/aiStandardsSaveFailed' }
  | { type: 'ui/textCopied'; text: string }
  | { type: 'ui/focusDirectPromptRequested' }
  | { type: 'ui/newProjectSubmitted'; title: string; imageDataUrl?: string | null };
