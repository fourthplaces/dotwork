// Shared zero-React binding types and DOM lifecycle helpers for Dotwork Studio Metal panels.

import type { FlushScheduler } from '@dotwork/pc-dom';
import type {
  ComponentPreviewProvider,
  DropSource,
  DropTarget,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import type {
  LeftEngineOption,
  LeftPcPageEntry,
  LeftPcSearchSymbol,
  SaveColorTokenRequest,
  SaveColorTokenResult,
} from '@dotwork/ui/metal';
import type { CommandRegistry } from '../commands/registry.ts';
import type { PcInsertSelection } from '../session/pcInsert.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import type { CanvasCompareController } from '../session/canvasCompareController.ts';
import type { CodeExportDrawerController } from '../session/codeExportDrawerController.ts';
import type { VariationsGalleryController } from '../session/variationsGalleryController.ts';
import type { HistoryReelController } from '../session/historyReelController.ts';
import type {
  PcMutationOp,
  PcProjectIndex,
  PcRefactorResult,
  StudioRecentEdit,
} from '../session/types.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';

export interface StudioAttentionActions {
  stepTour: (delta: number) => void;
  cycleInstance: (delta: number) => void;
  restoreBack: () => void;
  dismissBeacon: () => void;
  setBeaconHover: (hovering: boolean) => void;
  acceptNudge: () => void;
  dismissNudge: () => void;
  mutePeer: (peerId: string) => void;
  centerBeacon: () => void;
}

export interface StudioMountEnv {
  readonly studio: StudioRuntime;
  readonly scheduler: FlushScheduler;
  readonly commandRegistry: CommandRegistry;
  readonly isMacPlatform: boolean;
  readonly engineRegistry: RenderEngineRegistry;
  readonly previewProvider: ComponentPreviewProvider;
  readonly historyReel: HistoryReelController;
  readonly compare: CanvasCompareController;
  readonly codeExport: CodeExportDrawerController;
  readonly variations: VariationsGalleryController;
  readonly attention: StudioAttentionActions;

  getSessionClient(): DotworkSessionClient | null;
  getStageHost(): StageHost | null;
  getHideChat(): boolean;
  getHideHome(): boolean;
  getEngines(): LeftEngineOption[] | undefined;
  getActiveEngineId(): string | null | undefined;
  getPcPages(): LeftPcPageEntry[] | undefined;
  getActivePcPagePath(): string | null | undefined;
  getPcSearchSymbols(): LeftPcSearchSymbol[] | undefined;
  getPcProjectIndex(): PcProjectIndex | null | undefined;
  getPreviewRevision(): number | undefined;

  onBackHome?: () => void;
  onSelectEngine?: (engineId: string) => void;
  onSurfaceMount: (el: HTMLElement | null) => void;
  onBoardSurfaceElement: (surfaceId: string, el: HTMLElement | null) => void;
  onComponentDragStart: (source: DropSource) => void;
  onComponentDragEnd: () => void;
  onDragActiveChange: (dragging: boolean) => void;
  onDropTargetCommit: (target: DropTarget, source: DropSource) => void;
  onControlDragStateChange: (controlId: string, dragging: boolean) => void;
  onCaptureFilmstrip: () => void;
  onScrubFilmstripTime: (timeSecs: number) => void;
  onPcLayerMutate?: (
    op: PcMutationOp | PcMutationOp[],
    label?: string,
    options?: { select?: PcInsertSelection | null },
  ) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: {
      dryRun?: boolean;
      expectedRev?: number;
      policy?: 'lastWriteWins' | 'rejectOnConflict' | 'mergeIfDisjoint';
    },
  ) => Promise<(PcRefactorResult & { readonly rev?: number }) | null>;
  onOverridePcSlot?: (instanceId: string, slotName: string) => void;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
  onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  onToggleFieldLock?: (path: string, locked: boolean, label?: string) => void;
  onPreviewVariation: (variationId: string | null) => void;
  onKeepVariation: (variationId: string, label: string) => void;
  onDismissVariations: () => void;
  onCancelSwarmWorker?: (runId: string, workerId: string) => void;
  resolveBlobUrl: (sha256: string) => string;
}

export interface StudioBinder {
  sync(): void;
  dispose(): void;
}

export interface DragSourceBinding {
  mime: string;
  resolve: (dragId: string) => string | null;
  /** Runs synchronously inside `dragstart` (safe for non-layout state like `activeDragSource`). */
  onDragBegin?: (dragId: string) => void;
  /** Deferred by 1 rAF so Chromium/WebKit capture the native drag image before overlay `pointer-events` change. */
  onStart?: (dragId: string) => void;
  onEnd?: () => void;
}

/**
 * Native HTML5 drag-source delegation on an element subtree for nodes carrying `[data-dw-drag-id]`.
 * Defers visual drag-active mutations by one animation frame so Chromium/WebKit establish
 * the native drag image and session before overlay `pointer-events` change.
 */
export function attachDragSource(el: Element, config: DragSourceBinding): () => void {
  let dragStartTimer: number | null = null;
  const cancelPendingDragStart = () => {
    if (dragStartTimer === null) return;
    if (typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(dragStartTimer);
    } else {
      clearTimeout(dragStartTimer);
    }
    dragStartTimer = null;
  };
  const onDragStart = (ev: Event) => {
    const de = ev as DragEvent;
    const target = de.target instanceof Element ? de.target.closest('[data-dw-drag-id]') : null;
    const dragId = target?.getAttribute('data-dw-drag-id');
    if (!dragId) return;
    const serialized = config.resolve(dragId);
    if (serialized == null) return;
    if (de.dataTransfer) {
      de.dataTransfer.effectAllowed = 'copy';
      de.dataTransfer.setData(config.mime, serialized);
      de.dataTransfer.setData('text/plain', dragId);
    }
    config.onDragBegin?.(dragId);
    cancelPendingDragStart();
    if (typeof requestAnimationFrame === 'function') {
      dragStartTimer = requestAnimationFrame(() => {
        dragStartTimer = null;
        config.onStart?.(dragId);
      });
    } else {
      dragStartTimer = window.setTimeout(() => {
        dragStartTimer = null;
        config.onStart?.(dragId);
      }, 0);
    }
  };
  const onDragEnd = () => {
    cancelPendingDragStart();
    config.onEnd?.();
  };
  el.addEventListener('dragstart', onDragStart);
  el.addEventListener('dragend', onDragEnd);
  return () => {
    cancelPendingDragStart();
    el.removeEventListener('dragstart', onDragStart);
    el.removeEventListener('dragend', onDragEnd);
  };
}
