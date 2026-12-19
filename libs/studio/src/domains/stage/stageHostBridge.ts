// Unified StageHost port & live StageHost command/fact bridge for `stage.machine`.
// Keeps all GPU/DOM StageHost imperative I/O and `/api/vision/*` standalone routes cleanly
// isolated under `domains/stage/` (Wall 17) while delegating every async job & Paperclip
// inspection lane to the ONE `stage.machine` context inside `StudioMachineGroup`.

import type {
  Box,
  ComputedNodeState,
  InspectorControlValue,
  InspectorSection,
  InstanceRect,
  LayerNode,
  NodeRect,
  PersistedBoardSnapshot,
  PlaytestStateSnapshot,
  RollMode,
  SelectionGesturePhase,
  StageHost,
  Swatch,
  TimelineEditCommand,
} from '@dotwork/stage-protocol';
import type { BoardCanvasItem } from '../../machines/contexts/types.gen.ts';
import type { RenderedEntity } from '@dotwork/particle-host/protocol';
import { findStyleSchemaForControl } from '../../app/inspector.ts';
import {
  selectActiveComponentScope,
  selectEntityRows,
  selectProjectedBook,
  selectRenderStyle,
} from '../../app/selectors.ts';
import { DEFAULT_SIDEBAR_WIDTH, type DotworkState } from '../../app/state.ts';
import {
  defaultStageTelemetryBus,
  type StageTelemetryBus,
} from '../../app/telemetryBus.ts';
import type { StageAsyncHostPort } from '../../machines/contexts/stage.io.ts';
import { holdTransformKey, type PendingHoldTransform } from '../../session/brushworkTransform.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type { PcMutationOp } from '../../session/types.ts';

export type StageHostBridgeOptions = {
  getStageHost?: () => StageHost | null;
  onStageHostReady?: (cb: (host: StageHost) => void) => () => void;
  getDpr?: () => number;
  getSurfaceSize?: () => { width: number; height: number } | null;
  sessionClient?: DotworkSessionClient | null;
  getFallbackPcPath?: () => string | null;
  checkCapabilities?: () => Promise<{ coreMLAvailable: boolean }>;
  runCutout?: (dataUrl: string) => Promise<{
    ok: boolean;
    maskDataUrl?: string;
    cutoutDataUrl?: string;
    ms?: number;
    error?: string;
  }>;
  onExportBundle?: (
    bundleJson: string,
    filename: string,
    destination: 'download' | 'embed',
  ) => Promise<void> | void;
  sessionUndo?: () => Promise<void> | void;
  sessionRedo?: () => Promise<void> | void;
  sessionRestoreHistory?: (cursor: number) => Promise<void> | void;
  onPcControlChange?: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
    seq?: number,
  ) => Promise<void> | void;
  onPcControlReset?: (targetId: string | null, controlId: string) => Promise<void> | void;
  onPcComponentInsert?: (componentName: string) => Promise<void> | void;
  onPcLayerMutate?: (ops: PcMutationOp[], label?: string) => void;
  onHoldTransform?: (req: {
    key: string;
    entry: PendingHoldTransform | null;
    controlId: string;
    coalesceKey?: string;
    gesturePhase?: SelectionGesturePhase;
  }) => void;
};

function slugTitle(state: DotworkState): string {
  const proj = state.workspace.projects.find((p) => p.id === state.workspace.openProjectId);
  return (proj?.title || 'dotwork')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '') || 'dotwork';
}

function triggerBrowserDownload(filename: string, href: string, revokeAfter = false): void {
  if (typeof document === 'undefined') return;
  const a = document.createElement('a');
  a.href = href;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  if (revokeAfter) {
    setTimeout(() => URL.revokeObjectURL(href), 2000); // @wall-allow: io-handle
  }
}

