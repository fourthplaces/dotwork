// Stage domain engine — single responsibility: sync canonical state <-> encapsulated StageHost.
// Dispatches ONLY stage/* facts. Never loads books, never imports particle-shapes directly.

import type { EngineCreator } from '@fourthplaces/machine';
import type {
  InspectorControlValue,
  PcMutationOp,
  SelectionGesturePhase,
  StageHost,
} from '@dotwork/stage-protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { findStyleSchemaForControl } from '../../app/inspector.ts';
import {
  holdTransformKey,
  type PendingHoldTransform,
} from '../../session/brushworkTransform.ts';
import { publishStageTelemetry, resetStageTelemetry } from '../../app/telemetryBus.ts';
import {
  selectActiveComponentScope,
  selectActiveProject,
  selectEntityRows,
  selectProjectedBook,
  selectRenderStyle,
} from '../../app/selectors.ts';

export type StageEngineDeps = {
  getStageHost: () => StageHost | null;
  onStageHostReady?: (subscribe: (host: StageHost) => void) => () => void;
  getDpr?: () => number;
  /** Optional host-injected Vision cutout adapter (e.g. embedded dotwork-server CoreML / Qwen). */
  runCutout?: (dataUrl: string) => Promise<{ ok: boolean; maskDataUrl?: string | null; cutoutDataUrl?: string | null; ms?: number; error?: string }>;
  /** Optional host-injected capabilities probe (avoids hardcoded /api/render/capabilities when embedded). */
  checkCapabilities?: () => Promise<{ coreMLAvailable: boolean }>;
  /** Optional host-injected bundle export callback (e.g. native macOS Save dialog in Tauri). */
  onExportBundle?: (bundleJson: string, filename: string, destination: 'download' | 'embed') => void | Promise<void>;
  /** Optional session-backed full-project history controls (undo/redo/restore across AI turns & engines). */
  sessionUndo?: () => void | Promise<void>;
  sessionRedo?: () => void | Promise<void>;
  sessionRestoreHistory?: (cursor: number) => void | Promise<void>;
  /** Optional Paperclip AST mutation hooks for `pc.prop:*`, `pc.arg:*`, provenance reset, and Component Palette insertion. */
  onPcControlChange?: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
    seq?: number,
  ) => void | Promise<void>;
  onPcControlReset?: (targetId: string | null, controlId: string) => void | Promise<void>;
  onPcComponentInsert?: (componentName: string) => void | Promise<void>;
  onPcLayerMutate?: (ops: PcMutationOp[], label?: string) => void;
  /**
   * Session-routed hold placement edit (see `stage.holdTransformRoute`). `entry` is the cumulative
   * pending transform for `key`, or `null` when the gesture was cancelled.
   */
  onHoldTransform?: (change: {
    key: string;
    entry: PendingHoldTransform | null;
    controlId: string;
    coalesceKey?: string;
    gesturePhase?: SelectionGesturePhase;
  }) => void;
};

