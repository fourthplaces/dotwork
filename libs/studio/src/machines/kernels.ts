// Canonical pure Layer 1 kernels for all Studio `.machine` contexts.
// Every function here is 100% deterministic, zero-I/O, and zero-Proxy.

import { IDLE_CANVAS_TOOL_STATE, transitionCanvasToolState } from '@dotwork/stage-protocol';
import {
  AI_STANDARD_ROWS,
  DEFAULT_AI_STANDARDS,
  SPOTLIGHT_PROPERTY_GROUPS,
  buildQuickFindIndex,
  filterStandardRows,
  formatStandardsToml,
  parseCssColor,
  searchQuickFindIndex,
  wcagContrastRatio,
  type AiStandardRowMeta,
  type AiStandardsConfig,
  type QuickFindItem,
  type RgbaColor,
} from '@dotwork/ui/models';
import {
  createInitialEditSessionState,
  searchQuickFindCore,
  transitionEditSessionCore,
  transitionSelectionCore,
  type CoreQuickFindItem,
  type CoreSelectionEvent,
} from '../app/designerCore.ts';
import { reconcileKeyedValue, reconcileValue } from '../app/reconcile.ts';
import {
  clampCanvasZoom,
  clampTransform,
  computeFitBoxTransform,
  computeTargetFocusTransform,
  panOrZoomTransform,
  stepZoomTransform,
} from '../domains/canvas/math.ts';
import {
  filterAiHostPatchByLocks,
  filterAiHostPatchWithHold,
} from '../domains/designer/patchTranslator.ts';
import { coalesceNextQueuedBatch } from '../domains/designer/queue.ts';
import {
  DEFAULT_CHAT_RUN_SETTINGS,
  mergeChatRunSettings,
  shouldBuiltInDesignerHandle,
} from '../domains/designer/state.ts';
import {
  appendMessageToNotes,
  appendPinNote,
  applyChatDeltaToNotes,
  ensureSeedNote,
  mergeLoadedNotes,
  mergeTurnReplyIntoNotes,
  patchRoomEntryInNotes,
  pickVariationInNotes,
  reconcileRoomNotes,
  setPinResolvedInNotes,
} from '../domains/notes/projection.ts';
import {
  applyDesignerPatchProposal,
  applyEntityDelete,
  applyEntityVisibilityToggle,
  applyInspectorControlChange,
  applyLayerDepthAdjust,
  applyLocalHistoryStep,
  applyVariantRemove,
  applyVariantRename,
  applyVariantSave,
  applyVariationPick,
  ensureProjectOverrides,
  hydrateStageStores,
  purgeSessionOverridesMap,
  remapStageRects,
} from '../domains/stage/stageLogic.ts';
import {
  DEFAULT_WORKSPACE_AI_STANDARDS,
  formatWorkspaceStandardsToml,
  MAX_SIDEBAR_WIDTH,
  MIN_SIDEBAR_WIDTH,
} from '../domains/workspace/state.ts';
import {
  resumeFollow,
  toggleAutoFollow,
  togglePeerFollow,
  yieldFollowOnUserInput,
} from '../session/followArbiter.ts';
import type { CanvasMathKernel } from './contexts/canvas.pure.ts';
import type { DesignerKernel } from './contexts/designer.pure.ts';
import type { EditCommitKernel } from './contexts/editCommit.pure.ts';
import type { NotesKernel } from './contexts/notes.pure.ts';
import type { DesignerCoreSelectionKernel } from './contexts/selection.pure.ts';
import type { SessionKernel } from './contexts/session.pure.ts';
import type { StageKernel } from './contexts/stage.pure.ts';
import type { WorkspaceKernel } from './contexts/studioShell.pure.ts';

export const studioWorkspaceKernel: WorkspaceKernel = {
  formatStandardsToml: formatWorkspaceStandardsToml,
  minSidebarWidth: MIN_SIDEBAR_WIDTH,
  maxSidebarWidth: MAX_SIDEBAR_WIDTH,
  defaultAiStandards: DEFAULT_WORKSPACE_AI_STANDARDS,
};

export const studioDesignerKernel: DesignerKernel = {
  shouldBuiltInHandle: shouldBuiltInDesignerHandle,
  coalesceNextBatch: (queue, activeProjectId) =>
    coalesceNextQueuedBatch([...queue], activeProjectId),
  defaultRunSettings: DEFAULT_CHAT_RUN_SETTINGS,
  mergeRunSettings: mergeChatRunSettings,
};

export const studioEditCommitKernel: EditCommitKernel = {
  createInitialEditSession: createInitialEditSessionState,
  transitionEditSession: transitionEditSessionCore,
};