export function createStageHostPort(
  opts: StageHostBridgeOptions,
  getHostInfo: () => { readonly host: StageHost | null; readonly hostGeneration: number },
): StageAsyncHostPort {
  const client = opts.sessionClient ?? null;
  return {
    async checkCapabilities(signal) {
      if (opts.checkCapabilities) {
        const res = await opts.checkCapabilities();
        return Boolean(res.coreMLAvailable);
      }
      if (typeof document === 'undefined' || typeof fetch !== 'function') {
        return false;
      }
      const res = await fetch('/api/vision/capabilities', { signal });
      if (!res.ok) return false;
      const caps = (await res.json()) as { coreMLAvailable?: boolean };
      return Boolean(caps?.coreMLAvailable);
    },
    applyAiHostCommand(cmd) {
      const { host, hostGeneration } = getHostInfo();
      if (!host || hostGeneration !== cmd.hostGeneration) return;
      if (cmd.hydrateBaseline && host.authoring?.hydrateSnapshot) {
        host.authoring.hydrateSnapshot(cmd.hydrateBaseline);
      }
      if (cmd.setScene && host.authoring?.setControl) {
        host.authoring.setControl('render.scene', cmd.setScene);
      }
      if (host.authoring?.setControl) {
        for (const item of cmd.setControls) {
          host.authoring.setControl(item.id, item.value);
        }
      }
      if (host.authoring?.setParam) {
        for (const item of cmd.setParams) {
          host.authoring.setParam(item.key, item.value);
        }
      }
      if (cmd.fireCue) {
        host.send({ kind: 'fireCue', cueId: cmd.fireCue });
      }
    },
    applyCutoutAssets(assets) {
      const { host, hostGeneration } = getHostInfo();
      if (!host || hostGeneration !== assets.hostGeneration) return;
      if (assets.maskDataUrl) {
        host.authoring?.setSlotAsset?.('mask', assets.maskDataUrl, 'image/png');
      }
      if (assets.cutoutDataUrl) {
        host.authoring?.setSlotAsset?.('source', assets.cutoutDataUrl, 'image/png');
      }
    },
    async runCutout(req, signal) {
      let result: {
        ok: boolean;
        maskDataUrl?: string;
        cutoutDataUrl?: string;
        ms?: number;
        error?: string;
      };
      if (opts.runCutout) {
        result = await opts.runCutout(req.dataUrl);
      } else {
        const res = await fetch('/api/vision/cutout', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ dataUrl: req.dataUrl }),
          signal,
        });
        result = (await res.json()) as typeof result;
      }
      if (signal.aborted) {
        return {
          ok: false,
          text: 'Cutout cancelled.',
          projectId: req.projectId,
          hostGeneration: req.hostGeneration,
          docRevision: req.docRevision,
          maskDataUrl: null,
          cutoutDataUrl: null,
        };
      }
      if (!result?.ok || (!result.maskDataUrl && !result.cutoutDataUrl)) {
        return {
          ok: false,
          text: result?.error || 'Vision cutout failed.',
          projectId: req.projectId,
          hostGeneration: req.hostGeneration,
          docRevision: req.docRevision,
          maskDataUrl: null,
          cutoutDataUrl: null,
        };
      }
      const ms = typeof result.ms === 'number' ? ` (${Math.round(result.ms)}ms)` : '';
      return {
        ok: true,
        text: `Subject cutout ready${ms}.`,
        projectId: req.projectId,
        hostGeneration: req.hostGeneration,
        docRevision: req.docRevision,
        maskDataUrl: result.maskDataUrl ?? null,
        cutoutDataUrl: result.cutoutDataUrl ?? null,
      };
    },
    async runExport(req) {
      if (opts.onExportBundle) {
        await opts.onExportBundle(req.bundleJson, req.filename, req.destination);
        return { ok: true, text: `Exported ${req.filename}` };
      }
      if (req.destination === 'embed') {
        try {
          localStorage.setItem('dotwork.embed.bundle', req.bundleJson);
        } catch (err) {
          console.warn('[dotwork/stage] could not store embed bundle in localStorage:', err);
        }
        if (typeof window !== 'undefined') {
          window.open('/render-embed/embed.html?from=studio', '_blank', 'noopener');
        }
        return { ok: true, text: 'Opened live reader embed.' };
      }
      const blob = new Blob([req.bundleJson], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      triggerBrowserDownload(req.filename, url, true);
      return { ok: true, text: `Exported ${req.filename}` };
    },
    async runHistoryOp(kind, cursor) {
      if (kind === 'undo') await opts.sessionUndo?.();
      else if (kind === 'redo') await opts.sessionRedo?.();
      else await opts.sessionRestoreHistory?.(cursor);
    },
    async loadInitialSnapshot() {
      if (!client || typeof client.getSnapshot !== 'function') {
        throw new Error('No session client');
      }
      return client.getSnapshot();
    },
    async fetchPcInterface(entry, signal) {
      if (!client || typeof client.getPcInterface !== 'function') return null;
      return client.getPcInterface(entry ?? undefined, signal);
    },
    async inspectPcNode(req) {
      if (!client || typeof client.inspectPcNode !== 'function') return null;
      return client.inspectPcNode({
        entry: req.entry,
        virtId: req.virtId,
        activeVariants: req.activeVariants.length > 0 ? [...req.activeVariants] : undefined,
        environment: req.environment ?? undefined,
      });
    },
    async inspectPcStyleMixin(req) {
      if (!client || typeof client.inspectPcStyleMixin !== 'function') return null;
      return client.inspectPcStyleMixin({
        entry: req.entry ?? undefined,
        file: req.file,
        name: req.name,
        activeVariants: req.activeVariants.length > 0 ? [...req.activeVariants] : undefined,
      });
    },
  };
}

export interface StageHostBridgeSinks {
  readonly onHostAttached: (hasAuthoring: boolean, hostGeneration: number) => void;
  readonly onHostDetached: (hostGeneration: number) => void;
  readonly onDocumentLoaded: (payload: {
    readonly sceneIndex: number;
    readonly entities: readonly RenderedEntity[];
    readonly rects: Readonly<Record<string, Box>>;
    readonly palette: readonly Swatch[];
    readonly dotCount: number;
  }) => void;
  readonly onLoadProgress: (detail: string, value: number | null) => void;
  readonly onLoadFailed: (said: string) => void;
  readonly onRectsCaptured: (rects: Readonly<Record<string, Box>>) => void;
  readonly onNodeRectsCaptured: (nodeRects: Readonly<Record<string, NodeRect>>) => void;
  readonly onInstanceRectsCaptured: (
    instanceRects: Readonly<Record<string, readonly InstanceRect[]>>,
  ) => void;
  readonly onPlaytestSynced: (playtest: PlaytestStateSnapshot) => void;
  readonly onInspectorUpdated: (sections: readonly InspectorSection[]) => void;
  readonly onComputedSynced: (
    byNodeId: Readonly<Record<string, ComputedNodeState>>,
    selectionRev?: number,
  ) => void;
  readonly onBoardSynced: (
    canvases: readonly BoardCanvasItem[],
    activeCanvasId: string | null,
  ) => void;
  readonly onBoardSnapshotted: (
    projectId: string,
    hostGeneration: number,
    snapshot: PersistedBoardSnapshot,
  ) => void;
  readonly onLayersSynced: (surfaceId: string | null, layers: readonly LayerNode[]) => void;
  readonly onHistorySynced: (canUndo: boolean, canRedo: boolean) => void;
  readonly onCueFlashed: (cueId: string, source: 'manual' | 'crossing') => void;
  readonly onCutoutFinished: (ok: boolean, text: string) => void;
  readonly onExportFinished: (ok: boolean, text: string) => void;
  readonly onTimelineTicked: (
    timeSeconds: number,
    opts?: { readonly ended?: boolean; readonly direction?: 'forward' | 'reverse' },
  ) => void;
}

