import type { MutableRefObject } from 'react';
import { createMachine, type Stamped } from '../app/machineTypes.ts';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type {
  InspectorControlValue,
  PersistedBoardSnapshot,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import { initialState, type DotworkState } from '../app/state.ts';
import type { DotworkEvent } from '../app/events.ts';
import { findStyleSchemaForControl } from '../app/inspector.ts';
import { rootReducer } from '../app/reducer.ts';
import { transitionEditSessionCore, type EditSessionState } from '../app/designerCore.ts';
import { selectActiveVariantCombo } from '../app/selectors.ts';
import type { StudioProject } from '../app/projectFactories.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import { buildStudioFocus, captureCanvasPngAsync } from '../session/focusAndPatch.ts';
import { formatAgentStepBadge } from '../session/agentUi.ts';
import type { WorkspaceChannelClient } from '../session/channelClient.ts';
import type { DotworkSessionClient } from '../session/client.ts';
import {
  buildBrushworkTransformParams,
  type createHoldTransformCommitter,
} from '../session/brushworkTransform.ts';
import {
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from '../session/pcLayerTree.ts';
import {
  buildInsertComponentOp,
  buildPcControlMutations,
  buildPcResetMutations,
  findComponentForSelection,
} from '../session/pcInspector.ts';
import type {
  ExportDotworkResult,
  ParticipantPresence,
  PcDiagnosticItem,
  PcMutationOp,
  StudioRecentEdit,
  StudioSessionSnapshot,
  StudioTrigger,
} from '../session/types.ts';
import { FALLBACK_BOOK } from '../domains/catalog/loader.ts';
import { catalogEngine } from '../domains/catalog/engine.ts';
import { stageEngine } from '../domains/stage/engine.ts';
import { stageSessionSyncEngine } from '../domains/stage/pcSyncEngine.ts';
import { storeEngine } from '../domains/store/engine.ts';
import { designerEngine } from '../domains/designer/engine.ts';
import { logEngine } from '../domains/log/engine.ts';
import { roomEngine } from '../domains/notes/roomEngine.ts';
import { pipelineEngine } from '../domains/pipeline/engine.ts';
import { sessionEngine } from '../domains/session/engine.ts';
import { channelEngine } from '../domains/session/channelEngine.ts';
import { workspaceEngine } from '../domains/workspace/engine.ts';
import { hostBridgeEngine } from '../session/hostBridgeEngine.ts';
import type { EmbeddedEngineDeps, StudioSelectionContext } from './studioTypes.ts';

export type StudioMachine = ReturnType<
  typeof createMachine<DotworkState, DotworkEvent, EmbeddedEngineDeps>
>;

export interface PcScrubQueue {
  inFlight: boolean;
  inFlightPromise?: Promise<void> | null;
  generation?: number;
  timer: ReturnType<typeof setTimeout> | null;
  flush: (() => Promise<void> | void) | null;
  pending: Map<
    string,
    {
      targetId: string | null;
      controlId: string;
      value: InspectorControlValue;
      seq?: number;
    }
  >;
}

export interface CreateStudioMachineOptions {
  project: StudioProject;
  layout: 'full' | 'slim' | 'canvas';
  initialSnapshot: PersistedBoardSnapshot | null;
  sessionClient: DotworkSessionClient | null;
  endpoint?: string;
  fetchImpl?: typeof fetch;
  bookLoader?: (project: StudioProject) => Promise<BookDocument | null>;
  windowId: string | null;
  windowBound: boolean;
  enableSelfHostHmr: boolean;
  activeEngineId?: string | null;
  engineRegistry: RenderEngineRegistry;
  recordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  notifySessionMutated: (
    snap: StudioSessionSnapshot,
    reason: 'resynthesized' | 'restored' | 'turn',
  ) => void;
  refs: {
    machineRef: MutableRefObject<StudioMachine | null>;
    projectRef: MutableRefObject<StudioProject>;
    sessionIdRef: MutableRefObject<string | null>;
    channelClientRef: MutableRefObject<WorkspaceChannelClient | null>;
    machineDispatchRef: MutableRefObject<((ev: DotworkEvent) => void) | null>;
    syncSnapshotRef: MutableRefObject<((snap: StudioSessionSnapshot) => void) | null>;
    reloadRoutedBookRef: MutableRefObject<() => Promise<void>>;
    recentEditsRef: MutableRefObject<StudioRecentEdit[]>;
    localCursorRef: MutableRefObject<[number, number] | null>;
    boardElsRef: MutableRefObject<Map<string, HTMLElement>>;
    surfaceRef: MutableRefObject<HTMLElement | null>;
    hostRef: MutableRefObject<StageHost | null>;
    hostWaitersRef: MutableRefObject<Set<(host: StageHost) => void>>;
    schedulePresenceSyncRef: MutableRefObject<((forcePreview?: boolean) => void) | null>;
    handleSelectPcPageRef: MutableRefObject<
      | ((
          path: string,
          focusComponent?: string,
          focusNodeId?: string,
          opts?: { preserveFollow?: boolean },
        ) => void)
      | null
    >;
    handlePcLayerMutateRef: MutableRefObject<
      ((op: PcMutationOp | PcMutationOp[], label?: string) => void) | null
    >;
    pcScrubQueueRef: MutableRefObject<PcScrubQueue>;
    draggingControlsRef: MutableRefObject<Set<string>>;
    editSessionRef: MutableRefObject<EditSessionState>;
    holdTransformCommitterRef: MutableRefObject<
      ReturnType<typeof createHoldTransformCommitter> | null
    >;
    onPresenceChangeRef: MutableRefObject<((peers: ParticipantPresence[]) => void) | undefined>;
    onSelectionContextRef: MutableRefObject<((ctx: StudioSelectionContext) => void) | undefined>;
    onRightTabChangeRef: MutableRefObject<((tab: RightPanelTab) => void) | undefined>;
    onDirtyRef: MutableRefObject<(() => void) | undefined>;
    onTriggersChangeRef: MutableRefObject<((triggers: StudioTrigger[]) => void) | undefined>;
    onSelectTriggerRef: MutableRefObject<((triggerId: string) => void) | undefined>;
    onExportRef: MutableRefObject<
      ((result: ExportDotworkResult) => void | Promise<void>) | undefined
    >;
  };
}

/**
 * Assemble the core Studio state machine with all 11 embedded domain engines wired to the
 * active session client, host refs, and coalesced Paperclip/Brushwork commit queues.
 */
export function createStudioMachine(opts: CreateStudioMachineOptions): StudioMachine {
  const {
    project,
    layout,
    initialSnapshot,
    sessionClient,
    endpoint,
    fetchImpl,
    bookLoader,
    windowId,
    windowBound,
    enableSelfHostHmr,
    activeEngineId,
    engineRegistry,
    recordRecentEdit,
    notifySessionMutated,
    refs,
  } = opts;

  refs.hostWaitersRef.current.clear();
  const kept: Stamped<DotworkEvent>[] = [];

  const seedState: DotworkState = {
    ...initialState,
    workspace: {
      ...initialState.workspace,
      screen: 'workspace',
      openProjectId: project.id,
      projects: [project],
      leftPanelOpen: layout === 'full',
      rightPanelOpen: layout !== 'canvas',
    },
    stage: {
      ...initialState.stage,
      renderBoardsByProject: initialSnapshot ? { [project.id]: initialSnapshot } : {},
    },
    session: {
      ...initialState.session,
      activePcPath: project.pcPath ?? null,
    },
  };

  const createdMachine = createMachine<DotworkState, DotworkEvent, EmbeddedEngineDeps>({
    reducer: rootReducer,
    engines: [
      catalogEngine,
      stageEngine,
      stageSessionSyncEngine,
      storeEngine,
      designerEngine,
      pipelineEngine,
      logEngine,
      roomEngine,
      sessionEngine,
      channelEngine,
      workspaceEngine,
      hostBridgeEngine,
    ],
    initialState: seedState,
    deps: {
      sessionClient,
      fetchImpl,
      standardsEndpoint: endpoint ? `${endpoint.replace(/\/+$/, '')}/standards` : undefined,
      windowId,
      windowBound,
      onChannelClientChanged: (client) => {
        refs.channelClientRef.current = client;
      },
      onPresenceChange: (peers) => {
        refs.onPresenceChangeRef.current?.(peers);
      },
      onRoomEntryUpdated: (message) => {
        const pid = refs.projectRef.current?.id ?? '';
        if (pid) {
          refs.machineDispatchRef.current?.({
            type: 'notes/roomEntryUpdated',
            projectId: pid,
            message,
          });
        }
      },
      onSnapshotRefreshRequested: () => {
        if (!sessionClient) return;
        void sessionClient
          .getSnapshot()
          .then((snap) => refs.syncSnapshotRef.current?.(snap))
          .catch(() => {});
      },
      getProjectId: () => refs.projectRef.current.id,
      getSessionId: () => refs.sessionIdRef.current,
      getFallbackPcPath: () => refs.projectRef.current.pcPath ?? null,
      enableSelfHostHmr,
      buildFocusContext: (state, focusOpts) =>
        buildStudioFocus(state, refs.recentEditsRef.current, {
          activePcPath: state.session.activePcPath ?? refs.projectRef.current.pcPath ?? null,
          cursor: refs.localCursorRef.current,
          includeLiveUi: focusOpts?.includeLiveUi ?? false,
        }),
      capturePresencePng: (state) => {
        const resolveFallbackCanvas = (): HTMLCanvasElement | null => {
          const activeId = state.stage.activeCanvasId;
          const boardEl =
            (activeId ? refs.boardElsRef.current.get(activeId) : null) ??
            refs.boardElsRef.current.values().next().value ??
            null;
          const boardCanvas =
            typeof HTMLCanvasElement !== 'undefined' && boardEl instanceof HTMLCanvasElement
              ? boardEl
              : ((boardEl?.querySelector('canvas') as HTMLCanvasElement | null) ?? null);
          return (
            boardCanvas ??
            (refs.surfaceRef.current?.querySelector('canvas') as HTMLCanvasElement | null) ??
            null
          );
        };
        const hostCapture = refs.hostRef.current?.captureFrame;
        if (hostCapture) {
          return hostCapture({ format: 'png' })
            .then((res) => res?.dataUrl ?? null)
            .catch(() => {
              const candidate = resolveFallbackCanvas();
              if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
              return captureCanvasPngAsync(candidate);
            });
        }
        const candidate = resolveFallbackCanvas();
        if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
        return captureCanvasPngAsync(candidate);
      },
      registerPresenceSync: (fn) => {
        refs.schedulePresenceSyncRef.current = fn;
      },
      onFollowSwitchPcPage: (path, targetNodeId) => {
        refs.handleSelectPcPageRef.current?.(path, targetNodeId, undefined, {
          preserveFollow: true,
        });
      },
      onSelectionContext: (ctx) => refs.onSelectionContextRef.current?.(ctx),
      onRightTabChange: (tab) => refs.onRightTabChangeRef.current?.(tab),
      onDirty: () => refs.onDirtyRef.current?.(),
      onTriggersChange: (triggers) => refs.onTriggersChangeRef.current?.(triggers),
      onSelectTrigger: (triggerId) => refs.onSelectTriggerRef.current?.(triggerId),
      recordRecentEdit,
      loadBook: async (proj) => {
        let book: BookDocument | null = null;
        if (bookLoader) {
          book = await bookLoader(proj);
        } else {
          const pcPath =
            proj.pcPath ?? refs.machineRef.current?.getState().session.activePcPath ?? null;
          if (sessionClient && pcPath && proj.engine === 'particle') {
            try {
              const compiled = await sessionClient.compilePcFile(pcPath);
              const payload = compiled?.payload as BookDocument | null | undefined;
              if (payload && typeof payload === 'object' && Array.isArray(payload.scenes)) {
                book = payload;
                if (Array.isArray(compiled?.diagnostics)) {
                  refs.machineRef.current?.dispatch({
                    type: 'stage/pcDiagnosticsSynced',
                    diagnostics: compiled.diagnostics as PcDiagnosticItem[],
                  });
                }
              }
            } catch {
              /* fall through to legacy assets/book.json */
            }
          }
          if (!book && endpoint) {
            try {
              const doFetch = fetchImpl ?? globalThis.fetch;
              const cleanEndpoint = endpoint.replace(/\/$/, '');
              const res = await doFetch(`${cleanEndpoint}/assets/book.json`);
              if (res.ok) {
                book = (await res.json()) as BookDocument;
              }
            } catch {
              /* fall back to built-in book when session has no embedded book.json */
            }
          }
        }
        const resolved = book ?? structuredClone(FALLBACK_BOOK);
        return {
          book: resolved,
          sceneIndex: proj.sceneIndex ?? 0,
        };
      },
      getStageHost: () => refs.hostRef.current,
      onStageHostReady: (cb) => {
        refs.hostWaitersRef.current.add(cb);
        return () => refs.hostWaitersRef.current.delete(cb);
      },
      getDpr: () => (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1),
      log: { kept, limit: 500 },
      ids: () => crypto.randomUUID(),
      // Disable legacy standalone store polling in embedded Studio mode
      enabled: false,
      // Inject session-backed CoreML / Qwen Vision cutout & capabilities
      checkCapabilities: async () => {
        if (!sessionClient) return { coreMLAvailable: false };
        const caps = await sessionClient.getCapabilities();
        return { coreMLAvailable: Boolean(caps?.vision?.ready) };
      },
      runCutout: async (dataUrl) => {
        if (!sessionClient) return { ok: false, error: 'No session Vision backend connected.' };
        const t0 = performance.now();
        const res = await sessionClient.runVision(dataUrl, 'cutout', 'source');
        return {
          ok: true,
          maskDataUrl: res.maskDataUrl,
          cutoutDataUrl: res.cutoutDataUrl,
          ms: performance.now() - t0,
        };
      },
      onExportBundle: async (bundleJson, filename) => {
        // Flush and await any active in-flight placement or PC scrub commits before exporting.
        await refs.pcScrubQueueRef.current.flush?.();
        await refs.pcScrubQueueRef.current.inFlightPromise?.catch(() => {});
        refs.holdTransformCommitterRef.current?.flush();
        await refs.holdTransformCommitterRef.current?.whenIdle();
        if (sessionClient) {
          try {
            const exported = await sessionClient.exportDotwork();
            await refs.onExportRef.current?.(exported);
            return;
          } catch {
            /* fall through to direct bundleJson export */
          }
        }
        const bytes = new TextEncoder().encode(bundleJson);
        await refs.onExportRef.current?.({ filename, skinHash: '', bytes });
      },
      sessionUndo: async () => {
        if (!sessionClient) return;
        const queue = refs.pcScrubQueueRef.current;
        queue.generation = (queue.generation ?? 0) + 1;
        if (queue.timer) {
          clearTimeout(queue.timer);
          queue.timer = null;
        }
        queue.pending.clear();
        if (refs.editSessionRef.current.active) {
          refs.editSessionRef.current = transitionEditSessionCore(refs.editSessionRef.current, {
            type: 'cancel',
          }).state;
        }
        await queue.inFlightPromise?.catch(() => {});
        refs.holdTransformCommitterRef.current?.cancelAll();
        refs.hostRef.current?.authoring?.clearPreviewControl?.();
        const res = await sessionClient.undo();
        refs.syncSnapshotRef.current?.(res.snapshot);
        void refs.reloadRoutedBookRef.current();
        if (res.restored) {
          notifySessionMutated(res.snapshot, 'restored');
        }
      },
      sessionRedo: async () => {
        if (!sessionClient) return;
        const queue = refs.pcScrubQueueRef.current;
        queue.generation = (queue.generation ?? 0) + 1;
        if (queue.timer) {
          clearTimeout(queue.timer);
          queue.timer = null;
        }
        queue.pending.clear();
        if (refs.editSessionRef.current.active) {
          refs.editSessionRef.current = transitionEditSessionCore(refs.editSessionRef.current, {
            type: 'cancel',
          }).state;
        }
        await queue.inFlightPromise?.catch(() => {});
        refs.holdTransformCommitterRef.current?.cancelAll();
        refs.hostRef.current?.authoring?.clearPreviewControl?.();
        const res = await sessionClient.redo();
        refs.syncSnapshotRef.current?.(res.snapshot);
        void refs.reloadRoutedBookRef.current();
        if (res.restored) {
          notifySessionMutated(res.snapshot, 'restored');
        }
      },
      sessionRestoreHistory: async (cursor) => {
        if (!sessionClient) return;
        const queue = refs.pcScrubQueueRef.current;
        queue.generation = (queue.generation ?? 0) + 1;
        if (queue.timer) {
          clearTimeout(queue.timer);
          queue.timer = null;
        }
        queue.pending.clear();
        if (refs.editSessionRef.current.active) {
          refs.editSessionRef.current = transitionEditSessionCore(refs.editSessionRef.current, {
            type: 'cancel',
          }).state;
        }
        await queue.inFlightPromise?.catch(() => {});
        refs.holdTransformCommitterRef.current?.cancelAll();
        refs.hostRef.current?.authoring?.clearPreviewControl?.();
        const res = await sessionClient.restoreHistory({ cursor });
        refs.syncSnapshotRef.current?.(res.snapshot);
        void refs.reloadRoutedBookRef.current();
        if (res.restored) {
          notifySessionMutated(res.snapshot, 'restored');
        }
      },
      onPcControlChange: async (targetId, controlId, value, coalesceKey, seq) => {
        if (!sessionClient) return;
        const executePcControlChange = async (
          tId: string | null,
          cId: string,
          val: InspectorControlValue,
          commitSeq?: number,
        ) => {
          const st = refs.machineRef.current?.getState();
          const iface = st?.stage.pcInterface ?? null;
          const inspected = st?.stage.pcInspectedNode ?? null;
          const activeNode = inspected;
          const parentPcPath =
            st?.session.pcTree?.entry ??
            iface?.entry ??
            refs.projectRef.current.pcPath ??
            'brushwork.pc';
          const scopeStack = st?.selection.scopeStack ?? [];
          const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
          const isPropDefControl =
            cId.startsWith('pc.prop:') ||
            cId.startsWith('pc.optprop:') ||
            cId.startsWith('pc.unionprop:');
          const activeStyleSchema = findStyleSchemaForControl(
            cId,
            activeScope?.targetId ?? iface?.target,
          );
          const isEngineStyleControl = Boolean(activeStyleSchema);
          const editingChildProp = Boolean(activeScope && isPropDefControl);
          if ((editingChildProp || isEngineStyleControl) && activeScope?.readOnly) {
            console.warn(
              `[dotwork] Blocked mutation on read-only external mount "${activeScope.sourceFile}".`,
            );
            return;
          }
          const targetPcPath =
            (editingChildProp || isEngineStyleControl) && activeScope?.sourceFile
              ? activeScope.sourceFile
              : parentPcPath;
          const variantCombo = st ? selectActiveVariantCombo(st) : [];
          const match = findComponentForSelection(iface, activeNode, tId);
          const ops = buildPcControlMutations(cId, val, {
            elementId: inspected?.sourceId ?? tId,
            componentName:
              editingChildProp && activeScope
                ? activeScope.label
                : (match?.component.name ?? tId),
            iface,
            node: activeNode,
            variantCombo,
            styleSchema: activeStyleSchema,
          });
          const overrideKey = `${tId ?? ''}|${cId}`;
          if (ops.length === 0) {
            if (typeof commitSeq === 'number') {
              refs.machineRef.current?.dispatch({
                type: 'stage/liveControlCommitted',
                key: overrideKey,
                seq: commitSeq,
              });
            }
            return;
          }
          const snap = await sessionClient.mutatePc(targetPcPath, ops);
          refs.syncSnapshotRef.current?.(snap);
          const inspectVirtId =
            inspected?.virtId ??
            resolveScopedInspectVirtId(
              st?.session.pcTree,
              tId,
              st?.stage.sceneIndex,
              st?.selection.selectedRef?.mountPath,
            );
          const activeVariants = st ? selectActiveVariantCombo(st) : [];
          const [refreshedIface, refreshedInspected] = await Promise.all([
            sessionClient.getPcInterface(parentPcPath),
            inspectVirtId
              ? sessionClient
                  .inspectPcNode({
                    entry: parentPcPath,
                    virtId: inspectVirtId,
                    activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
                  })
                  .catch(() => null)
              : Promise.resolve(null),
          ]);
          if (refreshedIface) {
            refs.machineRef.current?.dispatch({
              type: 'stage/pcInterfaceSynced',
              pcInterface: refreshedIface,
            });
          }
          if (refreshedInspected) {
            refs.machineRef.current?.dispatch({
              type: 'stage/pcInspectedSynced',
              pcInspectedNode: refreshedInspected,
            });
          }
          if (typeof commitSeq === 'number') {
            const latestSeq =
              refs.machineRef.current?.getState().stage.liveControlOverrides[overrideKey]?.seq;
            if (latestSeq === commitSeq) {
              refs.hostRef.current?.authoring?.clearPreviewControl?.(cId, tId);
            }
            refs.machineRef.current?.dispatch({
              type: 'stage/liveControlCommitted',
              key: overrideKey,
              seq: commitSeq,
            });
          }
        };

        // Two-lane persistence: live preview runs synchronously at 0ms in stageEngine, while
        // AST writes are trailing-debounced during active drags (140ms) and single-flight
        // coalesced so pointer release always commits cleanly with zero slider jumps.
        const queue = refs.pcScrubQueueRef.current;
        const pendingKey = `${targetId ?? ''}::${controlId}`;
        const drainQueue = async () => {
          if (queue.inFlight) return;
          const runGen = queue.generation ?? 0;
          queue.inFlight = true;
          const run = (async () => {
            try {
              while (queue.pending.size > 0) {
                if ((queue.generation ?? 0) !== runGen) {
                  queue.pending.clear();
                  break;
                }
                const batch = Array.from(queue.pending.values());
                queue.pending.clear();
                for (const next of batch) {
                  if ((queue.generation ?? 0) !== runGen) break;
                  try {
                    await executePcControlChange(
                      next.targetId,
                      next.controlId,
                      next.value,
                      next.seq,
                    );
                  } catch (err) {
                    // Revert transient live preview and surface write failure so Inspector never
                    // stays pinned to an unpersisted value.
                    const overrideKey = `${next.targetId ?? ''}|${next.controlId}`;
                    refs.hostRef.current?.authoring?.clearPreviewControl?.(
                      next.controlId,
                      next.targetId,
                    );
                    if (typeof next.seq === 'number') {
                      refs.machineRef.current?.dispatch({
                        type: 'stage/liveControlCommitted',
                        key: overrideKey,
                        seq: next.seq,
                      });
                    }
                    const detail = err instanceof Error ? err.message : String(err);
                    refs.machineRef.current?.dispatch({
                      type: 'store/noticeShown',
                      kind: 'error',
                      text: `Could not save ${next.controlId}: ${detail}`,
                    });
                  }
                }
              }
            } finally {
              queue.inFlight = false;
              queue.inFlightPromise = null;
            }
          })();
          queue.inFlightPromise = run;
          await run;
        };
        queue.flush = async () => {
          if (queue.timer) {
            clearTimeout(queue.timer);
            queue.timer = null;
          }
          if (queue.pending.size > 0 && !queue.inFlight) {
            await drainQueue();
          } else if (queue.inFlightPromise) {
            await queue.inFlightPromise;
          }
        };

        if (coalesceKey && refs.draggingControlsRef.current.has(controlId)) {
          const activeEdit = refs.editSessionRef.current.active;
          const docGen = refs.machineRef.current?.getState()?.session.pcTree?.revision ?? 0;
          if (activeEdit) {
            const prevRes = transitionEditSessionCore(refs.editSessionRef.current, {
              type: 'preview',
              editId: activeEdit.editId,
              docGeneration: docGen,
              values: { [controlId]: value },
            });
            refs.editSessionRef.current = prevRes.state;
          }
          queue.pending.set(pendingKey, { targetId, controlId, value, seq });
          const liveTarget = refs.machineRef.current?.getState()?.stage.pcInterface?.target;
          const hasLiveCssScrub =
            Boolean(refs.hostRef.current?.authoring?.previewControl) &&
            (Boolean(findStyleSchemaForControl(controlId, liveTarget)) ||
              controlId.startsWith('pc.arg:') ||
              controlId.startsWith('pc.prop:'));
          if (hasLiveCssScrub) {
            if (queue.timer) {
              clearTimeout(queue.timer);
              queue.timer = null;
            }
            return;
          }
          if (queue.timer) clearTimeout(queue.timer);
          queue.timer = setTimeout(() => {
            queue.timer = null;
            void drainQueue();
          }, 140);
          return;
        }
        if (queue.timer) {
          clearTimeout(queue.timer);
          queue.timer = null;
        }
        queue.pending.set(pendingKey, { targetId, controlId, value, seq });
        await drainQueue();
      },
      onPcControlReset: async (targetId, controlId) => {
        if (!sessionClient) return;
        const st = refs.machineRef.current?.getState();
        const iface = st?.stage.pcInterface ?? null;
        const inspected = st?.stage.pcInspectedNode ?? null;
        const activeNode = inspected;
        const parentPcPath =
          st?.session.pcTree?.entry ??
          iface?.entry ??
          refs.projectRef.current.pcPath ??
          'brushwork.pc';
        const scopeStack = st?.selection.scopeStack ?? [];
        const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
        const effectiveControlId =
          activeScope && controlId.startsWith('pc.prop:')
            ? `pc.arg:${controlId.slice('pc.prop:'.length)}`
            : controlId;
        const outerMountNode = activeScope?.instanceVirtId
          ? resolvePcNodeByRuntimeId(st?.session.pcTree, activeScope.instanceVirtId)
          : null;
        const variantCombo = st ? selectActiveVariantCombo(st) : [];
        const activeStyleSchema = findStyleSchemaForControl(
          effectiveControlId,
          activeScope?.targetId ?? iface?.target,
        );
        const isEngineStyleControl = Boolean(activeStyleSchema);
        const ops = buildPcResetMutations(effectiveControlId, {
          elementId: isEngineStyleControl
            ? (inspected?.sourceId ?? targetId)
            : (outerMountNode?.sourceId ?? inspected?.sourceId ?? targetId),
          node: activeNode,
          iface,
          variantCombo,
          styleSchema: activeStyleSchema,
          targetId: activeScope?.targetId ?? iface?.target,
        });
        if (ops.length === 0) return;
        const targetPcPath =
          isEngineStyleControl && activeScope?.sourceFile ? activeScope.sourceFile : parentPcPath;
        const snap = await sessionClient.mutatePc(targetPcPath, ops);
        refs.syncSnapshotRef.current?.(snap);
        const refreshed = await sessionClient.getPcInterface(parentPcPath);
        if (refreshed) {
          refs.machineRef.current?.dispatch({
            type: 'stage/pcInterfaceSynced',
            pcInterface: refreshed,
          });
        }
      },
      onPcComponentInsert: async (componentName) => {
        if (!sessionClient) return;
        const st = refs.machineRef.current?.getState();
        const iface = st?.stage.pcInterface ?? null;
        const pcPath = iface?.entry ?? refs.projectRef.current.pcPath ?? 'brushwork.pc';
        const comps = iface?.components ?? [];
        const rootComp =
          comps.find((c) => c.file === pcPath && c.isDocumentRoot) ??
          comps.find((c) => c.file === pcPath && c.isPublic) ??
          comps.find((c) => c.file === pcPath) ??
          comps[0];
        const parentId = rootComp?.rootSourceId;
        if (!parentId) return;
        const plan = resolveComponentInsertPlan(componentName, iface, pcPath);
        const ops: PcMutationOp[] = [];
        if (plan.ensureImport) ops.push(plan.ensureImport);
        ops.push(
          buildInsertComponentOp(parentId, plan.tag, {
            namespace: plan.namespace,
          }),
        );
        const snap = await sessionClient.mutatePc(
          pcPath,
          ops,
          'designer',
          `Insert ${componentName}`,
        );
        refs.syncSnapshotRef.current?.(snap);
        const refreshed = await sessionClient.getPcInterface(pcPath);
        if (refreshed) {
          refs.machineRef.current?.dispatch({
            type: 'stage/pcInterfaceSynced',
            pcInterface: refreshed,
          });
        }
      },
      onPcLayerMutate: (ops, label) => {
        if (refs.machineRef.current !== createdMachine) return;
        refs.handlePcLayerMutateRef.current?.(ops, label);
      },
      onHoldTransform: ({ key, entry, controlId, coalesceKey, gesturePhase }) => {
        const committer = refs.holdTransformCommitterRef.current;
        if (!committer || refs.machineRef.current !== createdMachine) return;
        if (!entry) {
          committer.cancel(key);
          return;
        }
        const st = createdMachine.getState();
        const route = st.stage.holdTransformRoute;
        const params = route
          ? buildBrushworkTransformParams(route.path, st.stage.baseBook, entry)
          : null;
        if (!params) {
          committer.cancel(key);
          createdMachine.dispatch({ type: 'stage/holdTransformSettled', key, seq: entry.seq });
          createdMachine.dispatch({
            type: 'store/noticeShown',
            kind: 'error',
            text: `Could not save ${entry.entityId} placement: not found in the loaded Book.`,
          });
          return;
        }
        const final = gesturePhase
          ? gesturePhase === 'end'
          : !(coalesceKey && refs.draggingControlsRef.current.has(controlId));
        committer.submit({ key, seq: entry.seq, params }, final);
      },
      onRoomCreateThread: async (req) => {
        if (!sessionClient) return;
        await sessionClient.createRoomThread(req);
      },
      onRoomPostMessage: async (req) => {
        if (!sessionClient) return;
        await sessionClient.postRoomMessage(req.threadId, req.text, req.messageId);
      },
      onRoomResolveThread: async (req) => {
        if (!sessionClient) return;
        await sessionClient.resolveRoomThread(req.threadId, req.resolved ? 'resolved' : 'open');
      },
      onRoomCancelThread: async (threadId) => {
        if (refs.channelClientRef.current) {
          try {
            await refs.channelClientRef.current.requestCancel(threadId);
            return;
          } catch {
            /* fall back to HTTP route if WS is reconnecting */
          }
        }
        if (!sessionClient) return;
        await sessionClient.cancelRoomThread(threadId);
      },
      onRoomRevertTx: async ({ txId, txGroupId }) => {
        if (!sessionClient) return;
        if (txGroupId && refs.channelClientRef.current) {
          try {
            await refs.channelClientRef.current.revertGroup(txGroupId);
            const snap = await sessionClient.getSnapshot();
            refs.syncSnapshotRef.current?.(snap);
            return;
          } catch {
            /* fall back to direct tx.revert */
          }
        }
        const snap = await sessionClient.revertTx(txId);
        refs.syncSnapshotRef.current?.(snap);
      },
      onRoomTyping: async ({ threadId, typing }) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.typing(threadId || 'main', typing ? 3500 : 0);
      },
      onRoomAnswerPrompt: async (req) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.answerPrompt({ ...req, appendReply: true });
      },
      onRoomSelectGallery: async ({ entryId, galleryId, itemId }) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.selectGallery(entryId, galleryId, itemId);
      },
      onRoomReact: async ({ entryId, emoji }) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.react(entryId, emoji);
      },
      onRoomMarkRead: async ({ threadId, lastEntryId }) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.markRead(threadId, lastEntryId);
      },
      onThreadUploadFile: async ({ threadId, file }) => {
        const ch = refs.channelClientRef.current;
        if (!ch) return;
        const uploaded = await ch.uploadBlob(
          file,
          file.name || 'attachment',
          file.type || 'application/octet-stream',
        );
        await ch.postThreadEntry({
          threadId,
          text: `Attached ${uploaded.blob.name}`,
          attachments: [uploaded.blob],
          blocks: [{ type: 'attachment', blob: uploaded.blob }],
        });
      },
      onDoodleLiveStroke: (liveStroke) => {
        refs.channelClientRef.current?.publishVolatile({ liveStroke });
      },
      onDoodleStrokeCommit: async (req) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.doodleUpsertStroke(req);
      },
      onDoodleEraseStroke: async (strokeId) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.doodleEraseStroke(strokeId);
      },
      onDoodleClear: async (document) => {
        if (!refs.channelClientRef.current) return;
        await refs.channelClientRef.current.doodleClear(document);
      },
      supportsFrameCapture: () =>
        Boolean(
          activeEngineId && engineRegistry.get(activeEngineId)?.capabilities?.supportsFrameCapture,
        ),
      sessionStatus: async () => {
        if (!sessionClient) {
          return {
            ready: false,
            provider: null,
            model: null,
            fastModel: null,
            availableModels: [],
          };
        }
        const caps = await sessionClient.getCapabilities();
        return {
          ready: Boolean(caps?.designer?.ready),
          provider: caps?.designer?.provider ?? null,
          model: caps?.designer?.model ?? null,
          fastModel: caps?.designer?.fastModel ?? null,
          availableModels: caps?.designer?.availableModels ?? [],
        };
      },
      sessionTurn: async (prompt, frames, threadId, runSettings) => {
        if (!sessionClient) throw new Error('No session LLM backend connected.');
        refs.machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
        const res = await sessionClient.designerTurn(
          prompt,
          frames,
          threadId || runSettings
            ? {
                ...(threadId ? { threadId } : {}),
                ...(runSettings ? { runSettings } : {}),
              }
            : undefined,
        );
        refs.machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
        refs.syncSnapshotRef.current?.(res.snapshot);
        if (res.resynthesized) {
          notifySessionMutated(res.snapshot, 'resynthesized');
        } else {
          notifySessionMutated(res.snapshot, 'turn');
        }
        return {
          reply: res.reply,
          provider: res.provider,
          model: res.model,
          patch: res.patch as {
            setParams?: Record<string, unknown>;
            setRoles?: Record<string, string>;
            setScene?: string | null;
            fireCue?: string | null;
          },
          quickReplies: res.quickReplies,
          agentSteps: res.agentSteps?.map(formatAgentStepBadge),
        };
      },
      sessionSteer: async (text, threadId) => {
        if (!sessionClient) return { steeredActiveTurn: false };
        const res = await sessionClient.steerDesignerTurn(text, threadId);
        return { steeredActiveTurn: res.steeredActiveTurn };
      },
      sessionCancel: async () => {
        if (!sessionClient) return;
        await sessionClient.cancelDesignerTurn();
        refs.machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
      },
      sessionCancelWorker: async (runId, workerId) => {
        if (!sessionClient) return;
        await sessionClient.cancelShotgun(runId, workerId);
      },
    },
  });

  return createdMachine;
}
