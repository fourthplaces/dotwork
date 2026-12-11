// Composes every domain reducer into one pure root reducer.
// Order note: selection runs before canvas before modals so `ui/escapePressed`
// unwinds strictly one layer per keypress without cross-slice writes.
//
// Pure composition only — zero domain logic lives here. Passing the plain immutable
// `state` alongside the Immer `draft` lets domain reducers structurally share incoming
// snapshots (`assignReconciled`) directly against plain state with zero Proxy overhead
// and zero private Immer internals.

import { reducers } from '@fourthplaces/machine';
import type { Reducer, Stamped } from '@fourthplaces/machine';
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
import { sessionReducer } from '../domains/session/reducer.ts';

export const rootReducer: Reducer<DotworkState, DotworkEvent> = (
  state: DotworkState,
  event: Stamped<DotworkEvent>,
): DotworkState =>
  reducers<DotworkState, DotworkEvent>(
    selectionReducer,
    workspaceReducer,
    (draft, ev) => stageReducer(draft, ev, state),
    (draft, ev) => canvasReducer(draft, ev, state),
    modalsReducer,
    (draft, ev) => notesReducer(draft, ev, state),
    sourcesReducer,
    designerReducer,
    storeReducer,
    pipelineReducer,
    (draft, ev) => sessionReducer(draft, ev, state),
  )(state, event);
