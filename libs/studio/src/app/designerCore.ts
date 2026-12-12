// Pure synchronous TypeScript wrapper over `dotwork-designer-wasm` (Rust `dotwork-designer-core`).
//
// Initializes synchronously via `initSync` from the generated inline WASM payload so pure
// reducers and Node/Vite/Tauri/Worker callers never face an async boot race.
// Zero side effects, zero DOM, zero StageHost references.

import type {
  CanvasToolEvent,
  CanvasToolState,
  EngineControlSpec,
  NodeRef,
  StartExplorationRequest,
} from '@dotwork/stage-protocol';
import {
  buildExplorationStartRequestJson,
  decideEscapeJson,
  formatShortcutLabel as formatShortcutLabelWasm,
  initSync,
  searchQuickFindJson,
  selectExplorationControlsJson,
  transitionEditSessionJson,
  transitionExplorationJson,
  transitionKeymapJson,
  transitionSelectionJson,
  transitionToolJson,
  transitionWorkspaceJson,
  validateHitFenceJson,
} from '../../wasm/pkg-designer-core/designer_core_wasm_sync.js';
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
  shortcutsOpen?: boolean;
  historyActive?: boolean;
  historyPrepared?: boolean;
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
  | { kind: 'closeShortcutsModal' }
  | { kind: 'dismissHistoryPrepared' }
  | { kind: 'exitHistoryMode' }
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

export type ShellEscapeFlags = {
  shortcutsOpen?: boolean;
  historyActive?: boolean;
  historyPrepared?: boolean;
};

