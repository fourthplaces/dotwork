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
import { buildEscapeContext, decideEscapeCore, type EscapeDecision } from './designerCore.ts';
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
): DotworkState => {
  // Compute ONE authoritative EscapeDecision against immutable pre-event `state` via Rust
  // `dotwork-designer-core` so every owning reducer stays Wall 8 compliant and a single Escape
  // press never dismisses two layers (e.g., designPopover + activeDockLens).
  const escapeDecision: EscapeDecision | undefined =
    event.type === 'ui/escapePressed' ? decideEscapeCore(buildEscapeContext(state)) : undefined;

  return reducers<DotworkState, DotworkEvent>(
    (draft, ev) => selectionReducer(draft, ev, state, escapeDecision),
    (draft, ev) => workspaceReducer(draft, ev, escapeDecision),
    (draft, ev) => stageReducer(draft, ev, state, escapeDecision),
    (draft, ev) => canvasReducer(draft, ev, state, escapeDecision),
    (draft, ev) => modalsReducer(draft, ev, escapeDecision),
    (draft, ev) => notesReducer(draft, ev, state),
    sourcesReducer,
    designerReducer,
    storeReducer,
    pipelineReducer,
    (draft, ev) => sessionReducer(draft, ev, state, escapeDecision),
  )(state, event);
};
