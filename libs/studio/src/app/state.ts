// Canonical Dotwork Studio state: composed from each domain's owned slice.
// Each top-level key is written ONLY by its owning domain's reducer.

import { initialWorkspaceState, type WorkspaceState } from '../domains/workspace/state.ts';
import { initialStageState, type StageState } from '../domains/stage/state.ts';
import { initialCanvasState, type CanvasState } from '../domains/canvas/state.ts';
import { initialSelectionState, type SelectionState } from '../domains/selection/state.ts';
import { initialNotesState, type NotesState } from '../domains/notes/state.ts';
import { initialSourcesState, type SourcesState } from '../domains/sources/state.ts';
import { initialDesignerState, type DesignerState } from '../domains/designer/state.ts';
import { initialStoreState, type StoreState } from '../domains/store/state.ts';
import { initialModalsState, type ModalsState } from '../domains/modals/state.ts';
import { initialPipelineState, type PipelineState } from '../domains/pipeline/state.ts';
import { initialBoardState, type BoardState } from '../domains/board/state.ts';
import { initialSessionState, type SessionSliceState } from '../domains/session/state.ts';

export type DotworkState = {
  workspace: WorkspaceState;
  stage: StageState;
  canvas: CanvasState;
  selection: SelectionState;
  notes: NotesState;
  sources: SourcesState;
  designer: DesignerState;
  store: StoreState;
  modals: ModalsState;
  pipeline: PipelineState;
  board: BoardState;
  session: SessionSliceState;
};

export const initialState: DotworkState = {
  workspace: initialWorkspaceState,
  stage: initialStageState,
  canvas: initialCanvasState,
  selection: initialSelectionState,
  notes: initialNotesState,
  sources: initialSourcesState,
  designer: initialDesignerState,
  store: initialStoreState,
  modals: initialModalsState,
  pipeline: initialPipelineState,
  board: initialBoardState,
  session: initialSessionState,
};
