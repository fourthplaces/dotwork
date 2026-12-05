export type SelectionEvent =
  | { type: 'ui/entitySelected'; entityId: string | null }
  | { type: 'ui/entityHovered'; entityId: string | null }
  | { type: 'ui/entityFocusToggled'; entityId: string }
  | { type: 'ui/entityFocusExited' }
  | { type: 'ui/entityIsolateStarted' }
  | { type: 'ui/entityIsolateEnded' }
  | { type: 'ui/pinSelected'; pinId: string | null }
  | { type: 'ui/draftPinDismissed' }
  | { type: 'ui/scopeBackPressed' }
  | { type: 'ui/escapePressed' };