export interface StageHostCommands {
  readonly goToScene: (sceneIndex: number) => void;
  readonly fireCue: (cueId: string) => void;
  readonly seekTimeline: (timeSeconds: number, cueId?: string) => void;
  readonly setDriver: (driver: string, value: number) => void;
  readonly resetSim: () => void;
  readonly selectTimeline: (timelineId: string) => void;
  readonly undo: (before: DotworkState) => void;
  readonly redo: (before: DotworkState) => void;
  readonly scrubHistory: (before: DotworkState, cursor: number) => void;
  readonly rollParams: (mode?: RollMode, groupId?: string | null) => void;
  readonly saveVariant: (label: string, before: DotworkState, after: DotworkState) => void;
  readonly renameVariant: (
    variantId: string,
    label: string,
    before: DotworkState,
    after: DotworkState,
  ) => void;
  readonly removeVariant: (
    variantId: string,
    before: DotworkState,
    after: DotworkState,
  ) => void;
  readonly toggleVariant: (variantId: string, active: boolean, group?: string) => void;
  readonly selectVariantCombo: (variantIds: readonly string[]) => void;
  readonly removeVariantCombo: (comboId: string) => void;
  readonly resetVariants: () => void;
  readonly promoteCandidate: (candidateId: string, label?: string) => void;
  readonly openVariantAsCanvas: (variantId: string) => void;
  readonly toggleInspectorLock: (controlId: string, locked?: boolean) => void;
  readonly sweepCandidates: (count?: number, explore?: boolean) => void;
  readonly previewCandidate: (candidateId: string | null) => void;
  readonly applyCandidate: (candidateId: string, subset?: string[]) => void;
  readonly morphCandidates: (fromId: string, toId: string, t: number) => void;
  readonly addCanvas: () => void;
  readonly duplicateCanvas: (canvasId: string) => void;
  readonly removeCanvas: (canvasId: string) => void;
  readonly selectCanvas: (canvasId: string) => void;
  readonly moveCanvas: (canvasId: string, x: number, y: number) => void;
  readonly toggleCanvasLayer: (canvasId: string, layerId: string) => void;
  readonly activateCanvasLayer: (canvasId: string, layerId: string) => void;
  readonly flushEntityHoldTransform: (
    entityId: string,
    controlId: 'entity.delete' | 'entity.visible' | 'entity.depth',
    before: DotworkState,
    after: DotworkState,
  ) => void;
  readonly changeInspectorControl: (
    req: {
      readonly controlId: string;
      readonly value: InspectorControlValue;
      readonly targetId: string | null;
      readonly coalesceKey?: string;
      readonly gesturePhase?: SelectionGesturePhase;
    },
    before: DotworkState,
    after: DotworkState,
  ) => void;
  readonly resetInspectorControl: (targetId: string | null, controlId: string) => void;
  readonly insertPcComponent: (componentName: string) => void;
  readonly applyTimelineEdit: (command: TimelineEditCommand) => void;
  readonly syncSurfaceSize: () => void;
}

export interface StageHostBridge {
  readonly getActiveHost: () => StageHost | null;
  readonly getHostInfo: () => { readonly host: StageHost | null; readonly hostGeneration: number };
  readonly syncCanvas: (state: DotworkState) => void;
  readonly syncShell: (state: DotworkState) => void;
  readonly syncSelection: (state: DotworkState) => void;
  readonly syncStage: (state: DotworkState) => void;
  readonly commands: StageHostCommands;
  readonly dispose: () => void;
}

