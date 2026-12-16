import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import type { StudioExportProgress } from '@dotwork/studio';
import type {
  ContextMenuState,
  CreatedFromMediaReply,
  DesktopInfo,
  ExportFormState,
  GalleryProjectCard,
  NavFilter,
  OpenedTab,
  PendingDropAction,
  PipelineRunState,
  SynthesisProgressState,
} from './types';

export interface DesktopState {
  readonly info: DesktopInfo | null;
  readonly projects: readonly GalleryProjectCard[];
  readonly tabs: readonly OpenedTab[];
  readonly activeTabId: string;
  readonly navFilter: NavFilter;
  readonly search: string;
  readonly contextMenu: ContextMenuState | null;
  readonly dirtyByTab: Readonly<Record<string, boolean>>;
  readonly rightTabByTab: Readonly<Record<string, 'design' | 'properties' | 'chat'>>;
  readonly customPluginsBySession: Readonly<Record<string, readonly RenderEnginePlugin[]>>;
  readonly exportOpen: boolean;
  readonly exportForm: ExportFormState;
  readonly exportJob: StudioExportProgress | null;
  readonly projectDrawerOpen: boolean;
  readonly drawerRefreshToken: number;
  readonly ingestingMedia: { readonly label: string } | null;
  readonly pendingMedia: CreatedFromMediaReply | null;
  readonly synthesisProgress: SynthesisProgressState | null;
  readonly mediaBusy: boolean;
  readonly pendingDropAction: PendingDropAction | null;
  readonly pipelineRun: PipelineRunState | null;
  readonly draggingOverGallery: boolean;
  readonly draggingOverBlank: boolean;
  readonly notice: string | null;
  readonly error: string | null;
}

export const selectActiveTab = (s: DesktopState): OpenedTab | null =>
  s.tabs.find((t) => t.sessionId === s.activeTabId) ?? null;

export const selectActiveProjects = (s: DesktopState): GalleryProjectCard[] =>
  s.projects.filter((p) => !p.isArchived);

export const selectArchivedProjects = (s: DesktopState): GalleryProjectCard[] =>
  s.projects.filter((p) => p.isArchived);

export const selectFilteredProjects = (s: DesktopState): GalleryProjectCard[] => {
  const q = s.search.trim().toLowerCase();
  const pool = s.navFilter === 'archive' ? selectArchivedProjects(s) : selectActiveProjects(s);
  return pool.filter((p) => {
    if (s.navFilter === 'recents' && !p.isRecent) return false;
    if (s.navFilter === 'local' && !p.isLocal) return false;
    if (!q) return true;
    return p.title.toLowerCase().includes(q) || p.path.toLowerCase().includes(q);
  });
};

export const selectExportRunning = (s: DesktopState): boolean =>
  Boolean(s.exportJob && s.exportJob.phase !== 'done' && s.exportJob.phase !== 'error');
