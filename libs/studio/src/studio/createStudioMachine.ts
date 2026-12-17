import type { MutableRefObject } from 'react';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type {
  InspectorControlValue,
  PersistedBoardSnapshot,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import { findStyleSchemaForControl } from '../app/inspector.ts';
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
import { createStudioRuntime, type StudioRuntime } from './studioRuntime.ts';
import type { EditCommitController } from './editCommitController.ts';
import type { StudioSelectionContext } from './studioTypes.ts';

export type StudioMachine = StudioRuntime;

export type { EditCommitController };

export interface CreateStudioMachineOptions {
  project: StudioProject;
  layout: 'full' | 'slim' | 'canvas';
  initialSnapshot: PersistedBoardSnapshot | null;
  initialSessionSnapshot?: StudioSessionSnapshot | null;
  autoStartHostEffects?: boolean;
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
    syncSnapshotRef: MutableRefObject<((snap: StudioSessionSnapshot) => void) | null>;
    reloadRoutedBookRef: MutableRefObject<() => Promise<void>>;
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
    editCommitRef: MutableRefObject<EditCommitController | null>;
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
    initialSessionSnapshot = null,
    autoStartHostEffects = true,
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

  const cancelActiveEditsForHistory = async () => {
    await refs.editCommitRef.current?.cancelPendingAndAwaitIdle();
    refs.holdTransformCommitterRef.current?.cancelAll();
    refs.hostRef.current?.authoring?.clearPreviewControl?.();
  };

  const createdMachine = createStudioRuntime({
    seed: {
      projects: [project],
      openProjectId: project.id,
      leftPanelOpen: layout === 'full',
      rightPanelOpen: layout !== 'canvas',
      initialBoardSnapshot: initialSnapshot
        ? { projectId: project.id, snapshot: initialSnapshot }
        : null,
      initialPcPath: project.pcPath ?? initialSessionSnapshot?.activePcPath ?? null,
    },
    autoStartHostEffects,
    initialSessionSnapshot,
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
        buildStudioFocus(state, state.session.recentEdits, {
          activePcPath: state.session.activePcPath ?? refs.projectRef.current.pcPath ?? null,
          cursor: refs.localCursorRef.current,
          includeLiveUi: focusOpts?.includeLiveUi ?? false,
          telemetry: refs.machineRef.current?.telemetry.getSnapshot(),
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
                  refs.machineRef.current?.contexts.stage.in.pcDiagnosticsSynced({
                    diagnostics: compiled.diagnostics as PcDiagnosticItem[],
                  });
                }
              }
            } catch {
              /* fall through to embedded .dotproj assets/book.json */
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
      getSurfaceSize: () => {
        const el = refs.surfaceRef.current;
        if (!el) return null;
        const target = (el.closest?.('.dw-render-layer') as HTMLElement | null) ?? el;
        const width = target.clientWidth || target.offsetWidth || 0;
        const height = target.clientHeight || target.offsetHeight || 0;
        return width > 0 && height > 0 ? { width, height } : null;
      },
      ids: () => crypto.randomUUID(),
      // Disable legacy standalone store & pipeline polling in embedded Studio mode
      storeEnabled: false,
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
          maskDataUrl: res.maskDataUrl ?? undefined,
          cutoutDataUrl: res.cutoutDataUrl ?? undefined,
          ms: performance.now() - t0,
        };
      },
      onExportBundle: async (bundleJson, filename) => {
        // Flush and await any active in-flight placement or PC scrub commits before exporting.
        await refs.editCommitRef.current?.drainForExport();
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
        await cancelActiveEditsForHistory();
        const res = await sessionClient.undo();
        refs.syncSnapshotRef.current?.(res.snapshot);
        void refs.reloadRoutedBookRef.current();
        if (res.restored) {
          notifySessionMutated(res.snapshot, 'restored');
        }
      },
      sessionRedo: async () => {
        if (!sessionClient) return;
        await cancelActiveEditsForHistory();
        const res = await sessionClient.redo();
        refs.syncSnapshotRef.current?.(res.snapshot);
        void refs.reloadRoutedBookRef.current();
        if (res.restored) {
          notifySessionMutated(res.snapshot, 'restored');
        }
      },
      sessionRestoreHistory: async (cursor) => {
        if (!sessionClient) return;
        await cancelActiveEditsForHistory();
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
          signal?: AbortSignal,
          generation?: number,
        ) => {
          const st = refs.machineRef.current?.getState();
          const capturedProjectId = st?.workspace.openProjectId ?? null;
          const capturedPcPath = st?.session.activePcPath ?? null;
          const isStale = () => {
            if (signal?.aborted) return true;
            if (
              typeof generation === 'number' &&
              refs.editCommitRef.current &&
              refs.editCommitRef.current.context.views.generation() !== generation
            ) {
              return true;
            }
            const cur = refs.machineRef.current?.getState();
            if (!cur) return true;
            if (capturedProjectId !== null && cur.workspace.openProjectId !== capturedProjectId) {
              return true;
            }
            if (capturedPcPath !== null && cur.session.activePcPath !== capturedPcPath) {
              return true;
            }
            return false;
          };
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
              refs.machineRef.current?.contexts.stage.in.liveControlCommitted({
                key: overrideKey,
                seq: commitSeq,
              });
            }
            return;
          }
          if (isStale()) return;
          const snap = await sessionClient.mutatePc(targetPcPath, ops, 'designer', undefined, signal);
          if (isStale()) return;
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
            sessionClient.getPcInterface(parentPcPath, signal),
            inspectVirtId
              ? sessionClient
                  .inspectPcNode({
                    entry: parentPcPath,
                    virtId: inspectVirtId,
                    activeVariants: activeVariants.length > 0 ? activeVariants : undefined,
                    signal,
                  })
                  .catch(() => null)
              : Promise.resolve(null),
          ]);
          if (isStale()) return;
          if (refreshedIface) {
            refs.machineRef.current?.contexts.stage.in.pcInterfaceSynced({
              pcInterface: refreshedIface,
            });
          }
          if (refreshedInspected) {
            refs.machineRef.current?.contexts.stage.in.pcInspectedSynced({
              pcInspectedNode: refreshedInspected,
            });
          }
          if (typeof commitSeq === 'number') {
            const latestSeq =
              refs.machineRef.current?.getState().stage.liveControlOverrides[overrideKey]?.seq;
            if (latestSeq === commitSeq) {
              refs.hostRef.current?.authoring?.clearPreviewControl?.(cId, tId);
            }
            refs.machineRef.current?.contexts.stage.in.liveControlCommitted({
              key: overrideKey,
              seq: commitSeq,
            });
          }
        };

        // Two-lane persistence driven by `editCommit.machine`: live preview runs synchronously
        // at 0ms in stageEngine, while AST writes are buffered (live-CSS scrub), trailing-debounced
        // (140ms state-scoped timer), or immediately committed with single-flight launch-fenced coalescing.
        const controller = refs.editCommitRef.current;
        if (!controller) return;
        controller.setExecutor(async (next, signal, generation) => {
          if (signal.aborted || controller.context.views.generation() !== generation) return;
          try {
            const mutableVal: InspectorControlValue = Array.isArray(next.value)
              ? [next.value[0], next.value[1]]
              : (next.value as InspectorControlValue);
            await executePcControlChange(
              next.targetId,
              next.controlId,
              mutableVal,
              next.clientSeq ?? undefined,
              signal,
              generation,
            );
          } catch (err) {
            if (signal.aborted || controller.context.views.generation() !== generation) return;
            const overrideKey = `${next.targetId ?? ''}|${next.controlId}`;
            refs.hostRef.current?.authoring?.clearPreviewControl?.(
              next.controlId,
              next.targetId,
            );
            if (typeof next.clientSeq === 'number') {
              refs.machineRef.current?.contexts.stage.in.liveControlCommitted({
                key: overrideKey,
                seq: next.clientSeq,
              });
            }
            const detail = err instanceof Error ? err.message : String(err);
            refs.machineRef.current?.contexts.studioShell.in.noticeShown({
              kind: 'error',
              text: `Could not save ${next.controlId}: ${detail}`,
            });
            throw err;
          }
        });

        const pendingKey = `${targetId ?? ''}::${controlId}`;
        if (coalesceKey && controller.isDraggingControl(controlId)) {
          const docGen = refs.machineRef.current?.getState()?.session.pcTree?.revision ?? 0;
          controller.previewControlDrag(docGen, controlId, value);
          const liveTarget = refs.machineRef.current?.getState()?.stage.pcInterface?.target;
          const hasLiveCssScrub =
            Boolean(refs.hostRef.current?.authoring?.previewControl) &&
            (Boolean(findStyleSchemaForControl(controlId, liveTarget)) ||
              controlId.startsWith('pc.arg:') ||
              controlId.startsWith('pc.prop:'));
          await controller.enqueue({
            key: pendingKey,
            targetId,
            controlId,
            value,
            seq,
            mode: hasLiveCssScrub ? 'buffer' : 'debounce',
          });
          return;
        }
        await controller.enqueue({
          key: pendingKey,
          targetId,
          controlId,
          value,
          seq,
          mode: 'immediate',
        });
      },
      onPcControlReset: async (targetId, controlId) => {
        if (!sessionClient) return;
        const st = refs.machineRef.current?.getState();
        const startProjectId = st?.workspace.openProjectId ?? null;
        const startCommitGen = refs.editCommitRef.current?.context.views.generation() ?? 0;
        const iface = st?.stage.pcInterface ?? null;
        const inspected = st?.stage.pcInspectedNode ?? null;
        const activeNode = inspected;
        const parentPcPath =
          st?.session.pcTree?.entry ??
          iface?.entry ??
          refs.projectRef.current.pcPath ??
          'brushwork.pc';
        const isCurrentContext = () => {
          if (refs.machineRef.current !== createdMachine) return false;
          const cur = createdMachine.getState();
          if (startProjectId && cur.workspace.openProjectId !== startProjectId) return false;
          const curCommitGen = refs.editCommitRef.current?.context.views.generation() ?? 0;
          if (curCommitGen !== startCommitGen) return false;
          const curPath = cur.session.activePcPath ?? cur.session.pcTree?.entry ?? null;
          if (curPath && curPath !== parentPcPath) return false;
          return true;
        };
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
        if (!isCurrentContext()) return;
        refs.syncSnapshotRef.current?.(snap);
        const refreshed = await sessionClient.getPcInterface(parentPcPath);
        if (!isCurrentContext()) return;
        if (refreshed) {
          refs.machineRef.current?.contexts.stage.in.pcInterfaceSynced({
            pcInterface: refreshed,
          });
        }
      },
      onPcComponentInsert: async (componentName) => {
        if (!sessionClient) return;
        const st = refs.machineRef.current?.getState();
        const startProjectId = st?.workspace.openProjectId ?? null;
        const startCommitGen = refs.editCommitRef.current?.context.views.generation() ?? 0;
        const iface = st?.stage.pcInterface ?? null;
        const pcPath = iface?.entry ?? refs.projectRef.current.pcPath ?? 'brushwork.pc';
        const isCurrentContext = () => {
          if (refs.machineRef.current !== createdMachine) return false;
          const cur = createdMachine.getState();
          if (startProjectId && cur.workspace.openProjectId !== startProjectId) return false;
          const curCommitGen = refs.editCommitRef.current?.context.views.generation() ?? 0;
          if (curCommitGen !== startCommitGen) return false;
          const curPath = cur.session.activePcPath ?? cur.session.pcTree?.entry ?? null;
          if (curPath && curPath !== pcPath) return false;
          return true;
        };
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
        if (!isCurrentContext()) return;
        refs.syncSnapshotRef.current?.(snap);
        const refreshed = await sessionClient.getPcInterface(pcPath);
        if (!isCurrentContext()) return;
        if (refreshed) {
          refs.machineRef.current?.contexts.stage.in.pcInterfaceSynced({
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
          createdMachine.group.batch(() => {
            createdMachine.contexts.stage.in.holdTransformSettled({ key, seq: entry.seq });
            createdMachine.contexts.studioShell.in.noticeShown({
              kind: 'error',
              text: `Could not save ${entry.entityId} placement: not found in the loaded Book.`,
            });
          });
          return;
        }
        const final = gesturePhase
          ? gesturePhase === 'end'
          : !(coalesceKey && refs.editCommitRef.current?.isDraggingControl(controlId));
        committer.submit({ key, seq: entry.seq, params }, final);
      },
      onRoomCreateThread: async (req, signal) => {
        if (!sessionClient || signal?.aborted) return;
        await sessionClient.createRoomThread(req, signal);
      },
      onRoomPostMessage: async (req, signal) => {
        if (!sessionClient || signal?.aborted) return;
        await sessionClient.postRoomMessage(req.threadId, req.text, req.messageId, signal);
      },
      onRoomResolveThread: async (req, signal) => {
        if (!sessionClient || signal?.aborted) return;
        await sessionClient.resolveRoomThread(
          req.threadId,
          req.resolved ? 'resolved' : 'open',
          undefined,
          signal,
        );
      },
      onRoomCancelThread: async (threadId, signal) => {
        if (signal?.aborted) return;
        if (refs.channelClientRef.current) {
          try {
            await refs.channelClientRef.current.requestCancel(threadId);
            return;
          } catch {
            /* fall back to HTTP route if WS is reconnecting */
          }
        }
        if (!sessionClient || signal?.aborted) return;
        await sessionClient.cancelRoomThread(threadId, signal);
      },
      onRoomRevertTx: async ({ txId, txGroupId }, signal) => {
        if (!sessionClient || signal?.aborted) return;
        if (txGroupId && refs.channelClientRef.current) {
          try {
            await refs.channelClientRef.current.revertGroup(txGroupId);
            if (signal?.aborted) return;
            const snap = await sessionClient.getSnapshot();
            if (signal?.aborted) return;
            refs.syncSnapshotRef.current?.(snap);
            return;
          } catch {
            /* fall back to direct tx.revert */
          }
        }
        if (signal?.aborted) return;
        const snap = await sessionClient.revertTx(txId, signal);
        if (signal?.aborted) return;
        refs.syncSnapshotRef.current?.(snap);
      },
      onRoomTyping: async ({ threadId, typing }, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.typing(threadId || 'main', typing ? 3500 : 0);
      },
      onRoomAnswerPrompt: async (req, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.answerPrompt({ ...req, appendReply: true });
      },
      onRoomSelectGallery: async ({ entryId, galleryId, itemId }, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.selectGallery(entryId, galleryId, itemId);
      },
      onRoomReact: async ({ entryId, emoji }, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.react(entryId, emoji);
      },
      onRoomMarkRead: async ({ threadId, lastEntryId }, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.markRead(threadId, lastEntryId);
      },
      onThreadUploadFile: async ({ threadId, file }, signal) => {
        const ch = refs.channelClientRef.current;
        if (!ch || signal?.aborted) return;
        const uploaded = await ch.uploadBlob(
          file,
          file.name || 'attachment',
          file.type || 'application/octet-stream',
          signal,
        );
        if (signal?.aborted) return;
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
      onDoodleStrokeCommit: async (req, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.doodleUpsertStroke(req);
      },
      onDoodleEraseStroke: async (strokeId, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
        await refs.channelClientRef.current.doodleEraseStroke(strokeId);
      },
      onDoodleClear: async (document, signal) => {
        if (!refs.channelClientRef.current || signal?.aborted) return;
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
        refs.machineRef.current?.contexts.session.in.agentStepsCleared();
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
        refs.machineRef.current?.contexts.session.in.agentStepsCleared();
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
        refs.machineRef.current?.contexts.session.in.agentStepsCleared();
      },
      sessionCancelWorker: async (runId, workerId) => {
        if (!sessionClient) return;
        await sessionClient.cancelShotgun(runId, workerId);
      },
  });

  return createdMachine;
}
