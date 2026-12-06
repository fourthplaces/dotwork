// Composes every domain reducer into one pure root reducer.
// Order note: selection runs before canvas before modals so `ui/escapePressed`
// unwinds strictly one layer per keypress without cross-slice writes.

import { reducers } from '@fourthplaces/machine';
import type { DotworkState } from './state.ts';
import type { DotworkEvent } from './events.ts';
import { workspaceReducer } from '../domains/workspace/reducer.ts';
import { stageReducer } from '../domains/stage/reducer.ts';
import { selectionReducer } from '../domains/selection/reducer.ts';
import { canvasReducer } from '../domains/canvas/reducer.ts';
import { modalsReducer } from '../domains/modals/reducer.ts';
import { notesReducer } from '../domains/notes/reducer.ts';
import { sourcesReducer } from '../domains/sources/reducer.ts';
import { designerReducer } from '../domains/designer/reducer.ts';
import { storeReducer } from '../domains/store/reducer.ts';
import { pipelineReducer } from '../domains/pipeline/reducer.ts';
import { boardReducer } from '../domains/board/reducer.ts';
import { sessionReducer } from '../domains/session/reducer.ts';

export const rootReducer = reducers<DotworkState, DotworkEvent>(
  selectionReducer,
  workspaceReducer,
  stageReducer,
  canvasReducer,
  modalsReducer,
  notesReducer,
  sourcesReducer,
  designerReducer,
  storeReducer,
  pipelineReducer,
  sessionReducer,
  // Last, so a resize or panel change is already in canvas/workspace when the board refits.
  boardReducer,
);
