import type { NodeRef, Point } from '@dotwork/stage-protocol';
import type { EditingScope } from './state.ts';

export type SelectionMode = 'replace' | 'toggle';

export type MarqueeResolvedHit = {
  id: string;
  ref?: NodeRef | null;
};

export type MarqueeGesturePayload = {
  start: Point;
  current: Point;
  additive: boolean;
  deep: boolean;
  /** Engine-owned hits resolved via `StageInteractionHost.hitTestBox` (when supported by the active engine). */
  resolvedHits?: readonly MarqueeResolvedHit[];
};

export type SelectionEvent =
  | { type: 'ui/entitySelected'; entityId: string | null; ref?: NodeRef | null; mode?: SelectionMode }
  | ({ type: 'ui/marqueeStarted' } & MarqueeGesturePayload)
  | ({ type: 'ui/marqueeUpdated' } & MarqueeGesturePayload)
  | ({ type: 'ui/marqueeCommitted' } & MarqueeGesturePayload)
  | { type: 'ui/marqueeCancelled' }
  | { type: 'ui/selectAllRequested' }
  | { type: 'ui/entitySelectionRemoved'; entityId: string }
  | { type: 'ui/scopePushed'; scope: EditingScope }
  | { type: 'ui/scopePopped' }
  | { type: 'ui/scopeReset'; root?: EditingScope }
  | { type: 'ui/scopeRemapped'; idRemap: Record<string, string>; validVirtIds?: string[] }
  | { type: 'ui/componentScopeEntered'; root?: EditingScope; scope: EditingScope }
  | { type: 'ui/componentScopeViewModeChanged'; viewMode: 'context' | 'isolated' }
  | {
      type: 'ui/componentVariantToggled';
      name: string;
      exclusiveGroupStates?: string[];
      stack?: boolean;
    }
  | { type: 'ui/componentVariantsReset' }
  | { type: 'ui/entityHovered'; entityId: string | null }
  | { type: 'ui/entityFocusToggled'; entityId: string; preserveSelection?: boolean }
  | { type: 'ui/entityFocusExited' }
  | { type: 'ui/entityIsolateStarted' }
  | { type: 'ui/entityIsolateEnded' }
  | { type: 'ui/pinSelected'; pinId: string | null }
  | { type: 'ui/draftPinDismissed' }
  | { type: 'ui/scopeBackPressed' }
  | { type: 'ui/escapePressed' };
