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
  readonly section: ProjectDrawerSection;
  readonly sources: readonly ProjectSourceItem[];
  readonly suggestions: StyleSuggestionSet | null;
  readonly pcEntries: readonly PcEntrypoint[];
  readonly pcFiles: Readonly<Record<string, string>>;
  readonly pcIndex: PcIndexSummary | null;
  readonly activePcPath: string;
  readonly pcDraft: string;
  readonly pcDirty: boolean;
  readonly pcDiagnostics: readonly PcDiagnostic[];
  readonly messages: readonly ConversationMessage[];
  readonly historyEntries: readonly HistoryCheckpointItem[];
  readonly historyCursor: number;
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly noteText: string;
  readonly busy: boolean;
  readonly htmlSurfaceMounted: boolean;
  readonly htmlRects: Readonly<Record<string, NodeRect>>;
  readonly htmlVariants: Readonly<Record<string, boolean>>;
  readonly htmlVariantNames: readonly string[];
  readonly htmlPatchCount: number;
};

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
  | { type: 'ui/historyActionRequested'; action: 'undo' | 'redo' | 'restore'; checkpointId?: string };

export function selectActivePcTarget(state: ProjectDrawerState): string {
  return state.pcEntries.find((e) => e.path === state.activePcPath)?.target ?? 'any';
}
