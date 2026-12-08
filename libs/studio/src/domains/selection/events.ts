import type { NodeRef } from '@dotwork/stage-protocol';
import type { EditingScope } from './state.ts';

export type SelectionEvent =
  | { type: 'ui/entitySelected'; entityId: string | null }
  | { type: 'ui/nodeRefSelected'; ref: NodeRef | null }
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
