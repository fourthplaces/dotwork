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
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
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

/** Create a lightweight SVG icon element for collapsed panel reveal pills (zero React). */
export function createRevealIconButton(opts: {
  title: string;
  icon: 'home' | 'panelLeft' | 'panelRight';
  onClick: () => void;
}): HTMLButtonElement {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'dw-icon-btn';
  btn.title = opts.title;
  btn.setAttribute('aria-label', opts.title);
  btn.addEventListener('click', opts.onClick);

  const svgNs = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(svgNs, 'svg');
  svg.setAttribute('width', '14');
  svg.setAttribute('height', '14');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.75');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');

  if (opts.icon === 'home') {
    const p1 = document.createElementNS(svgNs, 'path');
    p1.setAttribute('d', 'M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8');
    const p2 = document.createElementNS(svgNs, 'path');
    p2.setAttribute(
      'd',
      'M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
    );
    svg.appendChild(p1);
    svg.appendChild(p2);
  } else {
    const rect = document.createElementNS(svgNs, 'rect');
    rect.setAttribute('x', '3');
    rect.setAttribute('y', '3');
    rect.setAttribute('width', '18');
    rect.setAttribute('height', '18');
    rect.setAttribute('rx', '2');
    const path = document.createElementNS(svgNs, 'path');
    path.setAttribute('d', opts.icon === 'panelLeft' ? 'M9 3v18' : 'M15 3v18');
    svg.appendChild(rect);
    svg.appendChild(path);
  }
  btn.appendChild(svg);
  return btn;
}
