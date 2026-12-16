import type { NodeRect } from '@dotwork/stage-protocol';
import type {
  ConversationMessage,
  HistoryCheckpointItem,
  PcDiagnostic,
  PcEntrypoint,
  PcIndexSummary,
  ProjectSourceItem,
  SourceRole,
  StyleSuggestionSet,
} from '../ProjectMediaPanels.tsx';

export type ProjectDrawerSection = 'sources' | 'pc' | 'log';

export type ProjectDrawerState = {
  section: ProjectDrawerSection;
  sources: ProjectSourceItem[];
  suggestions: StyleSuggestionSet | null;
  pcEntries: PcEntrypoint[];
  pcFiles: Record<string, string>;
  pcIndex: PcIndexSummary | null;
  activePcPath: string;
  pcDraft: string;
  pcDirty: boolean;
  pcDiagnostics: PcDiagnostic[];
  messages: ConversationMessage[];
  historyEntries: HistoryCheckpointItem[];
  historyCursor: number;
  canUndo: boolean;
  canRedo: boolean;
  noteText: string;
  busy: boolean;
  htmlSurfaceMounted: boolean;
  htmlRects: Record<string, NodeRect>;
  htmlVariants: Record<string, boolean>;
  htmlVariantNames: string[];
  htmlPatchCount: number;
};

export const INITIAL_PROJECT_DRAWER_STATE: ProjectDrawerState = {
  section: 'sources',
  sources: [],
  suggestions: null,
  pcEntries: [],
  pcFiles: {},
  pcIndex: null,
  activePcPath: '',
  pcDraft: '',
  pcDirty: false,
  pcDiagnostics: [],
  messages: [],
  historyEntries: [],
  historyCursor: 0,
  canUndo: false,
  canRedo: false,
  noteText: '',
  busy: false,
  htmlSurfaceMounted: false,
  htmlRects: {},
  htmlVariants: {},
  htmlVariantNames: [],
  htmlPatchCount: 0,
};

export type ProjectDrawerHostCommand = ProjectDrawerEvent;
export type ProjectDrawerEvent =
  | { type: 'ui/sectionSelected'; section: ProjectDrawerSection }
  | { type: 'ui/pcFileSelected'; path: string }
  | { type: 'ui/pcDraftEdited'; draft: string }
  | { type: 'ui/noteEdited'; text: string }
  | { type: 'ui/htmlVariantToggled'; name: string }
  | { type: 'ui/htmlSurfaceChanged'; mounted: boolean }
  | { type: 'ui/refreshRequested' }
  | { type: 'ui/addMediaRequested' }
  | { type: 'ui/roleChangeRequested'; sourceId: string; role: SourceRole }
  | { type: 'ui/pcSaveRequested' }
  | { type: 'ui/noteSubmitted' }
  | { type: 'ui/createCanvasRequested'; target: string }
  | { type: 'ui/applyStyleRequested'; styleId: string }
  | { type: 'ui/historyActionRequested'; action: 'undo' | 'redo' | 'restore'; checkpointId?: string }
  | { type: 'drawer/busyChanged'; busy: boolean }
  | {
      type: 'drawer/loaded';
      sources?: ProjectSourceItem[];
      suggestions?: StyleSuggestionSet | null;
      pcEntries?: PcEntrypoint[];
      pcFiles?: Record<string, string>;
      pcIndex?: PcIndexSummary | null;
      messages?: ConversationMessage[];
      history?: {
        entries: HistoryCheckpointItem[];
        cursor: number;
        canUndo: boolean;
        canRedo: boolean;
      };
    }
  | { type: 'drawer/pcSaved'; diagnostics: PcDiagnostic[]; patchesApplied: number }
  | {
      type: 'drawer/pcCanvasCreated';
      path: string;
      content: string;
      diagnostics: PcDiagnostic[];
    }
  | { type: 'drawer/noteAppended' }
  | {
      type: 'drawer/htmlCompiled';
      variantNames: string[];
      diagnostics?: PcDiagnostic[];
    }
  | { type: 'drawer/htmlRectsUpdated'; rects: Record<string, NodeRect> };

export function selectActivePcTarget(state: ProjectDrawerState): string {
  return state.pcEntries.find((e) => e.path === state.activePcPath)?.target ?? 'any';
}