export function createStageHostBridge(args: {
  readonly sinks: StageHostBridgeSinks;
  readonly getState: () => DotworkState;
  readonly getInspectSelectionRev?: () => number;
  readonly telemetry?: StageTelemetryBus;
  readonly opts: StageHostBridgeOptions;
  readonly onCutoutRequested: (req: {
    readonly dataUrl: string;
    readonly projectId: string | null;
    readonly hostGeneration: number;
  }) => void;
  readonly onExportRequested: (
    bundleJson: string,
    filename: string,
    destination: 'download' | 'embed',
  ) => void;
  readonly onSessionUndoRequested: () => void;
  readonly onSessionRedoRequested: () => void;
  readonly onSessionHistoryRestoreRequested: (cursor: number) => void;
}): StageHostBridge {
  const { sinks, getState, opts } = args;
  const telemetry = args.telemetry ?? defaultStageTelemetryBus;
  // @wall-allow-block: io-handle
  let activeHost: StageHost | null = null;
  let hostGeneration = 0;
  let boundProjectId: string | null = null;
  let unsubscribeHost: (() => void) | null = null; // @wall-allow: subscription-cleanup
  // @wall-allow-block: derived-memo
  let lastBookJson = '';
  let lastStyleJson = '';
  let lastHighlightKey = '';
  let lastScopedVariantTarget: string | null = null;
  let lastScopedVariantKey = '';
  let lastInspectedNodeKey: string | undefined = undefined;
  let lastViewportKey = '';
  let lastSurfaceResizeKey = '';
  let lastMode: 'preview' | 'design' | null = null;
  let lastPlaying: boolean | null = null;
  let lastMountScopeVal: string | null = null;
  let lastPreviewViewportWidthVal: number | null = null;
  let lastDocVariantsVal: string | null = null;
  let lastHydrated = false;
  // @wall-allow-block: scheduler
  let timelineRafId = 0;
  let timelineLastTs = 0;
  let timelineLiveTime: number | null = null;
  let timelineLiveDir: 'forward' | 'reverse' = 'forward';
  let timelineLastCommitTs = 0;

  function computeHighlight(state: DotworkState): {
    entityIds: string[] | null;
    mode: 'dim' | 'isolate';
  } {
    const compScope = selectActiveComponentScope(state);
    const focusedId = state.selection.focusedEntityId;
    if (compScope) {
      const mode: 'dim' | 'isolate' = compScope.viewMode === 'isolated' ? 'isolate' : 'dim';
      if (compScope.liveInstanceEntityId) {
        if (mode === 'isolate') return { entityIds: null, mode: 'dim' };
        const rows = selectEntityRows(state);
        const ids = new Set<string>([compScope.liveInstanceEntityId]);
        let added = true;
        while (added) {
          added = false;
          for (const r of rows) {
            if (!ids.has(r.id) && r.parentId && ids.has(r.parentId)) {
              ids.add(r.id);
              added = true;
            }
          }
        }
        return { entityIds: [...ids], mode: 'dim' };
      }
      if (compScope.componentVirtId) return { entityIds: [compScope.componentVirtId], mode };
    }
    if (focusedId) {
      const rows = selectEntityRows(state);
      const focusedRow = rows.find((r) => r.id === focusedId);
      if (focusedRow?.renderMode === 'plane') return { entityIds: [focusedId], mode: 'dim' };
      return { entityIds: null, mode: 'dim' };
    }
    const selectedId = state.selection.entityId;
    if (!selectedId) return { entityIds: null, mode: 'dim' };
    if (state.stage.runtimeLayers.some((l) => l.id === selectedId)) {
      return { entityIds: [selectedId], mode: 'dim' };
    }
    const rows = selectEntityRows(state);
    if (!rows.some((r) => r.id === selectedId)) return { entityIds: null, mode: 'dim' };
    const ids = new Set<string>([selectedId]);
    let added = true;
    while (added) {
      added = false;
      for (const r of rows) {
        if (!ids.has(r.id) && r.parentId && ids.has(r.parentId)) {
          ids.add(r.id);
          added = true;
        }
      }
    }
    return { entityIds: [...ids], mode: 'dim' };
  }

  function syncInspectedNodeToHost(host: StageHost, state: DotworkState) {
    const nodeIds =
      state.selection.entityIds.length > 0
        ? state.selection.entityIds
        : state.selection.entityId
          ? [state.selection.entityId]
          : [];
    const key = nodeIds.join('\u0000');
    if (key === lastInspectedNodeKey) return;
    lastInspectedNodeKey = key;
    const selectionRev = args.getInspectSelectionRev?.() ?? state.stage.computedSelectionRev + 1;
    host.send({ kind: 'inspectNodes', nodeIds, selectionRev });
  }

  function syncScopedVariantsToHost(host: StageHost, state: DotworkState) {
    const compScope = selectActiveComponentScope(state);
    const targetId = compScope?.liveInstanceEntityId ?? compScope?.componentVirtId ?? null;
    const active = compScope?.activeVariants ?? [];
    const key = targetId ? `${targetId}::${active.join(',')}` : '';
    if (key === lastScopedVariantKey) return;
    const prevTarget = lastScopedVariantTarget;
    lastScopedVariantKey = key;
    lastScopedVariantTarget = targetId;
    if (prevTarget && prevTarget !== targetId) {
      host.send({ kind: 'setVariants', targetId: prevTarget, variants: {} });
    }
    if (targetId) {
      const map: Record<string, boolean> = {};
      for (const name of active) map[name] = true;
      host.send({ kind: 'setVariants', targetId, variants: map });
    }
  }

  function syncHighlightToHost(host: StageHost, state: DotworkState) {
    const { entityIds, mode } = computeHighlight(state);
    const key = `${mode}:${entityIds ? entityIds.join(',') : ''}`;
    if (key === lastHighlightKey) return;
    lastHighlightKey = key;
    host.send({ kind: 'setHighlight', entityIds, mode });
  }

  function stopTimelineRaf() {
    if (timelineRafId && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(timelineRafId);
    }
    if (timelineRafId && timelineLiveTime !== null) {
      sinks.onTimelineTicked(timelineLiveTime, { direction: timelineLiveDir });
    }
    timelineRafId = 0;
    timelineLastTs = 0;
    timelineLiveTime = null;
    timelineLastCommitTs = 0;
  }

  function syncTimelineLoop(state: DotworkState) {
    const tl = state.stage.playtest?.timeline;
    const shouldRun = Boolean(
      activeHost &&
        state.stage.timelinePlaying &&
        !state.workspace.previewMode &&
        tl &&
        tl.durationSeconds > 0,
    );
    if (!shouldRun) {
      stopTimelineRaf();
      return;
    }
    if (timelineRafId || typeof requestAnimationFrame !== 'function') return;
    const startTs = typeof performance !== 'undefined' ? performance.now() : Date.now();
    timelineLastTs = startTs;
    timelineLastCommitTs = startTs;
    timelineLiveDir = state.stage.timelineDirection ?? 'forward';
    timelineLiveTime = state.stage.timelineTimeSeconds ?? tl?.currentTimeSeconds ?? 0;
    if (
      tl &&
      tl.loopMode === 'once' &&
      timelineLiveTime >= tl.durationSeconds - 0.005
    ) {
      timelineLiveTime = 0;
      activeHost?.send({ kind: 'seek', timeSeconds: 0 });
      sinks.onTimelineTicked(0);
    }
    const tick = (now: number) => {
      timelineRafId = 0;
      const cur = getState();
      const curTl = cur.stage.playtest?.timeline;
      if (
        !activeHost ||
        !cur.stage.timelinePlaying ||
        cur.workspace.previewMode ||
        !curTl ||
        curTl.durationSeconds <= 0
      ) {
        timelineLastTs = 0;
        timelineLiveTime = null;
        return;
      }
      const dt = Math.min(0.1, Math.max(0, (now - timelineLastTs) / 1000));
      timelineLastTs = now;
      const prevTime = timelineLiveTime ?? cur.stage.timelineTimeSeconds ?? curTl.currentTimeSeconds ?? 0;
      const dur = curTl.durationSeconds;
      const loopMode = curTl.loopMode ?? 'loop';
      let next: number;
      if (loopMode === 'once') {
        next = Math.min(dur, prevTime + dt);
        timelineLiveTime = next;
        const ended = next >= dur - 1e-4;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        if (ended || now - timelineLastCommitTs >= 66) {
          timelineLastCommitTs = now;
          sinks.onTimelineTicked(next, { ended });
        }
        if (ended) {
          timelineLastTs = 0;
          timelineLiveTime = null;
          return;
        }
      } else if (loopMode === 'pingpong') {
        let dir: 'forward' | 'reverse' = timelineLiveDir;
        let candidate = prevTime + dt * (dir === 'reverse' ? -1 : 1);
        let flipped = false;
        if (candidate >= dur) {
          candidate = Math.max(0, dur - (candidate - dur));
          dir = 'reverse';
          flipped = true;
        } else if (candidate <= 0) {
          candidate = Math.min(dur, -candidate);
          dir = 'forward';
          flipped = true;
        }
        next = candidate;
        timelineLiveTime = next;
        timelineLiveDir = dir;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        if (flipped || now - timelineLastCommitTs >= 66) {
          timelineLastCommitTs = now;
          sinks.onTimelineTicked(next, { direction: dir });
        }
      } else {
        next = (prevTime + dt) % dur;
        timelineLiveTime = next;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        if (now - timelineLastCommitTs >= 66) {
          timelineLastCommitTs = now;
          sinks.onTimelineTicked(next);
        }
      }
      timelineRafId = requestAnimationFrame(tick);
    };
    timelineRafId = requestAnimationFrame(tick);
  }

  function detachHost() {
    stopTimelineRaf();
    const hadHost = activeHost !== null;
    const prevGen = hostGeneration;
    unsubscribeHost?.();
    unsubscribeHost = null;
    activeHost = null;
    boundProjectId = null;
    lastBookJson = '';
    lastStyleJson = '';
    lastHighlightKey = '';
    lastScopedVariantKey = '';
    lastScopedVariantTarget = null;
    lastInspectedNodeKey = undefined;
    lastViewportKey = '';
    lastSurfaceResizeKey = '';
    lastMode = null;
    lastPlaying = null;
    lastMountScopeVal = null;
    lastPreviewViewportWidthVal = null;
    lastDocVariantsVal = null;
    lastHydrated = false;
    if (hadHost) {
      hostGeneration = prevGen + 1;
      sinks.onHostDetached(prevGen);
    }
  }

  function structuralBookSignature(projected: ReturnType<typeof selectProjectedBook>): string {
    if (!projected) return '';
    const { paintings, backplates, ...meta } = projected as Record<string, unknown> & {
      paintings?: Record<string, unknown>;
      backplates?: Array<Record<string, unknown>>;
    };
    const backplateMeta = Array.isArray(backplates)
      ? backplates.map(({ pixels: _pixels, ...rest }) => rest)
      : [];
    return JSON.stringify({
      meta,
      backplateMeta,
      paintingKeys: paintings ? Object.keys(paintings).sort() : [],
    });
  }

  function syncProjectionToHost(state: DotworkState) {
    const host = reconcileHost();
    if (!host) return;
    const projected = selectProjectedBook(state);
    const style = selectRenderStyle(state);
    const styleJson = JSON.stringify(style);
    if (projected) {
      const bookJson = structuralBookSignature(projected);
      if (bookJson !== lastBookJson) {
        lastBookJson = bookJson;
        lastStyleJson = styleJson;
        boundProjectId = state.workspace.openProjectId;
        host.send({
          kind: 'setDocument',
          document: projected,
          sceneIndex: state.stage.sceneIndex,
          style,
        });
        host.send({ kind: 'setPlaying', playing: state.stage.playing });
        lastHighlightKey = '';
        syncHighlightToHost(host, state);
        lastScopedVariantKey = '';
        syncScopedVariantsToHost(host, state);
        return;
      }
    }
    if (styleJson !== lastStyleJson && projected) {
      lastStyleJson = styleJson;
      host.send({ kind: 'setStyle', style });
    }
  }

  function resolveSurfaceSize(state: DotworkState): { width: number; height: number } {
    const measured = opts.getSurfaceSize?.();
    if (measured && measured.width > 0 && measured.height > 0) {
      return { width: Math.round(measured.width), height: Math.round(measured.height) };
    }
    return { width: state.canvas.size.width, height: state.canvas.size.height };
  }

  function syncSurfaceSizeToHost(host: StageHost, state: DotworkState) {
    const { width, height } = resolveSurfaceSize(state);
    if (width <= 0 || height <= 0) return;
    const dpr = opts.getDpr ? opts.getDpr() : 1;
    const key = `${width}|${height}|${dpr}`;
    if (key === lastSurfaceResizeKey) return;
    lastSurfaceResizeKey = key;
    host.send({ kind: 'resize', width, height, dpr });
  }

  function syncViewportToHost(host: StageHost, state: DotworkState) {
    const z = state.workspace.previewMode ? 1 : state.canvas.transform.z || 1;
    // Quantize zoom so pan & <=125% zoom emit zero host commands while >125% crosses every
    // target's pixel-zoom pitch cleanly (1.5x, 3x, 4.5x, ...).
    const qZoom = z < 1.25 ? 1 : Math.min(32, Math.round(z * 4) / 4);
    const wide = state.canvas.size.width > 720;
    const left =
      !state.workspace.previewMode && state.workspace.leftPanelOpen && wide
        ? (state.workspace.leftPanelWidth || DEFAULT_SIDEBAR_WIDTH) + 20
        : 36;
    const right =
      !state.workspace.previewMode && state.workspace.rightPanelOpen && wide
        ? (state.workspace.rightPanelWidth || DEFAULT_SIDEBAR_WIDTH) + 36
        : 36;
    const top = state.canvas.size.height > 360 ? 64 : 24;
    const bottom = 28;
    const key = `${left}|${right}|${top}|${bottom}|${qZoom}`;
    if (key === lastViewportKey) return;
    lastViewportKey = key;
    host.send({
      kind: 'setViewport',
      insets: { left, right, top, bottom },
      zoom: qZoom,
    });
  }

  function attachHost(host: StageHost) {
    if (activeHost === host) return;
    detachHost();
    activeHost = host;
    hostGeneration += 1;
    const attachedGen = hostGeneration;
    const initialState = getState();
    boundProjectId = initialState.workspace.openProjectId;
    lastMode = initialState.workspace.previewMode ? 'preview' : 'design';
    lastPlaying = initialState.stage.playing;
    lastHydrated = initialState.store.hydrated;
    const initStack = initialState.selection.scopeStack;
    const initTop = initStack.length > 1 ? initStack[initStack.length - 1] : null;
    lastMountScopeVal = initTop?.instanceVirtId ?? '';
    lastPreviewViewportWidthVal = initialState.stage.previewViewportWidth ?? 0;
    lastDocVariantsVal = initialState.stage.activeDocVariants.join(' ');
    sinks.onHostAttached(Boolean(host.authoring), attachedGen);
    const activeModes = initialState.stage.activeDocVariants;
    if (activeModes.length > 0) {
      const val = activeModes.join(' ');
      if (host.authoring?.setControl) host.authoring.setControl('docVariants', val);
      else host.send({ kind: 'setControl', controlId: 'docVariants', value: val });
    }

    unsubscribeHost = host.subscribe((fact) => {
      if (attachedGen !== hostGeneration || activeHost !== host) return;
      switch (fact.kind) {
        case 'documentLoaded':
          telemetry.publish({ dotCount: fact.instanceCount });
          sinks.onDocumentLoaded({
            sceneIndex: fact.sceneIndex,
            entities: fact.entities as RenderedEntity[],
            rects: fact.rects,
            palette: fact.palette,
            dotCount: fact.instanceCount,
          });
          return;
        case 'loadProgress':
          sinks.onLoadProgress(fact.detail, fact.value ?? null);
          return;
        case 'loadFailed':
          sinks.onLoadFailed(fact.message);
          return;
        case 'rectsUpdated':
          sinks.onRectsCaptured(fact.rects);
          return;
        case 'nodeRectsUpdated':
          sinks.onNodeRectsCaptured(fact.rects);
          return;
        case 'instanceRectsUpdated':
          sinks.onInstanceRectsCaptured(fact.instanceRects);
          return;
        case 'statsSampled':
          telemetry.publish({ fps: fact.fps, dotCount: fact.instanceCount });
          return;
        case 'playtestSynced':
          sinks.onPlaytestSynced(fact.playtest);
          return;
        case 'inspectorUpdated':
          sinks.onInspectorUpdated(fact.sections);
          return;
        case 'computedBatchUpdated':
          sinks.onComputedSynced(fact.byNodeId, fact.selectionRev);
          return;
        case 'computedUpdated': {
          const st = getState().stage;
          if (
            fact.state.selectionRev !== undefined &&
            st.computedSelectionRev === fact.state.selectionRev &&
            st.computedByVirtId[fact.state.nodeId] !== undefined
          ) {
            return;
          }
          sinks.onComputedSynced({ [fact.state.nodeId]: fact.state }, fact.state.selectionRev);
          return;
        }
        case 'boardSynced':
          sinks.onBoardSynced(fact.canvases, fact.activeCanvasId);
          return;
        case 'boardStateSnapshotted': {
          const pid = boundProjectId ?? getState().workspace.openProjectId;
          if (pid) {
            sinks.onBoardSnapshotted(pid, attachedGen, fact.snapshot);
          }
          return;
        }
        case 'playbackSynced':
        case 'authoringSynced':
          return;
        case 'layersSynced':
          sinks.onLayersSynced(fact.surfaceId ?? null, fact.layers);
          return;
        case 'pcMutationRequested':
          opts.onPcLayerMutate?.(fact.ops, fact.label);
          return;
        case 'historySynced':
          sinks.onHistorySynced(fact.canUndo, fact.canRedo);
          return;
        case 'cueFired':
          sinks.onCueFlashed(fact.cueId, fact.source);
          return;
        case 'sourceSlotRead':
          if (!fact.dataUrl) {
            sinks.onCutoutFinished(false, 'Could not read source frame for cutout.');
            return;
          }
          args.onCutoutRequested({
            dataUrl: fact.dataUrl,
            projectId: boundProjectId ?? getState().workspace.openProjectId ?? null,
            hostGeneration: attachedGen,
          });
          return;
        case 'outputCaptured': {
          if (!fact.dataUrl) {
            sinks.onExportFinished(false, 'Could not capture PNG frame.');
            return;
          }
          const name = `${slugTitle(getState())}.${fact.format}`;
          triggerBrowserDownload(name, fact.dataUrl);
          sinks.onExportFinished(true, `Exported ${name}`);
          return;
        }
        case 'bundleExported': {
          if (!fact.bundleJson) {
            sinks.onExportFinished(false, 'Bundle export returned empty payload.');
            return;
          }
          const name = `${slugTitle(getState())}.dotwork`;
          args.onExportRequested(fact.bundleJson, name, fact.destination);
          return;
        }
        case 'exportFailed':
          if (getState().stage.cutoutBusy) {
            sinks.onCutoutFinished(false, fact.message);
          } else {
            sinks.onExportFinished(false, fact.message);
          }
          return;
        case 'framesCaptured':
          return;
      }
    });

    const state = getState();
    const mountSize = resolveSurfaceSize(state);
    const mountDpr = opts.getDpr ? opts.getDpr() : 1;
    if (mountSize.width > 0 && mountSize.height > 0) {
      lastSurfaceResizeKey = `${mountSize.width}|${mountSize.height}|${mountDpr}`;
    }
    host.send({
      kind: 'mount',
      width: mountSize.width,
      height: mountSize.height,
      dpr: mountDpr,
    });
    const initialMode: 'preview' | 'design' = state.workspace.previewMode ? 'preview' : 'design';
    lastMode = initialMode;
    host.send({
      kind: 'setMode',
      mode: initialMode,
    });
    syncViewportToHost(host, state);
    syncProjectionToHost(state);
    syncHighlightToHost(host, state);
    syncScopedVariantsToHost(host, state);
    syncInspectedNodeToHost(host, state);
  }

  function reconcileHost(): StageHost | null {
    const host = opts.getStageHost?.() ?? null;
    if (host === activeHost) return activeHost;
    if (!host) {
      detachHost();
      return null;
    }
    attachHost(host);
    return activeHost;
  }

  const stopWaitingForHost = opts.onStageHostReady?.((host) => attachHost(host));

  const commands: StageHostCommands = {
    goToScene(sceneIndex) {
      reconcileHost()?.send({ kind: 'goToScene', sceneIndex });
    },
    fireCue(cueId) {
      reconcileHost()?.send({ kind: 'fireCue', cueId });
    },
    seekTimeline(timeSeconds, cueId) {
      const host = reconcileHost();
      if (!host) return;
      stopTimelineRaf();
      if (cueId) host.send({ kind: 'fireCue', cueId });
      host.send({ kind: 'seek', timeSeconds });
    },
    setDriver(driver, value) {
      reconcileHost()?.send({ kind: 'setDriver', driver, value });
    },
    resetSim() {
      reconcileHost()?.send({ kind: 'resetSim' });
    },
    selectTimeline(timelineId) {
      const host = reconcileHost();
      if (!host) return;
      stopTimelineRaf();
      host.send({ kind: 'selectTimeline', timelineId });
    },
    undo(before) {
      const host = reconcileHost();
      if (!host) return;
      const isSessionDoc =
        Boolean(before.stage.holdTransformRoute) ||
        Boolean(before.session.activePcPath) ||
        before.stage.sessionHistory.length > 0;
      if (isSessionDoc) {
        if (before.stage.authoringCanUndo && host.authoring?.undo) {
          host.authoring.undo();
        } else if (before.stage.sessionCanUndo && opts.sessionUndo) {
          args.onSessionUndoRequested();
        }
        return;
      }
      if (before.stage.authoringCanUndo) host.authoring?.undo?.();
    },
    redo(before) {
      const host = reconcileHost();
      if (!host) return;
      const isSessionDoc =
        Boolean(before.stage.holdTransformRoute) ||
        Boolean(before.session.activePcPath) ||
        before.stage.sessionHistory.length > 0;
      if (isSessionDoc) {
        if (before.stage.authoringCanRedo && host.authoring?.redo) {
          host.authoring.redo();
        } else if (before.stage.sessionCanRedo && opts.sessionRedo) {
          args.onSessionRedoRequested();
        }
        return;
      }
      if (before.stage.authoringCanRedo) host.authoring?.redo?.();
    },
    scrubHistory(before, cursor) {
      const host = reconcileHost();
      if (!host) return;
      if (before.stage.sessionHistory.length > 0 && opts.sessionRestoreHistory) {
        args.onSessionHistoryRestoreRequested(cursor);
      }
    },
    rollParams(mode, groupId) {
      const host = reconcileHost();
      if (!host) return;
      host.authoring?.rollParams?.(mode ?? getState().stage.rollMode, groupId ?? null);
    },
    saveVariant(label, before, after) {
      const host = reconcileHost();
      if (!host) return;
      const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
      const entry = after.stage.pendingHoldTransforms[key];
      if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
        opts.onHoldTransform?.({ key, entry, controlId: 'scene.add', gesturePhase: 'end' });
        return;
      }
      host.authoring?.saveCurrentVariant?.(label);
    },
    renameVariant(variantId, label, before, after) {
      const host = reconcileHost();
      if (!host) return;
      const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
      const entry = after.stage.pendingHoldTransforms[key];
      if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
        opts.onHoldTransform?.({ key, entry, controlId: 'scene.rename', gesturePhase: 'end' });
        return;
      }
      host.authoring?.renameVariant?.(variantId, label);
    },
    removeVariant(variantId, before, after) {
      const host = reconcileHost();
      if (!host) return;
      const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
      const entry = after.stage.pendingHoldTransforms[key];
      if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
        opts.onHoldTransform?.({ key, entry, controlId: 'scene.remove', gesturePhase: 'end' });
        return;
      }
      host.authoring?.removeVariant?.(variantId);
    },
    toggleVariant(variantId, active, group) {
      const host = reconcileHost();
      if (!host) return;
      const all = getState().stage.playtest?.variants ?? [];
      const next: Record<string, boolean> = {};
      for (const v of all) {
        if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
          next[v.id] = Boolean(v.active);
        }
      }
      if (group) {
        for (const v of all) {
          if (v.group === group) next[v.id] = false;
        }
      }
      next[variantId] = active;
      host.send({ kind: 'setVariants', variants: next });
    },
    selectVariantCombo(variantIds) {
      const host = reconcileHost();
      if (!host) return;
      const all = getState().stage.playtest?.variants ?? [];
      const target = new Set(variantIds);
      const next: Record<string, boolean> = {};
      for (const v of all) {
        if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
          next[v.id] = target.has(v.id);
        }
      }
      for (const id of variantIds) next[id] = true;
      host.send({ kind: 'setVariants', variants: next });
    },
    removeVariantCombo(comboId) {
      reconcileHost()?.authoring?.removeVariantCombo?.(comboId);
    },
    resetVariants() {
      const host = reconcileHost();
      if (!host) return;
      if (host.authoring?.setControl) host.authoring.setControl('docVariants', '');
      else host.send({ kind: 'setControl', controlId: 'docVariants', value: '' });
      const state = getState();
      const all = state.stage.playtest?.variants ?? [];
      const next: Record<string, boolean> = {};
      let hadFlagsOrGroups = false;
      for (const v of all) {
        if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
          next[v.id] = false;
          hadFlagsOrGroups = true;
        }
      }
      if (hadFlagsOrGroups) host.send({ kind: 'setVariants', variants: next });
      else if (state.stage.playtest && state.stage.playtest.activeSceneIndex > 0) {
        host.send({ kind: 'goToScene', sceneIndex: 0 });
      }
    },
    promoteCandidate(candidateId, label) {
      reconcileHost()?.authoring?.promoteCandidate?.(candidateId, label);
    },
    openVariantAsCanvas(variantId) {
      reconcileHost()?.authoring?.spawnSurface?.(`canvas-${Date.now().toString(36)}`, {
        kind: 'variant',
        variantId,
      });
    },
    toggleInspectorLock(controlId, locked) {
      reconcileHost()?.authoring?.toggleParamLock?.(controlId, Boolean(locked));
    },
    sweepCandidates(count, explore) {
      reconcileHost()?.authoring?.sweepCandidates?.(
        count,
        explore ?? false,
        getState().stage.rollMode,
      );
    },
    previewCandidate(candidateId) {
      reconcileHost()?.authoring?.previewCandidate?.(candidateId);
    },
    applyCandidate(candidateId, subset) {
      reconcileHost()?.authoring?.applyCandidate?.(candidateId, subset);
    },
    morphCandidates(fromId, toId, t) {
      reconcileHost()?.authoring?.morphCandidates?.(fromId, toId, t);
    },
    addCanvas() {
      reconcileHost()?.authoring?.addCanvas?.();
    },
    duplicateCanvas(canvasId) {
      reconcileHost()?.authoring?.duplicateCanvas?.(canvasId);
    },
    removeCanvas(canvasId) {
      reconcileHost()?.authoring?.removeCanvas?.(canvasId);
    },
    selectCanvas(canvasId) {
      reconcileHost()?.authoring?.selectCanvas?.(canvasId);
    },
    moveCanvas(canvasId, x, y) {
      reconcileHost()?.authoring?.moveCanvas?.(canvasId, x, y);
    },
    toggleCanvasLayer(canvasId, layerId) {
      reconcileHost()?.authoring?.toggleCanvasLayer?.(canvasId, layerId);
    },
    activateCanvasLayer(canvasId, layerId) {
      reconcileHost()?.authoring?.activateCanvasLayer?.(canvasId, layerId);
    },
    flushEntityHoldTransform(entityId, controlId, before, after) {
      const host = reconcileHost();
      if (!host) return;
      const key = holdTransformKey(after.stage.sceneIndex, entityId);
      const entry = after.stage.pendingHoldTransforms[key];
      if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
        opts.onHoldTransform?.({ key, entry, controlId, gesturePhase: 'end' });
      }
    },
    changeInspectorControl(req, before, after) {
      const host = reconcileHost();
      if (!host) return;
      if (
        req.controlId.startsWith('pc.') ||
        req.controlId.startsWith('schemaArg.') ||
        Boolean(findStyleSchemaForControl(req.controlId))
      ) {
        host.authoring?.previewControl?.(req.controlId, req.value, req.targetId);
        const key = `${req.targetId ?? ''}|${req.controlId}`;
        const seq = after.stage.liveControlOverrides[key]?.seq;
        void opts.onPcControlChange?.(req.targetId, req.controlId, req.value, req.coalesceKey, seq);
        return;
      }
      if (!req.targetId && req.controlId.startsWith('style.')) {
        const key = holdTransformKey(after.stage.sceneIndex, '__book_look__');
        const entry = after.stage.pendingHoldTransforms[key];
        if (entry !== before.stage.pendingHoldTransforms[key]) {
          if (!entry) host.authoring?.clearPreviewControl?.(req.controlId, null);
          else host.authoring?.previewControl?.(req.controlId, req.value, null);
          opts.onHoldTransform?.({
            key,
            entry: entry ?? null,
            controlId: req.controlId,
            coalesceKey: req.coalesceKey,
            gesturePhase: req.gesturePhase,
          });
          return;
        }
      }
      if (req.targetId) {
        const key = holdTransformKey(after.stage.sceneIndex, req.targetId);
        const entry = after.stage.pendingHoldTransforms[key];
        if (entry !== before.stage.pendingHoldTransforms[key]) {
          if (!entry) host.authoring?.clearPreviewControl?.(undefined, req.targetId);
          else host.authoring?.previewControl?.(req.controlId, req.value, req.targetId);
          opts.onHoldTransform?.({
            key,
            entry: entry ?? null,
            controlId: req.controlId,
            coalesceKey: req.coalesceKey,
            gesturePhase: req.gesturePhase,
          });
          return;
        }
      }
      if (host.authoring?.setControl) {
        host.authoring.setControl(req.controlId, req.value, req.targetId);
      } else if (host.setControl) {
        host.setControl(req.controlId, req.value, { targetId: req.targetId });
      } else {
        host.send({ kind: 'setControl', controlId: req.controlId, value: req.value });
      }
    },
    resetInspectorControl(targetId, controlId) {
      if (
        controlId.startsWith('pc.') ||
        controlId.startsWith('schemaArg.') ||
        Boolean(findStyleSchemaForControl(controlId))
      ) {
        void opts.onPcControlReset?.(targetId, controlId);
      }
    },
    insertPcComponent(componentName) {
      void opts.onPcComponentInsert?.(componentName);
    },
    applyTimelineEdit(command) {
      void reconcileHost()?.applyTimelineEdit?.(command);
    },
    syncSurfaceSize() {
      const host = reconcileHost();
      if (host) syncSurfaceSizeToHost(host, getState());
    },
  };

  return {
    getActiveHost: () => activeHost,
    getHostInfo: () => ({ host: activeHost, hostGeneration }),
    syncCanvas(state) {
      const host = reconcileHost();
      if (!host) return;
      syncSurfaceSizeToHost(host, state);
      syncViewportToHost(host, state);
    },
    syncShell(state) {
      const host = reconcileHost();
      if (host) {
        syncSurfaceSizeToHost(host, state);
        const nextMode: 'preview' | 'design' = state.workspace.previewMode ? 'preview' : 'design';
        if (nextMode !== lastMode) {
          lastMode = nextMode;
          host.send({ kind: 'setMode', mode: nextMode });
        }
        syncViewportToHost(host, state);
        if (state.store.hydrated && !lastHydrated) {
          lastHydrated = true;
          const pid = state.workspace.openProjectId;
          const snap = pid ? state.stage.renderBoardsByProject[pid] : null;
          if (snap) host.authoring?.hydrateSnapshot?.(snap);
        }
      }
      syncTimelineLoop(state);
    },
    syncSelection(state) {
      const host = reconcileHost();
      syncProjectionToHost(state);
      if (!host) return;
      syncHighlightToHost(host, state);
      syncInspectedNodeToHost(host, state);
      syncScopedVariantsToHost(host, state);
      const stack = state.selection.scopeStack;
      const top = stack.length > 1 ? stack[stack.length - 1] : null;
      const val = top?.instanceVirtId ?? '';
      if (val !== lastMountScopeVal) {
        lastMountScopeVal = val;
        if (host.authoring?.setControl) host.authoring.setControl('activeMountScope', val);
        else host.send({ kind: 'setControl', controlId: 'activeMountScope', value: val });
      }
    },
    syncStage(state) {
      const host = reconcileHost();
      if (host && state.stage.playing !== lastPlaying) {
        lastPlaying = state.stage.playing;
        host.send({ kind: 'setPlaying', playing: state.stage.playing });
      }
      syncTimelineLoop(state);
      syncProjectionToHost(state);
      if (!host) return;
      syncHighlightToHost(host, state);
      const nextVpWidth = state.stage.previewViewportWidth ?? 0;
      if (nextVpWidth !== lastPreviewViewportWidthVal) {
        lastPreviewViewportWidthVal = nextVpWidth;
        if (host.authoring?.setControl) host.authoring.setControl('previewViewportWidth', nextVpWidth);
        else host.send({ kind: 'setControl', controlId: 'previewViewportWidth', value: nextVpWidth });
      }
      const nextDocVariants = state.stage.activeDocVariants.join(' ');
      if (nextDocVariants !== lastDocVariantsVal) {
        lastDocVariantsVal = nextDocVariants;
        if (host.authoring?.setControl) host.authoring.setControl('docVariants', nextDocVariants);
        else host.send({ kind: 'setControl', controlId: 'docVariants', value: nextDocVariants });
      }
    },
    commands,
    dispose() {
      stopWaitingForHost?.();
      detachHost();
      telemetry.reset();
    },
  };
}