export function buildEscapeContext(
  state: DotworkState,
  shell?: ShellEscapeFlags,
): EscapeContext {
  const sel = state.selection;
  const top = sel.scopeStack[sel.scopeStack.length - 1];
  const selectionCount = sel.entityIds.length > 0 ? sel.entityIds.length : sel.entityId ? 1 : 0;
  return {
    activeGesture: false,
    shortcutsOpen: Boolean(shell?.shortcutsOpen),
    historyActive: Boolean(shell?.historyActive),
    historyPrepared: Boolean(shell?.historyPrepared),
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

// --- Phase 2A: Portable EditSession ---

export type ActiveEditSession = {
  editId: string;
  txGroupId: string;
  docGeneration: number;
  surfaceId: string;
  target: NodeRef;
  originValues: Record<string, unknown>;
  previewValues: Record<string, unknown>;
  previewCount: number;
  dirty: boolean;
};

export type EditSessionState = {
  active: ActiveEditSession | null;
  nextSeq: number;
};

export type EditSessionEvent =
  | {
      type: 'begin';
      docGeneration: number;
      surfaceId: string;
      target: NodeRef;
      originValues?: Record<string, unknown>;
      txGroupId?: string | null;
    }
  | {
      type: 'preview';
      editId: string;
      docGeneration: number;
      values: Record<string, unknown>;
    }
  | {
      type: 'commit';
      editId: string;
      docGeneration: number;
    }
  | {
      type: 'cancel';
      editId?: string | null;
    }
  | {
      type: 'documentChanged';
      docGeneration: number;
    }
  | {
      type: 'targetDeleted';
      targetId: string;
    };

export type EditSessionEffect =
  | {
      kind: 'applyHostOverride';
      editId: string;
      surfaceId: string;
      target: NodeRef;
      values: Record<string, unknown>;
    }
  | {
      kind: 'revertHostOverride';
      editId: string;
      surfaceId: string;
      target: NodeRef;
    }
  | {
      kind: 'releaseHostOverride';
      editId: string;
      surfaceId: string;
      target: NodeRef;
    }
  | {
      kind: 'commitWorkspaceTransaction';
      editId: string;
      txGroupId: string;
      docGeneration: number;
      surfaceId: string;
      target: NodeRef;
      originValues: Record<string, unknown>;
      committedValues: Record<string, unknown>;
    };

export type EditSessionTransitionResult = {
  state: EditSessionState;
  changed: boolean;
  effects: EditSessionEffect[];
};

export function createInitialEditSessionState(): EditSessionState {
  return { active: null, nextSeq: 0 };
}

export function transitionEditSessionCore(
  current: EditSessionState,
  event: EditSessionEvent,
): EditSessionTransitionResult {
  ensureDesignerCoreReady();
  return JSON.parse(
    transitionEditSessionJson(JSON.stringify(current), JSON.stringify(event)),
  ) as EditSessionTransitionResult;
}

// --- Phase 2B: Portable Command Eligibility, Keymap & QuickFind ---

export type CoreCommandWhen =
  | 'global'
  | 'workspace'
  | 'canvas'
  | 'selection.entity'
  | 'panel.chat'
  | 'panel.design';

export type CoreCommandEnv = {
  inWorkspace?: boolean;
  inPreview?: boolean;
  modalDoodle?: boolean;
  modalNewProject?: boolean;
  hasSelectedEntity?: boolean;
  rightPanelOpen?: boolean;
  rightPanelTab?: string;
};

export type CoreCommandBindingDescriptor = {
  id: string;
  shortcut: string;
  aliases?: string[];
  when: CoreCommandWhen;
  hold?: boolean;
};

export type CoreKeyEventInput = {
  key: string;
  code?: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
  repeat?: boolean;
  isTyping?: boolean;
};

export type CoreKeymapEvent =
  | { type: 'keyDown'; event: CoreKeyEventInput }
  | { type: 'keyUp'; event: CoreKeyEventInput }
  | { type: 'windowBlur' };

export type CoreKeymapDecision =
  | { kind: 'noop' }
  | { kind: 'execute'; commandId: string }
  | { kind: 'holdBegin'; commandId: string }
  | { kind: 'holdRepeatConsumed'; commandId: string }
  | { kind: 'holdRelease'; commandIds: string[] };

export type CoreKeymapTransitionResult = {
  activeHolds: string[];
  decision: CoreKeymapDecision;
};

export type CoreQuickFindItem = {
  id: string;
  kind: 'component' | 'file' | 'folder' | 'token' | 'command';
  name: string;
  path: string;
  subtitle?: string;
  tokenValue?: string;
  description?: string;
  keywords?: readonly string[];
  buckets?: readonly string[];
};

export type CoreQuickFindScoredHit = {
  id: string;
  score: number;
  matchedBucketLabel?: string;
};

export function formatShortcutLabelCore(shortcut: string, isMac = true, hold = false): string {
  ensureDesignerCoreReady();
  return formatShortcutLabelWasm(shortcut, isMac, hold);
}

export function transitionKeymapCore(
  activeHolds: readonly string[],
  commands: readonly CoreCommandBindingDescriptor[],
  env: CoreCommandEnv,
  event: CoreKeymapEvent,
): CoreKeymapTransitionResult {
  ensureDesignerCoreReady();
  return JSON.parse(
    transitionKeymapJson(
      JSON.stringify(activeHolds),
      JSON.stringify(commands),
      JSON.stringify(env),
      JSON.stringify(event),
    ),
  ) as CoreKeymapTransitionResult;
}

export function searchQuickFindCore(
  items: readonly CoreQuickFindItem[],
  rawQuery: string,
): CoreQuickFindScoredHit[] {
  ensureDesignerCoreReady();
  return JSON.parse(
    searchQuickFindJson(JSON.stringify(items), rawQuery),
  ) as CoreQuickFindScoredHit[];
}

// --- Seam 2: Portable Workspace Shell (Rust `dotwork-designer-core::workspace`) ---
//
// Wire shapes mirror `workspace.rs` serde exactly. Only small shell facts cross the seam:
// never the whole app state, stage trees, `.pc` layer trees, or per-frame geometry.

export type WorkspaceCoreSurfaceKind = 'html' | 'dotwork/brushwork' | 'swiftui';
export type WorkspaceCoreLeftTab = 'layers' | 'files';
export type WorkspaceCoreTool = 'select' | 'hand' | 'box' | 'text';
export type WorkspaceCoreZoomDirection = 'in' | 'out';
export type WorkspaceCoreServerCommand = 'undo' | 'redo';
/** Raw `dotwork-server` event type; unknown strings never invalidate the document. */
export type WorkspaceCoreInvalidationReason =
  | 'pc_updated'
  | 'reconcile_committed'
  | 'reconcile_reverted'
  | 'undo'
  | 'redo'
  | 'command_applied'
  | (string & {});

export type WorkspaceCorePoint = { x: number; y: number };
export type WorkspaceCoreSize = { width: number; height: number };
export type WorkspaceCoreRect = { x: number; y: number; width: number; height: number };

export type WorkspaceCorePcFile = { path: string; label?: string; target?: string };

export type WorkspaceCoreInspectedNode = {
  virtId: string;
  sourceId?: string | null;
  sourceFile?: string | null;
  name?: string;
  kind?: string;
  isReadOnly?: boolean;
  activeStyles?: Record<string, string>;
  authoredStyles?: Record<string, string>;
};

export type WorkspaceCorePendingStyleEdit = {
  requestId: number;
  virtId: string;
  property: string;
  value: string;
  previousActive: string | null;
  previousAuthored: string | null;
};

export type WorkspaceCoreInflight = {
  files: number | null;
  tree: number | null;
  history: number | null;
  inspect: number | null;
};

export type WorkspaceCoreState = {
  sessionId: string | null;
  serverRev: number;
  activePcPath: string | null;
  activeSurfaceKind: WorkspaceCoreSurfaceKind;
  pcFiles: Array<{ path: string; label: string; target: string }>;
  surfaceRevision: number;
  stageZoom: number;
  stagePan: WorkspaceCorePoint;
  stageViewport: WorkspaceCoreSize;
  leftTab: WorkspaceCoreLeftTab;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  activeTool: WorkspaceCoreTool;
  toolOverride: WorkspaceCoreTool | null;
  activeHolds: string[];
  inspectTarget: string | null;
  inspectedNode: Required<WorkspaceCoreInspectedNode> | null;
  pendingStyleEdits: WorkspaceCorePendingStyleEdit[];
  canUndo: boolean;
  canRedo: boolean;
  nextRequestId: number;
  inflight: WorkspaceCoreInflight;
};

/** Every Rust field is `#[serde(default)]`, so callers send only the slice an event needs. */
export type WorkspaceCoreStateInput = Partial<Omit<WorkspaceCoreState, 'inflight'>> & {
  inflight?: Partial<WorkspaceCoreInflight>;
};

export type WorkspaceCoreEvent =
  | { type: 'pcFileSelected'; path: string }
  | { type: 'surfaceKindSelected'; kind: WorkspaceCoreSurfaceKind }
  | { type: 'leftTabSelected'; tab: WorkspaceCoreLeftTab }
  | { type: 'leftPanelToggled' }
  | { type: 'rightPanelToggled' }
  | { type: 'toolSelected'; tool: WorkspaceCoreTool }
  | { type: 'stageViewportResized'; width: number; height: number }
  | {
      type: 'stageZoomStepped';
      direction: WorkspaceCoreZoomDirection;
      anchor?: WorkspaceCorePoint | null;
    }
  | { type: 'stageZoomReset' }
  | { type: 'stageZoomFit'; content: WorkspaceCoreRect }
  | { type: 'stageViewportCommitted'; zoom: number; pan: WorkspaceCorePoint }
  | { type: 'inspectTargetChanged'; virtId?: string | null }
  | { type: 'pcStyleEdited'; property: string; value: string }
  | { type: 'undoRequested' }
  | { type: 'redoRequested' }
  | { type: 'keyDown'; event: CoreKeyEventInput }
  | { type: 'keyUp'; event: CoreKeyEventInput }
  | { type: 'windowBlurred' }
  | {
      type: 'sessionConnected';
      sessionId: string;
      rev?: number;
      activePcPath?: string | null;
      target?: string | null;
    }
  | { type: 'sessionDisconnected' }
  | { type: 'pcFilesSynced'; requestId: number; files: WorkspaceCorePcFile[] }
  | { type: 'pcTreeSynced'; requestId: number; entry?: string; target?: string }
  | { type: 'historySynced'; requestId: number; canUndo: boolean; canRedo: boolean }
  | { type: 'inspectedNodeSynced'; requestId: number; node?: WorkspaceCoreInspectedNode | null }
  | { type: 'pcStyleEditCommitted'; requestId: number; rev?: number | null }
  | { type: 'pcStyleEditFailed'; requestId: number; message?: string | null }
  | { type: 'serverInvalidated'; reason: WorkspaceCoreInvalidationReason; rev?: number | null };

export type WorkspaceCoreEffect =
  | { kind: 'refreshPcFiles'; requestId: number; sessionId: string }
  | { kind: 'refreshPcTree'; requestId: number; sessionId: string; entry: string | null }
  | { kind: 'refreshHistory'; requestId: number; sessionId: string }
  | { kind: 'inspectPcNode'; requestId: number; sessionId: string; path: string; virtId: string }
  | { kind: 'applyPcTree'; requestId: number }
  | {
      kind: 'mutatePcStyle';
      requestId: number;
      sessionId: string;
      path: string;
      elementId: string;
      property: string;
      value: string;
    }
  | {
      kind: 'styleEditReverted';
      requestId: number;
      virtId: string;
      property: string;
      message: string | null;
    }
  | { kind: 'dispatchServerCommand'; sessionId: string; command: WorkspaceCoreServerCommand };

export type WorkspaceCoreTransitionResult = {
  state: WorkspaceCoreState;
  effects: WorkspaceCoreEffect[];
  changed: boolean;
  keyHandled: boolean;
};

/** Mirrors Rust `WorkspaceState::default()`. */
export function createInitialWorkspaceCoreState(): WorkspaceCoreState {
  return {
    sessionId: null,
    serverRev: 0,
    activePcPath: null,
    activeSurfaceKind: 'dotwork/brushwork',
    pcFiles: [],
    surfaceRevision: 0,
    stageZoom: 0.65,
    stagePan: { x: 0, y: 0 },
    stageViewport: { width: 0, height: 0 },
    leftTab: 'layers',
    leftPanelOpen: true,
    rightPanelOpen: true,
    activeTool: 'select',
    toolOverride: null,
    activeHolds: [],
    inspectTarget: null,
    inspectedNode: null,
    pendingStyleEdits: [],
    canUndo: false,
    canRedo: false,
    nextRequestId: 0,
    inflight: { files: null, tree: null, history: null, inspect: null },
  };
}

/**
 * Pure synchronous workspace shell transition via Rust `transition_workspace`.
 * Throws if `state`/`event` fail to decode (a wire-contract bug, never a user error).
 */
export function transitionWorkspaceCore(
  state: WorkspaceCoreStateInput,
  event: WorkspaceCoreEvent,
): WorkspaceCoreTransitionResult {
  ensureDesignerCoreReady();
  return JSON.parse(
    transitionWorkspaceJson(JSON.stringify(state), JSON.stringify(event)),
  ) as WorkspaceCoreTransitionResult;
}

// --- Creative Exploration: Shared Rust Core (100% Web <-> Apple Swift Parity) ---

export function transitionExplorationCore<TState, TEvent>(
  state: TState,
  event: TEvent,
): TState {
  ensureDesignerCoreReady();
  return JSON.parse(
    transitionExplorationJson(JSON.stringify(state), JSON.stringify(event)),
  ) as TState;
}

export function selectExplorationControlsCore<TState>(state: TState): {
  live: EngineControlSpec[];
  reroll: EngineControlSpec[];
} {
  ensureDesignerCoreReady();
  return JSON.parse(selectExplorationControlsJson(JSON.stringify(state))) as {
    live: EngineControlSpec[];
    reroll: EngineControlSpec[];
  };
}

export function buildExplorationStartRequestCore<TState, TOptions>(
  state: TState,
  options?: TOptions,
): StartExplorationRequest | null {
  ensureDesignerCoreReady();
  return JSON.parse(
    buildExplorationStartRequestJson(
      JSON.stringify(state),
      options ? JSON.stringify(options) : '',
    ),
  ) as StartExplorationRequest | null;
}
