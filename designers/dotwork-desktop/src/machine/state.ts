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
  info: DesktopInfo | null;
  projects: GalleryProjectCard[];
  tabs: OpenedTab[];
  activeTabId: string;
  navFilter: NavFilter;
  search: string;
  contextMenu: ContextMenuState | null;
  dirtyByTab: Record<string, boolean>;
  rightTabByTab: Record<string, 'design' | 'properties' | 'chat'>;
  customPluginsBySession: Record<string, RenderEnginePlugin[]>;
  exportOpen: boolean;
  exportForm: ExportFormState;
  exportJob: StudioExportProgress | null;
  projectDrawerOpen: boolean;
  drawerRefreshToken: number;
  ingestingMedia: { label: string } | null;
  pendingMedia: CreatedFromMediaReply | null;
  synthesisProgress: SynthesisProgressState | null;
  mediaBusy: boolean;
  pendingDropAction: PendingDropAction | null;
  pipelineRun: PipelineRunState | null;
  draggingOverGallery: boolean;
  draggingOverBlank: boolean;
  notice: string | null;
  error: string | null;
}

export const initialDesktopState: DesktopState = {
  info: null,
  projects: [],
  tabs: [],
  activeTabId: 'home',
  navFilter: 'all',
  search: '',
  contextMenu: null,
  dirtyByTab: {},
  rightTabByTab: {},
  customPluginsBySession: {},
  exportOpen: false,
  exportForm: {
    format: 'portable-html',
    duration: 3,
    fps: 24,
    loopEnabled: true,
    loopKind: 'crossfade',
    includeControls: true,
    glyphThreshold: 0.45,
  },
  exportJob: null,
  projectDrawerOpen: false,
  drawerRefreshToken: 0,
  ingestingMedia: null,
  pendingMedia: null,
  synthesisProgress: null,
  mediaBusy: false,
  pendingDropAction: null,
  pipelineRun: null,
  draggingOverGallery: false,
  draggingOverBlank: false,
  notice: null,
  error: null,
};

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