export const studioSelectionKernel: DesignerCoreSelectionKernel = {
  transition(prev, coreEvent, ctx) {
    return transitionSelectionCore(
      {
        entityId: prev.entityId,
        entityIds: [...prev.entityIds],
        selectedRef: prev.selectedRef,
        marqueeOrigin: prev.marqueeOrigin,
        scopeStack: [...prev.scopeStack],
        focusedEntityId: prev.focusedEntityId,
        hoveredEntityId: prev.hoveredEntityId,
        pinId: prev.pinId,
        draftPin: prev.draftPin,
      },
      coreEvent as unknown as CoreSelectionEvent,
      ctx,
    );
  },
  reconcile: reconcileValue,
};

export const studioCanvasKernel: CanvasMathKernel = {
  idleCanvasToolState: IDLE_CANVAS_TOOL_STATE,
  transitionCanvasTool: transitionCanvasToolState,
  clampZoom: clampCanvasZoom,
  clampTransform,
  panOrZoom: panOrZoomTransform,
  stepZoom: stepZoomTransform,
  fitBox: computeFitBoxTransform,
  targetFocus: computeTargetFocusTransform,
};

export const studioSessionKernel: SessionKernel = {
  togglePeerFollow,
  toggleAutoFollow,
  resumeFollow,
  yieldFollowOnUserInput,
  reconcile: reconcileValue,
  reconcileKeyed: reconcileKeyedValue,
};

export const studioNotesKernel: NotesKernel = {
  ensureSeed: ensureSeedNote,
  mergeLoaded: mergeLoadedNotes,
  pickVariation: pickVariationInNotes,
  reconcileRoom: reconcileRoomNotes,
  patchRoomEntry: patchRoomEntryInNotes,
  appendPin: appendPinNote,
  setPinResolved: setPinResolvedInNotes,
  appendMessage: appendMessageToNotes,
  applyChatDelta: applyChatDeltaToNotes,
  mergeTurnReply: mergeTurnReplyIntoNotes,
};

export const studioStageKernel: StageKernel = {
  hydrateStores: hydrateStageStores,
  ensureOverrides: ensureProjectOverrides,
  purgeSessionOverrides: purgeSessionOverridesMap,
  applyVariationPick,
  remapRects: remapStageRects,
  applyVariantSave,
  applyVariantRename,
  applyVariantRemove,
  applyEntityVisibilityToggle,
  applyEntityDelete,
  applyLayerDepthAdjust,
  applyInspectorControlChange,
  applyDesignerPatch: applyDesignerPatchProposal,
  applyLocalHistory: applyLocalHistoryStep,
  filterAiHostPatchByLocks,
  filterAiHostPatchWithHold,
  reconcile: reconcileValue,
  reconcileKeyed: reconcileKeyedValue,
};

export interface QuickFindKernel {
  readonly defaultStandards: AiStandardsConfig;
  readonly standardRows: ReadonlyArray<AiStandardRowMeta>;
  readonly propertyGroups: ReadonlyArray<{ readonly title: string; readonly props: readonly string[] }>;
  rankItems(items: ReadonlyArray<QuickFindItem>, query: string): QuickFindItem[];
  filterStandardRows(
    rows: ReadonlyArray<AiStandardRowMeta>,
    query: string,
  ): { readonly rows: ReadonlyArray<AiStandardRowMeta>; readonly isFiltered: boolean };
  formatStandardsToml(config: AiStandardsConfig): string;
  parseCssColor(raw: string): RgbaColor | null;
  wcagContrastRatio(fg: RgbaColor, bg: RgbaColor): number;
}

export const studioQuickFindKernel: QuickFindKernel = {
  defaultStandards: DEFAULT_AI_STANDARDS,
  standardRows: AI_STANDARD_ROWS,
  propertyGroups: SPOTLIGHT_PROPERTY_GROUPS,
  rankItems(items, query) {
    if (items.length === 0) return [];
    const byId = new Map<string, QuickFindItem>();
    const coreItems: CoreQuickFindItem[] = [];
    for (const item of items) {
      byId.set(item.id, item);
      coreItems.push({
        id: item.id,
        kind: item.kind,
        name: item.name,
        path: item.path,
        subtitle: item.subtitle,
        tokenValue: item.tokenValue,
        description: item.description,
        keywords: item.keywords,
        buckets: item.buckets,
      });
    }
    const hits = searchQuickFindCore(coreItems, query);
    if (hits.length > 0 || !query.trim()) {
      const ranked: QuickFindItem[] = [];
      for (const hit of hits) {
        const found = byId.get(hit.id);
        if (found) ranked.push(found);
      }
      if (ranked.length > 0) return ranked;
    }
    const idx = buildQuickFindIndex(items);
    return searchQuickFindIndex(idx, query).map((e) => e.item);
  },
  filterStandardRows,
  formatStandardsToml,
  parseCssColor,
  wcagContrastRatio,
};
