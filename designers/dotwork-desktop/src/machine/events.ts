import type { DropActionSpec } from '@dotwork/stage-protocol';
import type {
  ExportDotworkResult,
  StudioExportProgress,
  StudioSessionSnapshot,
} from '@dotwork/studio';
import type {
  ContextMenuState,
  ExportFormState,
  GalleryProjectCard,
  NavFilter,
  OpenedTab,
  ProjectStarterKind,
} from './types';

export type DesktopEvent =
  // Lifecycle & navigation intents
  | { type: 'ui/booted' }
  | { type: 'ui/galleryRefreshRequested' }
  | { type: 'ui/tabSelected'; tabId: string }
  | { type: 'ui/tabCloseRequested'; sessionId: string }
  | { type: 'ui/navFilterSelected'; filter: NavFilter }
  | { type: 'ui/searchChanged'; query: string }
  | { type: 'ui/contextMenuOpened'; menu: ContextMenuState }
  | { type: 'ui/contextMenuClosed' }
  | { type: 'ui/projectDrawerToggled'; open?: boolean }
  | { type: 'ui/exportPopoverToggled'; open?: boolean }
  | { type: 'ui/exportFormUpdated'; patch: Partial<ExportFormState> }
  | { type: 'ui/exportJobDismissed' }
  | { type: 'ui/dragStateChanged'; target: 'gallery' | 'blank'; dragging: boolean }
  // Project / File commands
  | { type: 'ui/projectOpenRequested'; path: string }
  | { type: 'ui/openFromDiskRequested' }
  | { type: 'ui/importDotworkRequested' }
  | { type: 'ui/projectCreateRequested'; title: string; starter: ProjectStarterKind }
  | { type: 'ui/createFromMediaDialogRequested' }
  | { type: 'ui/droppedDotworkReceived'; file: File }
  | { type: 'ui/droppedMediaReceived'; files: File[] }
  | { type: 'ui/tabFilesDropped'; tab: OpenedTab; files: File[] }
  | { type: 'ui/tabMediaPickRequested'; tab: OpenedTab }
  | { type: 'ui/tabSaveRequested'; tab: OpenedTab }
  | { type: 'ui/tabTargetSwitchRequested'; tab: OpenedTab; targetId: string }
  | { type: 'ui/archiveProjectRequested'; project: GalleryProjectCard }
  | { type: 'ui/restoreProjectRequested'; project: GalleryProjectCard }
  | { type: 'ui/deleteProjectPermanentRequested'; project: GalleryProjectCard }
  | { type: 'ui/emptyArchiveRequested' }
  | { type: 'ui/revealInFinderRequested'; path: string }
  // Media style picker & drop action prompts
  | { type: 'ui/pendingStyleApplyRequested'; styleId: string; artDirection?: string }
  | { type: 'ui/pendingMediaClosed' }
  | { type: 'ui/dropActionExecuted'; tab: OpenedTab; action: DropActionSpec }
  | { type: 'ui/dropActionDismissed' }
  // Export commands
  | { type: 'ui/exportRunRequested' }
  | { type: 'ui/dotworkBundleExported'; result: ExportDotworkResult }
  // Studio -> Desktop callbacks
  | { type: 'ui/tabDirtyMarked'; sessionId: string }
  | { type: 'ui/tabRightTabChanged'; sessionId: string; tab: 'design' | 'properties' | 'chat' }
  | {
      type: 'ui/sessionMutated';
      tab: OpenedTab;
      snapshot: StudioSessionSnapshot;
      reason: 'resynthesized' | 'restored' | 'turn';
    }
  | { type: 'ui/tabStyleApplied'; updated: OpenedTab }
  | { type: 'ui/tabReloadRequested'; sessionId: string }
  | { type: 'ui/exportProgressReported'; progress: StudioExportProgress }
  | { type: 'ui/noticeReported'; text: string }
  | { type: 'ui/errorReported'; text: string };
