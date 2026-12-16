// Unified StageHost port & live StageHost command/fact bridge for `stage.machine`.
// Keeps all GPU/DOM StageHost imperative I/O and `/api/vision/*` standalone routes cleanly
// isolated under `domains/stage/` (Wall 17) while delegating every async job & Paperclip
// inspection lane to the ONE `stage.machine` context inside `StudioMachineGroup`.

import type {
  InspectorControlValue,
  SelectionGesturePhase,
  StageHost,
} from '@dotwork/stage-protocol';
import type { DotworkEvent } from '../../app/events.ts';
import { findStyleSchemaForControl } from '../../app/inspector.ts';
import type { Dispatch } from '../../app/machineTypes.ts';
import {
  selectActiveComponentScope,
  selectEntityRows,
  selectProjectedBook,
  selectRenderStyle,
} from '../../app/selectors.ts';
import type { DotworkState } from '../../app/state.ts';
import { publishStageTelemetry, resetStageTelemetry } from '../../app/telemetryBus.ts';
import type { StageAsyncHostPort } from '../../machines/contexts/stage.io.ts';
import { holdTransformKey, type PendingHoldTransform } from '../../session/brushworkTransform.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type { PcMutationOp } from '../../session/types.ts';

export type StageHostBridgeOptions = {
  getStageHost?: () => StageHost | null;
  onStageHostReady?: (cb: (host: StageHost) => void) => () => void;
  getDpr?: () => number;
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
    async fetchPcInterface(entry) {
      if (!client || typeof client.getPcInterface !== 'function') return null;
      return client.getPcInterface(entry ?? undefined);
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

export interface StageHostBridge {
  readonly getActiveHost: () => StageHost | null;
  readonly getHostInfo: () => { readonly host: StageHost | null; readonly hostGeneration: number };
  readonly handleEvent: (event: DotworkEvent, state: DotworkState, before: DotworkState) => void;
  readonly dispose: () => void;
}

export function createStageHostBridge(args: {
  readonly dispatch: Dispatch<DotworkEvent>;
  readonly getState: () => DotworkState;
  readonly getInspectSelectionRev?: () => number;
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
  const { dispatch, getState, opts } = args;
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
  // @wall-allow-block: scheduler
  let timelineRafId = 0;
  let timelineLastTs = 0;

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
    timelineRafId = 0;
    timelineLastTs = 0;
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
    timelineLastTs = typeof performance !== 'undefined' ? performance.now() : Date.now();
    if (
      tl &&
      tl.loopMode === 'once' &&
      (state.stage.timelineTimeSeconds ?? tl.currentTimeSeconds ?? 0) >= tl.durationSeconds - 0.005
    ) {
      activeHost?.send({ kind: 'seek', timeSeconds: 0 });
      dispatch({ type: 'stage/timelineTicked', timeSeconds: 0 });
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
        return;
      }
      const dt = Math.min(0.1, Math.max(0, (now - timelineLastTs) / 1000));
      timelineLastTs = now;
      const prevTime = cur.stage.timelineTimeSeconds ?? curTl.currentTimeSeconds ?? 0;
      const dur = curTl.durationSeconds;
      const loopMode = curTl.loopMode ?? 'loop';
      let next: number;
      if (loopMode === 'once') {
        next = Math.min(dur, prevTime + dt);
        const ended = next >= dur - 1e-4;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        dispatch({ type: 'stage/timelineTicked', timeSeconds: next, ended });
        if (ended) {
          timelineLastTs = 0;
          return;
        }
      } else if (loopMode === 'pingpong') {
        let dir: 'forward' | 'reverse' = cur.stage.timelineDirection ?? 'forward';
        let candidate = prevTime + dt * (dir === 'reverse' ? -1 : 1);
        if (candidate >= dur) {
          candidate = Math.max(0, dur - (candidate - dur));
          dir = 'reverse';
        } else if (candidate <= 0) {
          candidate = Math.min(dur, -candidate);
          dir = 'forward';
        }
        next = candidate;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        dispatch({ type: 'stage/timelineTicked', timeSeconds: next, direction: dir });
      } else {
        next = (prevTime + dt) % dur;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        dispatch({ type: 'stage/timelineTicked', timeSeconds: next });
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
    if (hadHost) {
      hostGeneration = prevGen + 1;
      dispatch({ type: 'stage/hostDetached', hostGeneration: prevGen });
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

  function attachHost(host: StageHost) {
    if (activeHost === host) return;
    detachHost();
    activeHost = host;
    hostGeneration += 1;
    const attachedGen = hostGeneration;
    boundProjectId = getState().workspace.openProjectId;
    dispatch({
      type: 'stage/hostAttached',
      hasAuthoring: Boolean(host.authoring),
      hostGeneration: attachedGen,
    });
    const activeModes = getState().stage.activeDocVariants;
    if (activeModes.length > 0) {
      const val = activeModes.join(' ');
      if (host.authoring?.setControl) host.authoring.setControl('docVariants', val);
      else host.send({ kind: 'setControl', controlId: 'docVariants', value: val });
    }

    unsubscribeHost = host.subscribe((fact) => {
      if (attachedGen !== hostGeneration || activeHost !== host) return;
      switch (fact.kind) {
        case 'documentLoaded':
          publishStageTelemetry({ dotCount: fact.instanceCount });
          dispatch({
            type: 'stage/loaded',
            sceneIndex: fact.sceneIndex,
            entities: fact.entities as import('@dotwork/particle-host/protocol').RenderedEntity[],
            rects: fact.rects,
            palette: fact.palette,
            dotCount: fact.instanceCount,
          });
          return;
        case 'loadProgress':
          dispatch({ type: 'stage/loadProgress', detail: fact.detail, value: fact.value });
          return;
        case 'loadFailed':
          dispatch({ type: 'stage/loadFailed', said: fact.message });
          return;
        case 'rectsUpdated':
          dispatch({ type: 'stage/rectsCaptured', rects: fact.rects });
          return;
        case 'nodeRectsUpdated':
          dispatch({ type: 'stage/nodeRectsCaptured', nodeRects: fact.rects });
          return;
        case 'instanceRectsUpdated':
          dispatch({ type: 'stage/instanceRectsCaptured', instanceRects: fact.instanceRects });
          return;
        case 'statsSampled':
          publishStageTelemetry({ fps: fact.fps, dotCount: fact.instanceCount });
          return;
        case 'playtestSynced':
          dispatch({ type: 'stage/playtestSynced', playtest: fact.playtest });
          return;
        case 'inspectorUpdated':
          dispatch({ type: 'stage/inspectorUpdated', sections: fact.sections });
          return;
        case 'computedBatchUpdated':
          dispatch({
            type: 'stage/computedSynced',
            byNodeId: fact.byNodeId,
            selectionRev: fact.selectionRev,
          });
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
          dispatch({
            type: 'stage/computedSynced',
            byNodeId: { [fact.state.nodeId]: fact.state },
            selectionRev: fact.state.selectionRev,
          });
          return;
        }
        case 'boardSynced':
          dispatch({
            type: 'stage/boardSynced',
            canvases: fact.canvases,
            activeCanvasId: fact.activeCanvasId,
          });
          return;
        case 'boardStateSnapshotted': {
          const pid = boundProjectId ?? getState().workspace.openProjectId;
          if (pid) {
            dispatch({
              type: 'stage/boardSnapshotted',
              projectId: pid,
              hostGeneration: attachedGen,
              snapshot: fact.snapshot,
            });
          }
          return;
        }
        case 'playbackSynced':
        case 'authoringSynced':
          return;
        case 'layersSynced':
          dispatch({
            type: 'stage/layersSynced',
            surfaceId: fact.surfaceId,
            layers: fact.layers,
          });
          return;
        case 'pcMutationRequested':
          opts.onPcLayerMutate?.(fact.ops, fact.label);
          return;
        case 'historySynced':
          dispatch({
            type: 'stage/historySynced',
            canUndo: fact.canUndo,
            canRedo: fact.canRedo,
          });
          return;
        case 'cueFired':
          dispatch({ type: 'stage/cueFlashed', cueId: fact.cueId, source: fact.source });
          return;
        case 'sourceSlotRead':
          if (!fact.dataUrl) {
            dispatch({
              type: 'stage/cutoutFinished',
              ok: false,
              text: 'Could not read source frame for cutout.',
            });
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
            dispatch({
              type: 'stage/exportFinished',
              ok: false,
              text: 'Could not capture PNG frame.',
            });
            return;
          }
          const name = `${slugTitle(getState())}.${fact.format}`;
          triggerBrowserDownload(name, fact.dataUrl);
          dispatch({ type: 'stage/exportFinished', ok: true, text: `Exported ${name}` });
          return;
        }
        case 'bundleExported': {
          if (!fact.bundleJson) {
            dispatch({
              type: 'stage/exportFinished',
              ok: false,
              text: 'Bundle export returned empty payload.',
            });
            return;
          }
          const name = `${slugTitle(getState())}.dotwork`;
          args.onExportRequested(fact.bundleJson, name, fact.destination);
          return;
        }
        case 'exportFailed':
          if (getState().stage.cutoutBusy) {
            dispatch({ type: 'stage/cutoutFinished', ok: false, text: fact.message });
          } else {
            dispatch({ type: 'stage/exportFinished', ok: false, text: fact.message });
          }
          return;
        case 'framesCaptured':
          return;
      }
    });

    const state = getState();
    host.send({
      kind: 'mount',
      width: state.canvas.size.width,
      height: state.canvas.size.height,
      dpr: opts.getDpr ? opts.getDpr() : 1,
    });
    host.send({
      kind: 'setMode',
      mode: state.workspace.previewMode ? 'preview' : 'design',
    });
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

  return {
    getActiveHost: () => activeHost,
    getHostInfo: () => ({ host: activeHost, hostGeneration }),
    handleEvent(event, state, before) {
      const host = reconcileHost();

      if (
        host &&
        (state.canvas.size.width !== before.canvas.size.width ||
          state.canvas.size.height !== before.canvas.size.height)
      ) {
        host.send({
          kind: 'resize',
          width: state.canvas.size.width,
          height: state.canvas.size.height,
          dpr: opts.getDpr ? opts.getDpr() : 1,
        });
      }

      if (host && state.workspace.previewMode !== before.workspace.previewMode) {
        host.send({
          kind: 'setMode',
          mode: state.workspace.previewMode ? 'preview' : 'design',
        });
      }

      if (host && state.stage.playing !== before.stage.playing) {
        host.send({ kind: 'setPlaying', playing: state.stage.playing });
      }

      if (
        state.stage.timelinePlaying !== before.stage.timelinePlaying ||
        state.workspace.previewMode !== before.workspace.previewMode ||
        state.stage.playtest?.timeline?.durationSeconds !==
          before.stage.playtest?.timeline?.durationSeconds
      ) {
        syncTimelineLoop(state);
      }

      if (
        event.type === 'catalog/bookLoaded' ||
        state.stage.overridesByProject !== before.stage.overridesByProject ||
        state.stage.runtimePaintings !== before.stage.runtimePaintings ||
        state.selection.focusedEntityId !== before.selection.focusedEntityId
      ) {
        syncProjectionToHost(state);
      }

      if (
        host &&
        (state.selection.entityId !== before.selection.entityId ||
          state.selection.focusedEntityId !== before.selection.focusedEntityId ||
          state.selection.scopeStack !== before.selection.scopeStack ||
          state.stage.runtimeLayers !== before.stage.runtimeLayers)
      ) {
        syncHighlightToHost(host, state);
      }

      if (
        host &&
        (state.selection.entityId !== before.selection.entityId ||
          state.selection.entityIds !== before.selection.entityIds)
      ) {
        syncInspectedNodeToHost(host, state);
      }

      if (host && state.selection.scopeStack !== before.selection.scopeStack) {
        syncScopedVariantsToHost(host, state);
      }

      if (!host) return;

      if (event.type === 'store/hydrated') {
        const pid = state.workspace.openProjectId;
        const snap = pid ? state.stage.renderBoardsByProject[pid] : null;
        if (snap) host.authoring?.hydrateSnapshot?.(snap);
        return;
      }

      switch (event.type) {
        case 'ui/sceneTapped':
          host.send({ kind: 'goToScene', sceneIndex: event.sceneIndex });
          return;
        case 'ui/cueFired':
          host.send({ kind: 'fireCue', cueId: event.cueId });
          return;
        case 'ui/timelineSeeked':
          stopTimelineRaf();
          if (event.cueId) host.send({ kind: 'fireCue', cueId: event.cueId });
          host.send({ kind: 'seek', timeSeconds: event.timeSeconds });
          return;
        case 'ui/driverChanged':
          host.send({ kind: 'setDriver', driver: event.driver, value: event.value });
          return;
        case 'ui/simReset':
          host.send({ kind: 'resetSim' });
          return;
        case 'ui/historyUndone': {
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
          return;
        }
        case 'ui/historyRedone': {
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
          return;
        }
        case 'ui/historyScrubbed':
          if (before.stage.sessionHistory.length > 0 && opts.sessionRestoreHistory) {
            args.onSessionHistoryRestoreRequested(event.cursor);
          }
          return;
        case 'ui/paramsRolled':
          host.authoring?.rollParams?.(event.mode ?? state.stage.rollMode, event.groupId ?? null);
          return;
        case 'ui/variantSaved': {
          const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            opts.onHoldTransform?.({ key, entry, controlId: 'scene.add', gesturePhase: 'end' });
            return;
          }
          host.authoring?.saveCurrentVariant?.(event.label);
          return;
        }
        case 'ui/variantToggled': {
          const all = state.stage.playtest?.variants ?? [];
          const next: Record<string, boolean> = {};
          for (const v of all) {
            if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
              next[v.id] = Boolean(v.active);
            }
          }
          if (event.group) {
            for (const v of all) {
              if (v.group === event.group) next[v.id] = false;
            }
          }
          next[event.variantId] = event.active;
          host.send({ kind: 'setVariants', variants: next });
          return;
        }
        case 'ui/variantComboSelected': {
          const all = state.stage.playtest?.variants ?? [];
          const target = new Set(event.variantIds);
          const next: Record<string, boolean> = {};
          for (const v of all) {
            if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
              next[v.id] = target.has(v.id);
            }
          }
          for (const id of event.variantIds) next[id] = true;
          host.send({ kind: 'setVariants', variants: next });
          return;
        }
        case 'ui/variantComboRemoved':
          host.authoring?.removeVariantCombo?.(event.comboId);
          return;
        case 'ui/variantsReset': {
          if (host.authoring?.setControl) host.authoring.setControl('docVariants', '');
          else host.send({ kind: 'setControl', controlId: 'docVariants', value: '' });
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
          return;
        }
        case 'ui/candidatePromoted':
          host.authoring?.promoteCandidate?.(event.candidateId, event.label);
          return;
        case 'ui/variantRenamed': {
          const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            opts.onHoldTransform?.({ key, entry, controlId: 'scene.rename', gesturePhase: 'end' });
            return;
          }
          host.authoring?.renameVariant?.(event.variantId, event.label);
          return;
        }
        case 'ui/variantRemoved': {
          const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            opts.onHoldTransform?.({ key, entry, controlId: 'scene.remove', gesturePhase: 'end' });
            return;
          }
          host.authoring?.removeVariant?.(event.variantId);
          return;
        }
        case 'ui/variantOpenedAsCanvas':
          host.authoring?.spawnSurface?.(`canvas-${Date.now().toString(36)}`, {
            kind: 'variant',
            variantId: event.variantId,
          });
          return;
        case 'ui/inspectorLockToggled':
          host.authoring?.toggleParamLock?.(event.controlId, event.locked);
          return;
        case 'ui/candidateSwept':
          host.authoring?.sweepCandidates?.(event.count, event.explore, state.stage.rollMode);
          return;
        case 'ui/candidatePreviewed':
          host.authoring?.previewCandidate?.(event.candidateId);
          return;
        case 'ui/candidateApplied':
          host.authoring?.applyCandidate?.(event.candidateId, event.subset);
          return;
        case 'ui/candidateMorphed':
          host.authoring?.morphCandidates?.(event.fromId, event.toId, event.t);
          return;
        case 'ui/canvasAdded':
          host.authoring?.addCanvas?.();
          return;
        case 'ui/canvasDuplicated':
          host.authoring?.duplicateCanvas?.(event.canvasId);
          return;
        case 'ui/canvasRemoved':
          host.authoring?.removeCanvas?.(event.canvasId);
          return;
        case 'ui/canvasSelected':
          host.authoring?.selectCanvas?.(event.canvasId);
          return;
        case 'ui/canvasMoved':
          host.authoring?.moveCanvas?.(event.canvasId, event.x, event.y);
          return;
        case 'ui/canvasLayerToggled':
          host.authoring?.toggleCanvasLayer?.(event.canvasId, event.layerId);
          return;
        case 'ui/canvasLayerActivated':
          host.authoring?.activateCanvasLayer?.(event.canvasId, event.layerId);
          return;
        case 'ui/entityVisibilityToggled':
        case 'ui/entityDeleted': {
          const key = holdTransformKey(state.stage.sceneIndex, event.entityId);
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            opts.onHoldTransform?.({
              key,
              entry,
              controlId: event.type === 'ui/entityDeleted' ? 'entity.delete' : 'entity.visible',
              gesturePhase: 'end',
            });
          }
          return;
        }
        case 'ui/layerDepthAdjusted': {
          const key = holdTransformKey(state.stage.sceneIndex, event.layerId);
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            opts.onHoldTransform?.({
              key,
              entry,
              controlId: 'entity.depth',
              gesturePhase: 'end',
            });
          }
          return;
        }
        case 'ui/inspectorControlChanged': {
          if (
            event.controlId.startsWith('pc.') ||
            event.controlId.startsWith('schemaArg.') ||
            Boolean(findStyleSchemaForControl(event.controlId))
          ) {
            host.authoring?.previewControl?.(event.controlId, event.value, event.targetId);
            const key = `${event.targetId ?? ''}|${event.controlId}`;
            const seq = state.stage.liveControlOverrides[key]?.seq;
            void opts.onPcControlChange?.(
              event.targetId,
              event.controlId,
              event.value,
              event.coalesceKey,
              seq,
            );
            return;
          }
          if (!event.targetId && event.controlId.startsWith('style.')) {
            const key = holdTransformKey(state.stage.sceneIndex, '__book_look__');
            const entry = state.stage.pendingHoldTransforms[key];
            if (entry !== before.stage.pendingHoldTransforms[key]) {
              if (!entry) host.authoring?.clearPreviewControl?.(event.controlId, null);
              else host.authoring?.previewControl?.(event.controlId, event.value, null);
              opts.onHoldTransform?.({
                key,
                entry: entry ?? null,
                controlId: event.controlId,
                coalesceKey: event.coalesceKey,
                gesturePhase: event.gesturePhase,
              });
              return;
            }
          }
          if (event.targetId) {
            const key = holdTransformKey(state.stage.sceneIndex, event.targetId);
            const entry = state.stage.pendingHoldTransforms[key];
            if (entry !== before.stage.pendingHoldTransforms[key]) {
              if (!entry) host.authoring?.clearPreviewControl?.(undefined, event.targetId);
              else host.authoring?.previewControl?.(event.controlId, event.value, event.targetId);
              opts.onHoldTransform?.({
                key,
                entry: entry ?? null,
                controlId: event.controlId,
                coalesceKey: event.coalesceKey,
                gesturePhase: event.gesturePhase,
              });
              return;
            }
          }
          if (host.authoring?.setControl) {
            host.authoring.setControl(event.controlId, event.value, event.targetId);
          } else {
            host.send({ kind: 'setControl', controlId: event.controlId, value: event.value });
          }
          return;
        }
        case 'ui/inspectorControlReset':
          if (
            event.controlId.startsWith('pc.') ||
            event.controlId.startsWith('schemaArg.') ||
            Boolean(findStyleSchemaForControl(event.controlId))
          ) {
            void opts.onPcControlReset?.(event.targetId, event.controlId);
          }
          return;
        case 'ui/pcComponentInserted':
          void opts.onPcComponentInsert?.(event.componentName);
          return;
        case 'ui/timelineEditRequested':
          void host.applyTimelineEdit?.(event.command);
          return;
        case 'ui/timelineSelected':
          stopTimelineRaf();
          host.send({ kind: 'selectTimeline', timelineId: event.timelineId });
          return;
        case 'ui/previewViewportWidthSelected': {
          const val = state.stage.previewViewportWidth ?? 0;
          if (host.authoring?.setControl) host.authoring.setControl('previewViewportWidth', val);
          else host.send({ kind: 'setControl', controlId: 'previewViewportWidth', value: val });
          return;
        }
        case 'ui/docVariantToggled': {
          const val = state.stage.activeDocVariants.join(' ');
          if (host.authoring?.setControl) host.authoring.setControl('docVariants', val);
          else host.send({ kind: 'setControl', controlId: 'docVariants', value: val });
          return;
        }
        case 'ui/scopePushed':
        case 'ui/scopePopped':
        case 'ui/scopeReset':
        case 'ui/scopeRemapped':
        case 'ui/scopeBackPressed':
        case 'ui/escapePressed': {
          const stack = state.selection.scopeStack;
          const top = stack.length > 1 ? stack[stack.length - 1] : null;
          const val = top?.instanceVirtId ?? '';
          if (host.authoring?.setControl) host.authoring.setControl('activeMountScope', val);
          else host.send({ kind: 'setControl', controlId: 'activeMountScope', value: val });
          return;
        }
      }
    },
    dispose() {
      stopWaitingForHost?.();
      detachHost();
      resetStageTelemetry();
    },
  };
}