export const stageEngine: EngineCreator<DotworkState, DotworkEvent, StageEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  let activeHost: StageHost | null = null;
  let unsubscribeHost: (() => void) | null = null;
  let lastBookJson = '';
  let lastStyleJson = '';
  let lastHighlightKey = '';
  let exportSeq = 0;
  // Chronological undo/redo timelines: push on each edit and pop on undo/redo so interleaved
  // `session S1 -> host H1 -> session S2` edits unwind in exact chronological order (`S2 -> H1 -> S1`).
  const undoOrder: Array<'session' | 'host'> = [];
  const redoOrder: Array<'session' | 'host'> = [];
  let lastSessionCursor = -1;
  let lastSessionLen = 0;

  function triggerBrowserDownload(filename: string, href: string, revokeAfter = false) {
    if (typeof document === 'undefined') return;
    const a = document.createElement('a');
    a.href = href;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    if (revokeAfter) {
      setTimeout(() => URL.revokeObjectURL(href), 1500);
    }
  }

  function slugTitle(state: DotworkState): string {
    const title = selectActiveProject(state)?.title || 'dotwork';
    return title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'dotwork';
  }

  async function runCoreMLCutout(dataUrl: string) {
    if (deps.runCutout) {
      try {
        const res = await deps.runCutout(dataUrl);
        if (!res.ok || (!res.maskDataUrl && !res.cutoutDataUrl)) {
          dispatch({
            type: 'stage/cutoutFinished',
            ok: false,
            text: res.error || 'Vision cutout failed.',
          });
          return;
        }
        if (res.maskDataUrl) activeHost?.authoring?.setSlotAsset?.('mask', res.maskDataUrl, 'image/png');
        if (res.cutoutDataUrl) activeHost?.authoring?.setSlotAsset?.('source', res.cutoutDataUrl, 'image/png');
        const msLabel = typeof res.ms === 'number' ? `${Math.round(res.ms)}ms` : 'done';
        dispatch({
          type: 'stage/cutoutFinished',
          ok: true,
          text: `Vision foreground mask applied (${msLabel}).`,
        });
      } catch (err) {
        dispatch({
          type: 'stage/cutoutFinished',
          ok: false,
          text: err instanceof Error ? err.message : 'Vision cutout failed.',
        });
      }
      return;
    }
    if (typeof fetch !== 'function') {
      dispatch({ type: 'stage/cutoutFinished', ok: false, text: 'Cutout requires browser fetch.' });
      return;
    }
    try {
      const resp = await fetch('/api/render/cutout', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ dataUrl }),
      });
      const json = (await resp.json()) as {
        ok?: boolean;
        error?: string;
        ms?: number;
        faces?: number;
        maskDataUrl?: string;
        cutoutDataUrl?: string;
      };
      if (!resp.ok || !json.ok || !json.maskDataUrl) {
        dispatch({
          type: 'stage/cutoutFinished',
          ok: false,
          text: json.error || `Core ML cutout failed (${resp.status})`,
        });
        return;
      }
      activeHost?.authoring?.setSlotAsset?.('mask', json.maskDataUrl, 'image/png');
      const msLabel = typeof json.ms === 'number' ? `${Math.round(json.ms)}ms` : 'done';
      dispatch({
        type: 'stage/cutoutFinished',
        ok: true,
        text: `Core ML foreground mask applied (${msLabel}).`,
      });
    } catch (err) {
      dispatch({
        type: 'stage/cutoutFinished',
        ok: false,
        text: err instanceof Error ? err.message : 'Core ML cutout failed.',
      });
    }
  }

  if (deps.checkCapabilities) {
    void deps
      .checkCapabilities()
      .then((data) => {
        dispatch({
          type: 'stage/capabilitiesChecked',
          coreMLAvailable: Boolean(data?.coreMLAvailable),
        });
      })
      .catch(() => {
        dispatch({ type: 'stage/capabilitiesChecked', coreMLAvailable: false });
      });
  } else if (typeof document !== 'undefined' && typeof fetch === 'function') {
    void fetch('/api/render/capabilities')
      .then((r) => (r.ok ? r.json() : { coreMLAvailable: false }))
      .then((data: { coreMLAvailable?: boolean }) => {
        dispatch({
          type: 'stage/capabilitiesChecked',
          coreMLAvailable: Boolean(data?.coreMLAvailable),
        });
      })
      .catch((err) => {
        console.warn('[dotwork/stage] capabilities check unavailable:', err);
        dispatch({ type: 'stage/capabilitiesChecked', coreMLAvailable: false });
      });
  }

  function computeHighlight(state: DotworkState): {
    entityIds: string[] | null;
    mode: 'dim' | 'isolate';
  } {
    const compScope = selectActiveComponentScope(state);
    const focusedId = state.selection.focusedEntityId;
    if (compScope) {
      const mode: 'dim' | 'isolate' = compScope.viewMode === 'isolated' ? 'isolate' : 'dim';
      if (compScope.liveInstanceEntityId) {
        // For canvas particle/book hosts: `isolate` is handled via `focusedEntityId` -> `projectBook`,
        // while `dim` highlights the live instance + descendants via GPU focus mask.
        if (mode === 'isolate') {
          return { entityIds: null, mode: 'dim' };
        }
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
      // For layout/DOM hosts (e.g. HTML): dim or isolate sibling artboards around the component root!
      if (compScope.componentVirtId) {
        return { entityIds: [compScope.componentVirtId], mode };
      }
    }
    if (focusedId) {
      const rows = selectEntityRows(state);
      const focusedRow = rows.find((r) => r.id === focusedId);
      // When focusing a painted backplate, pass its id so rendererCore hides foreground particle dots cleanly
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
    // Highlight the selected entity plus all of its nested descendants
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

  let lastScopedVariantTarget: string | null = null;
  let lastScopedVariantKey = '';
  let lastInspectedNodeKey: string | undefined = undefined;
  let selectionRevSeq = 0;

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
    const selectionRev = ++selectionRevSeq;
    host.send({
      kind: 'inspectNodes',
      nodeIds,
      selectionRev,
    });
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

  let timelineRafId = 0;
  let timelineLastTs = 0;
  let timelineDirection: 1 | -1 = 1;

  function stopTimelineRaf() {
    if (timelineRafId && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(timelineRafId);
    }
    timelineRafId = 0;
    timelineLastTs = 0;
    timelineDirection = 1;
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
    // If replaying a `once` timeline already parked at the end, restart cleanly from 0.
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
        let candidate = prevTime + dt * timelineDirection;
        if (candidate >= dur) {
          candidate = Math.max(0, dur - (candidate - dur));
          timelineDirection = -1;
        } else if (candidate <= 0) {
          candidate = Math.min(dur, -candidate);
          timelineDirection = 1;
        }
        next = candidate;
        activeHost.send({ kind: 'seek', timeSeconds: next });
        dispatch({ type: 'stage/timelineTicked', timeSeconds: next });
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
    unsubscribeHost?.();
    unsubscribeHost = null;
    activeHost = null;
    lastBookJson = '';
    lastStyleJson = '';
    lastHighlightKey = '';
    lastScopedVariantKey = '';
    lastScopedVariantTarget = null;
    lastInspectedNodeKey = undefined;
  }

  function attachHost(host: StageHost) {
    if (activeHost === host) return;
    detachHost();
    activeHost = host;
    dispatch({ type: 'stage/hostAttached', hasAuthoring: Boolean(host.authoring) });
    const activeModes = getState().stage.activeDocVariants;
    if (activeModes.length > 0) {
      const val = activeModes.join(' ');
      if (host.authoring?.setControl) host.authoring.setControl('docVariants', val);
      else host.send({ kind: 'setControl', controlId: 'docVariants', value: val });
    }

    unsubscribeHost = host.subscribe((fact) => {
      switch (fact.kind) {
        case 'bookLoaded':
          publishStageTelemetry({ dotCount: fact.dotCount });
          dispatch({
            type: 'stage/loaded',
            sceneIndex: fact.sceneIndex,
            entities: fact.entities,
            rects: fact.rects,
            palette: fact.palette,
            dotCount: fact.dotCount,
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
          // High-frequency 60fps stats bypass the Immer state machine via telemetryBus.
          publishStageTelemetry({ fps: fact.fps, dotCount: fact.dotCount });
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
          // Skip redundant single-node dispatch if `computedBatchUpdated` already synced this node+rev.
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
          const pid = getState().workspace.openProjectId;
          if (pid) {
            dispatch({
              type: 'stage/boardSnapshotted',
              projectId: pid,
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
          deps.onPcLayerMutate?.(fact.ops, fact.label);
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
            dispatch({ type: 'stage/cutoutFinished', ok: false, text: 'Could not read source frame for cutout.' });
            return;
          }
          void runCoreMLCutout(fact.dataUrl);
          return;
        case 'outputCaptured': {
          if (!fact.dataUrl) {
            dispatch({ type: 'stage/exportFinished', ok: false, text: 'Could not capture PNG frame.' });
            return;
          }
          const name = `${slugTitle(getState())}.${fact.format}`;
          triggerBrowserDownload(name, fact.dataUrl);
          dispatch({ type: 'stage/exportFinished', ok: true, text: `Exported ${name}` });
          return;
        }
        case 'bundleExported': {
          if (!fact.bundleJson) {
            dispatch({ type: 'stage/exportFinished', ok: false, text: 'Bundle export returned empty payload.' });
            return;
          }
          const name = `${slugTitle(getState())}.dotwork`;
          if (deps.onExportBundle) {
            void Promise.resolve(deps.onExportBundle(fact.bundleJson, name, fact.destination)).then(() => {
              dispatch({ type: 'stage/exportFinished', ok: true, text: `Exported ${name}` });
            });
            return;
          }
          if (fact.destination === 'embed') {
            try {
              localStorage.setItem('dotwork.embed.bundle', fact.bundleJson);
            } catch (err) {
              console.warn('[dotwork/stage] could not store embed bundle in localStorage:', err);
            }
            if (typeof window !== 'undefined') {
              window.open('/render-embed/embed.html?from=studio', '_blank', 'noopener');
            }
            dispatch({ type: 'stage/exportFinished', ok: true, text: 'Opened live reader embed.' });
            return;
          }
          const blob = new Blob([fact.bundleJson], { type: 'application/json' });
          const url = URL.createObjectURL(blob);
          triggerBrowserDownload(name, url, true);
          dispatch({ type: 'stage/exportFinished', ok: true, text: `Exported ${name}` });
          return;
        }
        case 'exportFailed': {
          if (getState().stage.cutoutBusy) {
            dispatch({ type: 'stage/cutoutFinished', ok: false, text: fact.message });
          } else {
            dispatch({ type: 'stage/exportFinished', ok: false, text: fact.message });
          }
          return;
        }
        case 'framesCaptured':
          return;
      }
    });

    const state = getState();
    host.send({
      kind: 'mount',
      width: state.canvas.size.width,
      height: state.canvas.size.height,
      dpr: deps.getDpr ? deps.getDpr() : 1,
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
    const host = deps.getStageHost();
    if (host === activeHost) return activeHost;
    if (!host) {
      detachHost();
      return null;
    }
    attachHost(host);
    return activeHost;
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
        host.send({
          kind: 'setBook',
          book: projected,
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

  // Defer initial host attachment until `handleEvent` (`reconcileHost()`) or `onStageHostReady`
  // so discarded React StrictMode render-phase machines never leak live StageHost subscriptions.
  const stopWaitingForHost = deps.onStageHostReady?.((host) => attachHost(host));

  return {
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
          dpr: deps.getDpr ? deps.getDpr() : 1,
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

      if (host && state.selection.entityId !== before.selection.entityId) {
        syncInspectedNodeToHost(host, state);
      }

      if (host && state.selection.scopeStack !== before.selection.scopeStack) {
        syncScopedVariantsToHost(host, state);
      }

      if (
        state.stage.sessionHistoryCursor !== before.stage.sessionHistoryCursor ||
        state.stage.sessionHistory.length !== before.stage.sessionHistory.length
      ) {
        if (
          lastSessionCursor >= 0 &&
          state.stage.sessionHistoryCursor > lastSessionCursor &&
          state.stage.sessionHistory.length >= lastSessionLen
        ) {
          // Only push new local/user commits onto the undo timeline (avoid hijacking Cmd+Z with AI commits).
          const latest = state.stage.sessionHistory[state.stage.sessionHistoryCursor - 1];
          if (!latest || latest.by !== 'ai') {
            undoOrder.push('session');
            redoOrder.length = 0;
          }
        }
        lastSessionCursor = state.stage.sessionHistoryCursor;
        lastSessionLen = state.stage.sessionHistory.length;
      }
      if (
        event.type === 'ui/inspectorControlChanged' &&
        !event.controlId.startsWith('pc.') &&
        !event.controlId.startsWith('schemaArg.') &&
        !findStyleSchemaForControl(event.controlId) &&
        state.stage.pendingHoldTransforms === before.stage.pendingHoldTransforms
      ) {
        undoOrder.push('host');
        redoOrder.length = 0;
      }

      if (!host) return;

      if (event.type === 'store/hydrated') {
        const pid = state.workspace.openProjectId;
        const snap = pid ? state.stage.renderBoardsByProject[pid] : null;
        if (snap) {
          host.authoring?.hydrateSnapshot?.(snap);
        }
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
          if (event.cueId) {
            host.send({ kind: 'fireCue', cueId: event.cueId });
          }
          host.send({ kind: 'seek', timeSeconds: event.timeSeconds });
          return;
        case 'ui/driverChanged':
          host.send({ kind: 'setDriver', driver: event.driver, value: event.value });
          return;
        case 'ui/simReset':
          host.send({ kind: 'resetSim' });
          return;
        case 'ui/historyUndone': {
          const canSession = before.stage.sessionCanUndo && Boolean(deps.sessionUndo);
          const canHost = before.stage.authoringCanUndo && Boolean(host.authoring?.undo);
          let chosen: 'session' | 'host' | null = null;
          while (undoOrder.length > 0) {
            const top = undoOrder.pop()!;
            if ((top === 'session' && canSession) || (top === 'host' && canHost)) {
              chosen = top;
              break;
            }
          }
          if (!chosen) {
            if (canSession) chosen = 'session';
            else if (canHost) chosen = 'host';
          }
          if (chosen === 'host') {
            redoOrder.push('host');
            host.authoring?.undo?.();
          } else if (chosen === 'session') {
            redoOrder.push('session');
            void deps.sessionUndo?.();
          }
          return;
        }
        case 'ui/historyRedone': {
          const canSession = before.stage.sessionCanRedo && Boolean(deps.sessionRedo);
          const canHost = before.stage.authoringCanRedo && Boolean(host.authoring?.redo);
          let chosen: 'session' | 'host' | null = null;
          while (redoOrder.length > 0) {
            const top = redoOrder.pop()!;
            if ((top === 'session' && canSession) || (top === 'host' && canHost)) {
              chosen = top;
              break;
            }
          }
          if (!chosen) {
            if (canSession) chosen = 'session';
            else if (canHost) chosen = 'host';
          }
          if (chosen === 'host') {
            undoOrder.push('host');
            host.authoring?.redo?.();
          } else if (chosen === 'session') {
            undoOrder.push('session');
            void deps.sessionRedo?.();
          }
          return;
        }
        case 'ui/historyScrubbed':
          if (before.stage.sessionHistory.length > 0 && deps.sessionRestoreHistory) {
            void deps.sessionRestoreHistory(event.cursor);
          }
          return;
        case 'ui/paramsRolled':
          host.authoring?.rollParams?.(event.mode ?? state.stage.rollMode, event.groupId ?? null);
          return;
        case 'ui/variantSaved': {
          const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            deps.onHoldTransform?.({
              key,
              entry,
              controlId: 'scene.add',
              gesturePhase: 'end',
            });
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
          for (const id of event.variantIds) {
            next[id] = true;
          }
          host.send({ kind: 'setVariants', variants: next });
          return;
        }
        case 'ui/variantComboRemoved':
          host.authoring?.removeVariantCombo?.(event.comboId);
          return;
        case 'ui/variantsReset': {
          if (host.authoring?.setControl) {
            host.authoring.setControl('docVariants', '');
          } else {
            host.send({ kind: 'setControl', controlId: 'docVariants', value: '' });
          }
          const all = state.stage.playtest?.variants ?? [];
          const next: Record<string, boolean> = {};
          let hadFlagsOrGroups = false;
          for (const v of all) {
            if (v.kind === 'flag' || v.group || v.lifecycle === 'saved') {
              next[v.id] = false;
              hadFlagsOrGroups = true;
            }
          }
          if (hadFlagsOrGroups) {
            host.send({ kind: 'setVariants', variants: next });
          } else if (state.stage.playtest && state.stage.playtest.activeSceneIndex > 0) {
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
            deps.onHoldTransform?.({
              key,
              entry,
              controlId: 'scene.rename',
              gesturePhase: 'end',
            });
            return;
          }
          host.authoring?.renameVariant?.(event.variantId, event.label);
          return;
        }
        case 'ui/variantRemoved': {
          const key = holdTransformKey(before.stage.sceneIndex, '__scene_op__');
          const entry = state.stage.pendingHoldTransforms[key];
          if (entry && entry !== before.stage.pendingHoldTransforms[key]) {
            deps.onHoldTransform?.({
              key,
              entry,
              controlId: 'scene.remove',
              gesturePhase: 'end',
            });
            return;
          }
          host.authoring?.removeVariant?.(event.variantId);
          return;
        }
        case 'ui/variantOpenedAsCanvas':
          host.authoring?.spawnSurface?.(
            `canvas-${Date.now().toString(36)}`,
            { kind: 'variant', variantId: event.variantId },
          );
          return;
        case 'ui/inspectorLockToggled': {
          host.authoring?.toggleParamLock?.(event.controlId, event.locked);
          return;
        }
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
            deps.onHoldTransform?.({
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
            deps.onHoldTransform?.({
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
            // Lane 1 (0ms synchronous): stream live prop/arg/style preview straight into the active engine host.
            host.authoring?.previewControl?.(event.controlId, event.value, event.targetId);
            // Lane 2 (async coalesced): persist clean `.pc` AST mutation tagged with optimistic sequence fence.
            const key = `${event.targetId ?? ''}|${event.controlId}`;
            const seq = state.stage.liveControlOverrides[key]?.seq;
            void deps.onPcControlChange?.(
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
              if (!entry) {
                host.authoring?.clearPreviewControl?.(event.controlId, null);
              } else {
                host.authoring?.previewControl?.(event.controlId, event.value, null);
              }
              deps.onHoldTransform?.({
                key,
                entry: entry ?? null,
                controlId: event.controlId,
                coalesceKey: event.coalesceKey,
                gesturePhase: event.gesturePhase ?? (event.controlId === 'style.look' ? 'end' : undefined),
              });
              return;
            }
          }
          if (event.targetId) {
            // The reducer turned this into a session-routed hold/backplate transform preview (or cancelled it).
            const key = holdTransformKey(state.stage.sceneIndex, event.targetId);
            const entry = state.stage.pendingHoldTransforms[key];
            if (entry !== before.stage.pendingHoldTransforms[key]) {
              // Lane 1 (0ms zero-recompile preview): update live frame/backplate uniforms in-place.
              if (!entry) {
                host.authoring?.clearPreviewControl?.(undefined, event.targetId);
              } else {
                host.authoring?.previewControl?.(event.controlId, event.value, event.targetId);
              }
              deps.onHoldTransform?.({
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
        case 'ui/inspectorControlReset': {
          if (
            event.controlId.startsWith('pc.') ||
            event.controlId.startsWith('schemaArg.') ||
            Boolean(findStyleSchemaForControl(event.controlId))
          ) {
            void deps.onPcControlReset?.(event.targetId, event.controlId);
          }
          return;
        }
        case 'ui/pcComponentInserted': {
          void deps.onPcComponentInsert?.(event.componentName);
          return;
        }
        case 'ui/timelineEditRequested': {
          void host.applyTimelineEdit?.(event.command);
          return;
        }
        case 'ui/timelineSelected': {
          stopTimelineRaf();
          host.send({ kind: 'selectTimeline', timelineId: event.timelineId });
          return;
        }
        case 'ui/previewViewportWidthSelected': {
          const val = state.stage.previewViewportWidth ?? 0;
          if (host.authoring?.setControl) {
            host.authoring.setControl('previewViewportWidth', val);
          } else {
            host.send({ kind: 'setControl', controlId: 'previewViewportWidth', value: val });
          }
          return;
        }
        case 'ui/docVariantToggled': {
          const val = state.stage.activeDocVariants.join(' ');
          if (host.authoring?.setControl) {
            host.authoring.setControl('docVariants', val);
          } else {
            host.send({ kind: 'setControl', controlId: 'docVariants', value: val });
          }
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
          if (host.authoring?.setControl) {
            host.authoring.setControl('activeMountScope', val);
          } else {
            host.send({ kind: 'setControl', controlId: 'activeMountScope', value: val });
          }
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
};
