import type { DropActionSpec, DropSourceKind } from '@dotwork/stage-protocol';
import type { StudioCapabilities } from '@dotwork/studio';
import type {
  CreatedFromMediaReply,
  OpenedTabInfo,
  SynthesisProgressState,
} from '../ProjectMediaPanels';

export type { CreatedFromMediaReply, SynthesisProgressState };

export type BrowserFile = File;

export type OpenedTab = OpenedTabInfo;

export type NavFilter = 'all' | 'recents' | 'local' | 'archive';

export interface GalleryProjectCard {
  id: string;
  title: string;
  path: string;
  displayDir: string;
  designCount: number;
  sourceCount: number;
  pcCount: number;
  isRecent: boolean;
  isLocal: boolean;
  isArchived: boolean;
  engineBadge: string;
  renderModuleId: string | null;
  previewDataUrl: string | null;
}

export interface AppStarterDescriptor {
  id: string;
  aliases: string[];
  targetId: string;
  label: string;
  shortLabel: string;
  description: string;
  categoryBadge: string;
  entryFile: string;
}

export interface DesktopInfo {
  httpBase: string;
  wsUrl: string;
  mcpUrl: string;
  projectsDir: string;
  capabilities: StudioCapabilities;
  initialOpenPath?: string | null;
  initialDeepLink?: string | null;
  appStarters?: AppStarterDescriptor[];
}

export type ExportFormatId =
  | 'dotwork'
  | 'portable-html'
  | 'pc'
  | 'mov'
  | 'mp4'
  | 'gif'
  | 'sprite-sheet'
  | 'png'
  | 'svg-glyph';

export type ExportLoopKind = 'crossfade' | 'ping-pong' | 'native';

export interface StartedExportReply {
  exportId: string;
  path: string;
  filename: string;
}

export interface ExportFormState {
  format: ExportFormatId;
  duration: number;
  fps: number;
  loopEnabled: boolean;
  loopKind: ExportLoopKind;
  includeControls: boolean;
  glyphThreshold: number;
}

export interface ContextMenuState {
  project: GalleryProjectCard;
  x: number;
  y: number;
}

export interface PendingDropAction {
  sessionId: string;
  filename: string;
  kind: DropSourceKind;
  actions: DropActionSpec[];
}

export interface PipelineRunState {
  sessionId: string;
  label: string;
  stages: string[];
  activeIdx: number;
}

export type ProjectStarterKind =
  | 'blank'
  | 'currents'
  | 'tide'
  | 'specks'
  | 'omono'
  | 'brushwork'
  | (string & {});

export const EXPORT_FORMATS: Array<{
  id: ExportFormatId;
  label: string;
  group: 'Portable' | 'Motion' | 'Still';
  hint: string;
}> = [
  { id: 'dotwork', label: '.dotwork', group: 'Portable', hint: 'Pure-data bundle for Studio & players' },
  { id: 'portable-html', label: 'HTML Page', group: 'Portable', hint: 'Offline single-file WebGL2 page' },
  { id: 'pc', label: '.pc Source', group: 'Portable', hint: 'Paperclip multi-target source file' },
  { id: 'mov', label: 'MOV Video', group: 'Motion', hint: 'QuickTime H.264 fixed-duration clip' },
  { id: 'mp4', label: 'MP4 Video', group: 'Motion', hint: 'Universal web & social video' },
  { id: 'gif', label: 'GIF', group: 'Motion', hint: 'Pure-Rust animated loop' },
  { id: 'sprite-sheet', label: 'Sprite Sheet', group: 'Motion', hint: 'Frame strip PNG for engines & CSS' },
  { id: 'png', label: 'PNG Still', group: 'Still', hint: 'Crisp high-DPI keyframe' },
  { id: 'svg-glyph', label: 'SVG Glyph', group: 'Still', hint: 'Monochrome vector silhouette' },
];
