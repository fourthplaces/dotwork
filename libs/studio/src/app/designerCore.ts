// Pure synchronous TypeScript wrapper over `dotwork-designer-wasm` (Rust `dotwork-designer-core`).
//
// Initializes synchronously via `initSync` from the generated inline WASM payload so pure
// reducers and Node/Vite/Tauri/Worker callers never face an async boot race.
// Zero side effects, zero DOM, zero StageHost references.

import type { CanvasToolEvent, CanvasToolState, NodeRef } from '@dotwork/stage-protocol';
import {
  decideEscapeJson,
  initSync,
  transitionSelectionJson,
  transitionToolJson,
  validateHitFenceJson,
} from '../../wasm/pkg-designer-core/designer_core_wasm.js';
import { DESIGNER_CORE_WASM_BASE64 } from '../../wasm/pkg-designer-core/designer_core_wasm_inline.js';
import type { DotworkState } from './state.ts';
import type { EditingScope, SelectionState } from '../domains/selection/state.ts';

let wasmInitialized = false;

function decodeBase64ToBytes(b64: string): Uint8Array {
  if (typeof Buffer !== 'undefined') {
    const buf = Buffer.from(b64, 'base64');
    return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
  }
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export function ensureDesignerCoreReady(): void {
  if (wasmInitialized) return;
  const bytes = decodeBase64ToBytes(DESIGNER_CORE_WASM_BASE64);
  initSync({ module: bytes });
  wasmInitialized = true;
}

export type EscapeContext = {
  activeGesture?: boolean;
  modalDoodle?: boolean;
  modalNewProject?: boolean;
  placingComment?: boolean;
  previewMode?: boolean;
  hasDesignPopover?: boolean;
  doodleModeActive?: boolean;
  hasSelectedTimelineItem?: boolean;
  hasActiveDockLens?: boolean;
  hasSelectedStyleMixin?: boolean;
  hasDraftPin?: boolean;
  hasPinSelected?: boolean;
  topScopeIsComponent?: boolean;
  topScopeIsIsolated?: boolean;
  hasFocusedEntity?: boolean;
  selectionCount?: number;
  topComponentVirtIdMatchesSelection?: boolean;
  scopeStackLen?: number;
  followModeActive?: boolean;
};

export type SelectionUnwindAction =
  | 'clearDraftPin'
  | 'clearPinSelection'
  | 'exitComponentIsolation'
  | 'clearFocusedEntity'
  | 'clearMultiSelection'
  | 'selectWorkshopComponentRoot'
  | 'popComponentScope'
  | 'clearSingleSelection'
  | 'popMountScope'
  | 'none';

export type EscapeDecision =
  | { kind: 'cancelActiveGesture' }
  | { kind: 'closeBlockingModal' }
  | { kind: 'exitCommentPlacement' }
  | { kind: 'exitPreviewMode' }
  | { kind: 'closeDesignPopover' }
  | { kind: 'exitDoodleMode' }
  | { kind: 'clearTimelineSelection' }
  | { kind: 'closeDockLens' }
  | { kind: 'clearStyleMixin' }
  | { kind: 'unwindSelection'; action: SelectionUnwindAction }
  | { kind: 'exitFollowMode' }
  | { kind: 'noop' };

export type HitFence = {
  docGeneration: number;
  surfaceId: string;
  gestureGeneration: number;
  layoutRevision: number;
  requestSeq: number;
};

export type CoreMarqueeHit = {
  id: string;
  ref?: NodeRef | null;
};

export type CoreSelectionContext = {
  canonicalAliases?: Record<string, string>;
  componentScopeMembers?: string[] | null;
  validEntityIds?: string[] | null;
  fallbackNodeRefs?: Record<string, NodeRef>;
  inspectedMountArgs?: Record<string, unknown> | null;
};

export type CoreSelectionEvent =
  | { type: 'resetAll' }
  | { type: 'resetActivePath' }
  | { type: 'entityHovered'; entityId: string | null }
  | { type: 'entitySelected'; entityId: string | null; ref?: NodeRef | null; mode?: 'replace' | 'toggle' }
  | { type: 'marqueeStarted'; additive: boolean; hits: CoreMarqueeHit[] }
  | { type: 'marqueeUpdated'; additive: boolean; hits: CoreMarqueeHit[] }
  | { type: 'marqueeCommitted'; additive: boolean; hits: CoreMarqueeHit[] }
  | { type: 'marqueeCancelled' }
  | { type: 'batchSelected'; additive: boolean; hits: CoreMarqueeHit[] }
  | { type: 'entitySelectionRemoved'; entityId: string }
  | { type: 'entityDeleted'; entityId: string }
  | { type: 'canvasSelected' }
  | { type: 'scopePushed'; scope: EditingScope }
  | { type: 'scopePopped' }
  | { type: 'scopeReset'; root?: EditingScope | null }
  | { type: 'scopeRemapped'; idRemap: Record<string, string>; validVirtIds?: string[] | null }
  | { type: 'componentScopeEntered'; root?: EditingScope | null; scope: EditingScope }
  | { type: 'componentScopeViewModeChanged'; viewMode: 'context' | 'isolated' }
  | { type: 'componentVariantToggled'; name: string; exclusiveGroupStates?: string[]; stack?: boolean }
  | { type: 'componentVariantsReset' }
  | { type: 'entityFocusToggled'; entityId: string; preserveSelection?: boolean }
  | { type: 'entityFocusExited' }
  | { type: 'entityIsolateStarted' }
  | { type: 'entityIsolateEnded' }
  | { type: 'draftPinDismissed' }
  | { type: 'unwindOneLayer' };

export type CoreSelectionTransitionResult = {
  state: SelectionState;
  changed: boolean;
  unwindAction?: SelectionUnwindAction;
};

export function buildEscapeContext(state: DotworkState): EscapeContext {
  const sel = state.selection;
  const top = sel.scopeStack[sel.scopeStack.length - 1];
  const selectionCount = sel.entityIds.length > 0 ? sel.entityIds.length : sel.entityId ? 1 : 0;
  return {
    activeGesture: false,
    modalDoodle: Boolean(state.modals.doodle),
    modalNewProject: Boolean(state.modals.newProject),
    placingComment: Boolean(state.canvas.placingComment),
    previewMode: Boolean(state.workspace.previewMode),
    hasDesignPopover: state.workspace.designPopover !== null,
    doodleModeActive: state.session.doodleMode !== 'off',
    hasSelectedTimelineItem: state.stage.selectedTimelineItem !== null,
    hasActiveDockLens: state.stage.activeDockLens !== null,
    hasSelectedStyleMixin: state.stage.selectedStyleMixin !== null,
    hasDraftPin: sel.draftPin !== null,
    hasPinSelected: sel.pinId !== null,
    topScopeIsComponent: top?.kind === 'component',
    topScopeIsIsolated: top?.kind === 'component' && top.viewMode === 'isolated',
    hasFocusedEntity: sel.focusedEntityId !== null,
    selectionCount,
    topComponentVirtIdMatchesSelection: Boolean(
      top?.kind === 'component' && top.componentVirtId && sel.entityId === top.componentVirtId,
    ),
    scopeStackLen: sel.scopeStack.length,
    followModeActive:
      state.session.followMode.kind !== 'off' || state.session.followingPeerId !== null,
  };
}

export function decideEscapeCore(ctx: EscapeContext): EscapeDecision {
  ensureDesignerCoreReady();
  return JSON.parse(decideEscapeJson(JSON.stringify(ctx))) as EscapeDecision;
}

export function transitionSelectionCore(
  current: SelectionState,
  event: CoreSelectionEvent,
  ctx?: CoreSelectionContext,
): CoreSelectionTransitionResult {
  ensureDesignerCoreReady();
  const raw = transitionSelectionJson(
    JSON.stringify(current),
    JSON.stringify(event),
    ctx ? JSON.stringify(ctx) : '',
  );
  return JSON.parse(raw) as CoreSelectionTransitionResult;
}

export function transitionToolCore(
  current: CanvasToolState,
  event: CanvasToolEvent,
): CanvasToolState {
  ensureDesignerCoreReady();
  return JSON.parse(
    transitionToolJson(JSON.stringify(current), JSON.stringify(event)),
  ) as CanvasToolState;
}

export function validateHitFenceCore(expected: HitFence, incoming: HitFence): boolean {
  ensureDesignerCoreReady();
  return validateHitFenceJson(JSON.stringify(expected), JSON.stringify(incoming));
}
