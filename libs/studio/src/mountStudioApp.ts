// Pure zero-React Dotwork Studio mount (`mountDotworkStudio`).
// Mounts `createStudioWorkspace()` + all 21 compiled Paperclip Metal (`.pc` + `.machine` + `.pcm`)
// panels and pure Wall-25b DOM spatial widgets on a single shared `@dotwork/pc-dom` `FlushScheduler`.

import { loadCodeModule, restoreEngineSnapshot } from '@dotwork/code-runtime';
import {
  createHtmlPreviewProvider,
  createHtmlStageHost,
  htmlEnginePlugin,
  type HtmlCssOutput,
} from '@dotwork/html-host';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import { createScheduler } from '@dotwork/pc-dom';
import { skinEnginePlugin } from '@dotwork/render-host';
import {
  classifyDropSourceKind,
  createSignalBus,
  RenderEngineRegistry,
  type ComponentPreviewProvider,
  type DropSource,
  type EngineAiFixError,
  type RendererCommand,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  createStudioViewportShell,
  createStudioWorkspace,
  mountCodeExportDrawerView,
  mountVariationsGalleryView,
} from '@dotwork/ui/metal';
import { buildEscapeContext, decideEscapeCore } from './app/designerCore.ts';
import { registerEnginePluginMeta } from './app/inspector.ts';
import { selectActiveProject } from './app/selectors.ts';
import {
  bindStudioKeymap,
  createStudioCommandRegistry,
  type CommandListEntry,
} from './commands/registry.ts';
import { normalizeFieldLockPath, parseSnapshotFieldLocks } from './domains/session/fieldLocks.ts';
import { buildStageSessionSyncEvent } from './domains/stage/sessionSyncHelper.ts';
import { createLeftPanelBinder } from './runtime/leftPanelBinder.ts';
import { createRightPanelBinder } from './runtime/rightPanelBinder.ts';
import { createStageBinder } from './runtime/stageBinder.ts';
import { createBottomDockBinder } from './runtime/stageChromeBinder.ts';
import type { StudioMountEnv } from './runtime/studioBindingsTypes.ts';
import {
  createHomeLibraryBinder,
  createModalsBinder,
  createSessionOverlaysBinder,
} from './runtime/modalsAndOverlaysBinder.ts';
import { createQuickFindBinder } from './runtime/quickFindBinder.ts';
import { createTopBarBinder } from './runtime/topBarBinder.ts';
import {
  createStudioAttentionController,
  type StudioAttentionHandle,
} from './session/attentionController.ts';
import { createHoldTransformCommitter } from './session/brushworkTransform.ts';
import type { WorkspaceChannelClient } from './session/channelClient.ts';
import { DotworkSessionClient } from './session/client.ts';
import { createCompiledPayloadHydrator } from './session/compiledPayload.ts';
import {
  createCanvasPreviewLease,
  type CanvasPreviewLease,
} from './session/canvasPreviewLease.ts';
import { createCanvasCompareController } from './session/canvasCompareController.ts';
import { createCodeExportDrawerController } from './session/codeExportDrawerController.ts';
import { createVariationsGalleryController } from './session/variationsGalleryController.ts';
import { buildStudioFocus, captureCanvasPngAsync } from './session/focusAndPatch.ts';
import { createHistoryReelController } from './session/historyReelController.ts';
import { createPcActions } from './session/pcActions.ts';
import { resolveHistoryElementTarget } from './session/pcLayerTree.ts';
import { createLiveCssOverlayController, type LiveCssOverlayController } from './session/pcSelfHostHmr.ts';
import { isDomSurfaceProject } from './session/peerSelection.ts';
import type {
  ExportDotworkResult,
  PcMutationOp,
  StudioRecentEdit,
  StudioSessionSnapshot,
} from './session/types.ts';
import { attachStudioSessionWs } from './session/wsSessionSync.ts';
import {
  createStudioMachine,
  type EditCommitController,
  type StudioMachine,
} from './studio/createStudioMachine.ts';
import { createEditCommitController } from './studio/editCommitController.ts';
import { ensurePortableGpuWebGL2Registered } from './studio/portableGpuRegistration.ts';
import type { DotworkStudioHandle, DotworkStudioProps } from './studio/studioTypes.ts';

ensurePortableGpuWebGL2Registered();

export interface MountedDotworkStudio extends DotworkStudioHandle {
  /** Update host props (e.g. `isActive`, `project.pcPath`, `layout`, `activeTrigger`) without remounting. */
  update(next: Partial<DotworkStudioProps>): void;
  /** Tear down all compiled Metal panels, widgets, engines, WS connections, and Tinkertank contexts. */
  dispose(): void;
}

export function mountDotworkStudio(
  rootEl: HTMLElement,
  initialProps: DotworkStudioProps,
): MountedDotworkStudio {
  let props: DotworkStudioProps = { ...initialProps };
  let disposed = false;

  const isMacPlatform =
    typeof navigator !== 'undefined' &&
    /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent);
  const commandRegistry = createStudioCommandRegistry();
  const signalBus = createSignalBus();
  const payloadHydrator = createCompiledPayloadHydrator();
  const editCommitCtrl: EditCommitController = createEditCommitController();
  const pendingEngineSnapshot = new Map<string, unknown>();
  const compiledOutputCache = new Map<string, HtmlCssOutput>();
  const boardEls = new Map<string, HTMLElement>();
  const hostWaiters = new Set<(host: StageHost) => void>();
  const bufferedHostCommands: RendererCommand[] = [];

  // Shared mutable ref boxes consumed by `createStudioMachine`
  const machineRef = { current: null as StudioMachine | null };
  const projectRef = { current: props.project };
  const sessionIdRef = { current: props.sessionId ?? null };
  const channelClientRef = { current: null as WorkspaceChannelClient | null };
  const syncSnapshotRef = { current: null as ((snap: StudioSessionSnapshot) => void) | null };
  const reloadRoutedBookRef = { current: async () => {} };
  const localCursorRef = { current: null as [number, number] | null };
  const boardElsRef = { current: boardEls };
  const surfaceRef = { current: null as HTMLElement | null };
  const hostRef = { current: null as StageHost | null };
  const hostWaitersRef = { current: hostWaiters };
  const schedulePresenceSyncRef = { current: null as ((forcePreview?: boolean) => void) | null };
  const handleSelectPcPageRef = {
    current: null as
      | ((
          path: string,
          focusComponent?: string,
          focusNodeId?: string,
          opts?: { preserveFollow?: boolean },
        ) => void)
      | null,
  };
  const handlePcLayerMutateRef = {
    current: null as ((op: PcMutationOp | PcMutationOp[], label?: string) => void) | null,
  };
  const editCommitRef = { current: editCommitCtrl as EditCommitController | null };
  const previewLeaseRef = { current: null as CanvasPreviewLease | null };
  const holdTransformCommitterRef = {
    current: null as ReturnType<typeof createHoldTransformCommitter> | null,
  };
  const onPresenceChangeRef = { current: props.onPresenceChange };
  const onSelectionContextRef = { current: props.onSelectionContext };
  const onRightTabChangeRef = { current: props.onRightTabChange };
  const onDirtyRef = { current: props.onDirty };
  const onTriggersChangeRef = { current: props.onTriggersChange };
  const onSelectTriggerRef = { current: props.onSelectTrigger };
  const onExportRef = { current: props.onExportDotwork };
  const onExportProgressRef = { current: props.onExportProgress };
  const onSessionMutatedRef = { current: props.onSessionMutated };
  const onFollowChangeRef = { current: props.onFollowChange };

  let lastMutatedRev = 0;
  let dragLocked = false;
  let lastCursorEmitAt = 0;
  let resizeObs: ResizeObserver | null = null;
  let viewportOrigin: {
    left: number;
    top: number;
    width: number;
    height: number;
    vpW: number;
    vpH: number;
  } | null = null;
  let liveCssOverlay: LiveCssOverlayController | null = null;
  let unbindBundlerConfirm: (() => void) | null = null;
  let attentionHandle: StudioAttentionHandle | null = null;
  let syncingScopeRectKey: string | null = null;

  const notifySessionMutated = (
    snap: StudioSessionSnapshot,
    reason: 'resynthesized' | 'restored' | 'turn',
  ) => {
    if (snap.rev > 0 && snap.rev === lastMutatedRev) return;
    lastMutatedRev = snap.rev;
    onSessionMutatedRef.current?.(snap, reason);
  };

  const recordRecentEdit = (entry: Omit<StudioRecentEdit, 'at'>) => {
    machineRef.current?.contexts.session.in.recentEditRecorded({
      entry: { ...entry, at: Date.now() },
    });
  };

  const sessionClient = props.endpoint
    ? new DotworkSessionClient({
        endpoint: props.endpoint,
        capabilitiesEndpoint: props.capabilitiesEndpoint,
        fetchImpl: props.fetchImpl,
      })
    : null;

  const engineRegistry = new RenderEngineRegistry();
  engineRegistry.register(skinEnginePlugin);
  engineRegistry.register(brushworkEnginePlugin);
  engineRegistry.register({
    ...htmlEnginePlugin,
    createHost: (ctx) =>
      createHtmlStageHost(ctx, {
        renderMode: 'canvas',
        resolveBackingModule: sessionClient
          ? (src, _target, opts) =>
              loadCodeModule(
                sessionClient.codeEsmUrl(src, {
                  beatId: opts?.beatId,
                  hash: opts?.scriptHash,
                }),
                opts?.scriptHash ?? opts?.beatId,
              )
          : undefined,
        resolveAssetUrl: sessionClient
          ? (relPath, beatId) => sessionClient.assetUrl(relPath, beatId)
          : undefined,
        onNeedsHydrate: sessionClient
          ? () => {
              const m = machineRef.current;
              const state = m?.getState();
              if (!m || !state) return;
              const activeProj = selectActiveProject(state) ?? projectRef.current;
              const targetPcPath = state.session.activePcPath ?? activeProj.pcPath;
              const expectedHost = hostRef.current;
              if (!targetPcPath || !expectedHost) return;
              if (previewLeaseRef.current?.isActive()) {
                payloadHydrator.markLivePatched(targetPcPath);
                previewLeaseRef.current.markLiveDirty();
                return;
              }
              payloadHydrator.markLivePatched(targetPcPath);
              const gen = payloadHydrator.nextGen();
              const hydratePromise = sessionClient
                .compilePcFile(targetPcPath, { bypassInFlight: true })
                .then((compiled): boolean => {
                  if (
                    !compiled ||
                    !payloadHydrator.isCurrent(gen) ||
                    hostRef.current !== expectedHost ||
                    machineRef.current !== m
                  ) {
                    return false;
                  }
                  if (previewLeaseRef.current?.isActive()) {
                    payloadHydrator.markLivePatched(targetPcPath);
                    previewLeaseRef.current.markLiveDirty();
                    return false;
                  }
                  const cur = m.getState();
                  const curProj = selectActiveProject(cur) ?? projectRef.current;
                  if (curProj.id !== activeProj.id) return false;
                  const plugin = curProj.targetId ? engineRegistry.get(curProj.targetId) : undefined;
                  payloadHydrator.apply({
                    compiled,
                    pcPath: targetPcPath,
                    projectId: activeProj.id,
                    plugin,
                    host: expectedHost,
                    state: cur,
                    studio: m,
                  });
                  return true;
                })
                .catch(() => false);
              payloadHydrator.trackPending(gen, hydratePromise);
            }
          : undefined,
      }),
  });
  for (const extra of props.enginePlugins ?? []) engineRegistry.register(extra);
  for (const plugin of engineRegistry.list()) registerEnginePluginMeta(plugin);

  const resolveSurfaceCanvas = (activeId?: string | null): HTMLCanvasElement | null => {
    const pickVisible = (root: HTMLElement | null): HTMLCanvasElement | null => {
      if (!root) return null;
      if (typeof HTMLCanvasElement !== 'undefined' && root instanceof HTMLCanvasElement) {
        return root.style?.display === 'none' ? null : root;
      }
      const all = root.querySelectorAll?.('canvas');
      if (all && all.length > 0) {
        for (const el of Array.from(all)) {
          const c = el as HTMLCanvasElement;
          if (c.style?.display !== 'none') return c;
        }
      }
      return null;
    };
    const boardEl =
      (activeId ? boardEls.get(activeId) : null) ?? boardEls.values().next().value ?? null;
    return pickVisible(boardEl) ?? pickVisible(surfaceRef.current);
  };

  const previewProvider: ComponentPreviewProvider = (() => {
    const domProvider = createHtmlPreviewProvider({
      resolveOutput: async (file) => {
        const pcPath =
          file ||
          machineRef.current?.getState().session.pcTree?.entry ||
          projectRef.current.pcPath ||
          '';
        if (!pcPath) return null;
        const cached = compiledOutputCache.get(pcPath);
        if (cached) return cached;
        if (!sessionClient) return null;
        const compiled = await sessionClient.compilePcFile(pcPath).catch(() => null);
        const payload = compiled?.payload as HtmlCssOutput | undefined;
        if (payload && Array.isArray(payload.components)) {
          compiledOutputCache.set(pcPath, payload);
          return payload;
        }
        return null;
      },
    });
    const delegateProviders = new Map<string, ComponentPreviewProvider>();
    return {
      acquire(req, onFrame) {
        const caps = engineRegistry.get(req.targetId)?.capabilities;
        if (caps?.surfaceKind === 'dom') return domProvider.acquire(req, onFrame);
        let sub = delegateProviders.get(req.targetId);
        if (!sub) {
          sub = engineRegistry.get(req.targetId)?.createPreviewProvider?.({
            registry: engineRegistry,
          });
          if (sub) delegateProviders.set(req.targetId, sub);
        }
        if (sub) return sub.acquire(req, onFrame);
        return { update() {}, release() {} };
      },
      dispose() {
        domProvider.dispose();
        for (const sub of delegateProviders.values()) sub.dispose();
        delegateProviders.clear();
      },
    };
  })();

  const reloadRoutedBook = async () => {
    const m = machineRef.current;
    const route = m?.getState().stage.holdTransformRoute;
    if (!sessionClient || !m || !route) return;
    if (previewLeaseRef.current?.isActive()) {
      payloadHydrator.markLivePatched(route.path);
      previewLeaseRef.current.markLiveDirty();
      return;
    }
    payloadHydrator.markLivePatched(route.path);
    const gen = payloadHydrator.nextGen();
    const reloadPromise = (async (): Promise<boolean> => {
      const compiled = await sessionClient
        .compilePcFile(route.path, { bypassInFlight: true })
        .catch(() => null);
      const st = m.getState();
      const current = st.stage.holdTransformRoute;
      if (
        !compiled ||
        !payloadHydrator.isCurrent(gen) ||
        machineRef.current !== m ||
        current?.projectId !== route.projectId ||
        current.path !== route.path
      ) {
        return false;
      }
      if (previewLeaseRef.current?.isActive()) {
        payloadHydrator.markLivePatched(route.path);
        previewLeaseRef.current.markLiveDirty();
        return false;
      }
      const activeProj = selectActiveProject(st) ?? projectRef.current;
      const plugin = activeProj.targetId ? engineRegistry.get(activeProj.targetId) : undefined;
      payloadHydrator.apply({
        compiled,
        pcPath: route.path,
        projectId: route.projectId,
        plugin,
        host: hostRef.current,
        state: st,
        studio: m,
      });
      return true;
    })();
    payloadHydrator.trackPending(gen, reloadPromise);
    await reloadPromise;
  };
  reloadRoutedBookRef.current = reloadRoutedBook;

  const holdTransformCommitter = sessionClient
    ? createHoldTransformCommitter({
        send: (params) => sessionClient.transformBrushworkEntity(params),
        onCommitted: async (commit, snap) => {
          syncSnapshotRef.current?.(snap);
          notifySessionMutated(snap, 'turn');
          await reloadRoutedBook();
          machineRef.current?.contexts.stage.in.holdTransformSettled({
            key: commit.key,
            seq: commit.seq,
          });
        },
        onFailed: (commit, err) => {
          const targetId =
            'holdId' in commit.params && commit.params.holdId
              ? commit.params.holdId
              : 'backplateId' in commit.params
                ? commit.params.backplateId
                : null;
          if (targetId) hostRef.current?.authoring?.clearPreviewControl?.(undefined, targetId);
          machineRef.current?.group.batch(() => {
            machineRef.current?.contexts.stage.in.holdTransformSettled({
              key: commit.key,
              seq: commit.seq,
            });
            machineRef.current?.contexts.studioShell.in.noticeShown({
              kind: 'error',
              text: `Could not save ${targetId ?? 'entity'} placement: ${
                err instanceof Error ? err.message : String(err)
              }`,
            });
          });
        },
      })
    : null;
  holdTransformCommitterRef.current = holdTransformCommitter;

  const machine = createStudioMachine({
    project: props.project,
    layout: props.layout ?? 'full',
    initialSnapshot: props.initialSnapshot ?? null,
    initialSessionSnapshot: props.initialSessionSnapshot ?? null,
    autoStartHostEffects: false,
    sessionClient,
    endpoint: props.endpoint,
    fetchImpl: props.fetchImpl,
    bookLoader: props.bookLoader,
    windowId: props.windowId ?? null,
    windowBound: Boolean(props.windowBound && props.windowId),
    enableSelfHostHmr: Boolean(props.enableSelfHostHmr),
    activeEngineId: props.activeEngineId,
    engineRegistry,
    recordRecentEdit,
    notifySessionMutated,
    refs: {
      machineRef,
      projectRef,
      sessionIdRef,
      channelClientRef,
      syncSnapshotRef,
      reloadRoutedBookRef,
      localCursorRef,
      boardElsRef,
      surfaceRef,
      hostRef,
      hostWaitersRef,
      schedulePresenceSyncRef,
      handleSelectPcPageRef,
      handlePcLayerMutateRef,
      editCommitRef,
      holdTransformCommitterRef,
      onPresenceChangeRef,
      onSelectionContextRef,
      onRightTabChangeRef,
      onDirtyRef,
      onTriggersChangeRef,
      onSelectTriggerRef,
      onExportRef,
    },
  });
  machineRef.current = machine;

  const syncSnapshotIntoMachine = (snap: StudioSessionSnapshot) => {
    machine.group.batch(() => {
      machine.contexts.stage.in.sessionSynced(
        buildStageSessionSyncEvent(snap, sessionClient?.endpoint ?? ''),
      );
      if (snap.reconciler?.locks) {
        machine.contexts.session.in.fieldLocksSynced({
          locks: parseSnapshotFieldLocks(snap),
        });
      }
    });
  };
  syncSnapshotRef.current = syncSnapshotIntoMachine;

  const requestEngineAiFix = (err: EngineAiFixError) => {
    const curState = machine.getState();
    const activeProj = selectActiveProject(curState) ?? projectRef.current;
    const loc = err.file ? ` at ${err.file}${err.line ? `:${err.line}` : ''}` : '';
    machine.group.batch(() => {
      machine.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
      machine.actions.submitMessage({
        projectId: activeProj.id,
        entityId: null,
        pinId: null,
        text: `Fix custom engine error in ${err.moduleName}${loc} (${err.phase}): ${err.message}`,
        isRule: false,
        attachments: [],
      });
    });
  };

  // Self-host live CSS HMR overlay (optional)
  const syncSelfHostHmr = (enabled: boolean) => {
    if (!enabled) {
      unbindBundlerConfirm?.();
      unbindBundlerConfirm = null;
      liveCssOverlay?.dispose();
      liveCssOverlay = null;
      return;
    }
    if (liveCssOverlay) return;
    const ctrl = createLiveCssOverlayController({
      showSafeModePill: false,
      onPickSource: (picked) => {
        machine.actions.focusTarget({ targetId: picked.component, select: true });
      },
    });
    liveCssOverlay = ctrl;
    const hot = (
      import.meta as unknown as {
        hot?: {
          on?: (
            ev: string,
            cb: (data: { compiled?: Array<{ file: string; styleHash: string }> }) => void,
          ) => void;
          off?: (
            ev: string,
            cb: (data: { compiled?: Array<{ file: string; styleHash: string }> }) => void,
          ) => void;
        };
      }
    ).hot;
    const onConfirm = (data: { compiled?: Array<{ file: string; styleHash: string }> }) => {
      for (const item of data?.compiled ?? []) {
        const baseName = item.file.split('/').pop() ?? item.file;
        ctrl.confirmBundlerHash(item.file, item.styleHash) ||
          ctrl.confirmBundlerHash(baseName, item.styleHash);
      }
    };
    hot?.on?.('paperclip:bundler-confirm', onConfirm);
    unbindBundlerConfirm = () => hot?.off?.('paperclip:bundler-confirm', onConfirm);
  };
  syncSelfHostHmr(Boolean(props.enableSelfHostHmr));

  // History Reel pure controller
  const historyReel = createHistoryReelController({
    group: machine.group,
    studio: machine,
    payloadHydrator,
    engineRegistry,
    sessionClient,
    getHost: () => hostRef.current,
    getActiveCanvasPath: () => {
      const st = machine.getState();
      return st.session.activePcPath ?? selectActiveProject(st)?.pcPath ?? projectRef.current.pcPath ?? null;
    },
    onSnapshotApplied: (snap) => syncSnapshotRef.current?.(snap),
    onNotice: (kind, text) => machine.contexts.studioShell.in.noticeShown({ kind, text }),
    onElementScopeActivated: (target) => {
      if (target.rectKey && machine.getState().selection.entityId !== target.rectKey) {
        syncingScopeRectKey = target.rectKey;
        try {
          machine.actions.selectEntity(target.rectKey, { mode: 'replace' });
        } finally {
          syncingScopeRectKey = null;
        }
      }
    },
  });

  const resolveActivePcPath = (): string | null => {
    const st = machine.getState();
    return st.session.activePcPath ?? selectActiveProject(st)?.pcPath ?? projectRef.current.pcPath ?? null;
  };

  // Single authoritative Canvas Preview Coordinator shared across History Reel, Compare,
  // Variations, Export, and `wsSessionSync`
  const previewLease = createCanvasPreviewLease({
    studio: machine,
    payloadHydrator,
    engineRegistry,
    getSessionClient: () => sessionClient,
    getHost: () => hostRef.current,
    getActivePcPath: resolveActivePcPath,
    isHistoryReelActive: () => historyReel.isActive(),
    dismissHistoryReel: () => historyReel.dismissAndWaitForLive(),
    waitForHistoryHydration: () => historyReel.waitForLiveHydration(),
    onRestoreError: (text) => machine.contexts.studioShell.in.noticeShown({ kind: 'error', text }),
  });
  previewLeaseRef.current = previewLease;

  // Canvas Before/After Compare controller (`Hold \` or Top Bar Compare Pill)
  const canvasCompare = createCanvasCompareController({
    studio: machine,
    payloadHydrator,
    previewLease,
    engineRegistry,
    getSessionClient: () => sessionClient,
    getHost: () => hostRef.current,
    getActivePcPath: resolveActivePcPath,
    isHistoryReelActive: () => historyReel.isActive(),
  });

  const capturePreviewPngAsyncImpl = async (): Promise<string | null> => {
    const host = hostRef.current;
    if (typeof host?.captureFrame === 'function') {
      const captured = await host.captureFrame({ format: 'png' }).catch(() => null);
      return captured?.dataUrl ?? null;
    }
    const candidate = resolveSurfaceCanvas(machine.getState().stage.activeCanvasId);
    if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
    return captureCanvasPngAsync(candidate);
  };

  const exportDotworkImpl = async (): Promise<ExportDotworkResult | null> => {
    await holdTransformCommitter?.whenIdle();
    if (sessionClient) return sessionClient.exportDotwork();
    return null;
  };

  // Universal Side-by-Side Live Variations ("Try 3 Directions") controller (`⇧⌘V` or Top Bar Sparkles)
  const variationsGallery = createVariationsGalleryController({
    studio: machine,
    payloadHydrator,
    previewLease,
    engineRegistry,
    getSessionClient: () => sessionClient,
    getHost: () => hostRef.current,
    getActivePcPath: resolveActivePcPath,
    isHistoryReelActive: () => historyReel.isActive(),
    onSnapshotApplied: (snap) => syncSnapshotRef.current?.(snap),
    onRecordRecentEdit: recordRecentEdit,
    onPreviewVariation: async (id) => {
      if (!sessionClient) return;
      await sessionClient.previewVariation(id);
    },
    onKeepVariation: async (id) => {
      if (!sessionClient) {
        throw new Error('Active Studio session is required to keep a staged variation.');
      }
      return sessionClient.applyVariation(id);
    },
    onDismissVariations: async () => {
      if (!sessionClient) return;
      await sessionClient.discardVariations();
    },
  });

  // Universal Engine-Aware Code & Export Drawer controller (`⇧⌘E` or Top Bar Code button)
  const codeExport = createCodeExportDrawerController({
    studio: machine,
    engineRegistry,
    getSessionClient: () => sessionClient,
    getHost: () => hostRef.current,
    getActivePcPath: resolveActivePcPath,
    exportDotwork: exportDotworkImpl,
    capturePreviewPngAsync: capturePreviewPngAsyncImpl,
    ensureLiveCanvas: () => previewLease.ensureLive(),
  });

  // Flush helpers & drag coordination
  const flushBufferedHostCommands = () => {
    if (bufferedHostCommands.length === 0) return;
    const queued = bufferedHostCommands.splice(0);
    const host = hostRef.current;
    if (!host) return;
    for (const cmd of queued) host.send(cmd);
  };

  const pcActions = createPcActions({
    sessionClient,
    getState: () => machine.getState(),
    studio: machine,
    getProject: () => projectRef.current,
    getHost: () => hostRef.current,
    getActiveEngineId: () => props.activeEngineId,
    getEnginePlugin: (targetId) => engineRegistry.get(targetId),
    onSelectEngine: (id) => props.onSelectEngine?.(id),
    syncSnapshot: (snap) => syncSnapshotRef.current?.(snap),
    recordRecentEdit,
    clearDragAndFlush: () => {
      dragLocked = false;
      hostRef.current?.authoring?.setDragInflation?.(false);
      machine.contexts.studioShell.in.dragSourceChanged({ source: null });
      flushBufferedHostCommands();
    },
    payloadHydrator,
  });
  handleSelectPcPageRef.current = pcActions.handleSelectPcPage;
  handlePcLayerMutateRef.current = pcActions.handlePcLayerMutate;

  // Attention controller
  attentionHandle = createStudioAttentionController({
    getState: () => machine.getState(),
    studio: machine,
    getHost: () => hostRef.current,
    getMySessionId: () => channelClientRef.current?.currentSessionId ?? null,
    getMyPrincipalId: () => channelClientRef.current?.currentPrincipalId ?? null,
    getMyWindowId: () => props.windowId ?? null,
    isMyWindowBound: () => Boolean(props.windowBound && props.windowId),
    getSessionWorkspaceId: () => sessionIdRef.current,
    getDraggingControls: () => editCommitCtrl.draggingControls(),
    selectPcPage: (path, comp, nodeId, opts) => {
      handleSelectPcPageRef.current?.(path, comp, nodeId, opts);
    },
  });

  const attentionActions = {
    stepTour: (delta: number) => attentionHandle?.stepTour(delta),
    cycleInstance: (delta: number) => attentionHandle?.cycleInstance(delta),
    restoreBack: () => attentionHandle?.restoreBack(),
    dismissBeacon: () => attentionHandle?.dismissBeacon(),
    setBeaconHover: (hovering: boolean) => attentionHandle?.setBeaconHover(hovering),
    acceptNudge: () => attentionHandle?.acceptNudge(),
    dismissNudge: () => attentionHandle?.dismissNudge(),
    mutePeer: (peerId: string) => attentionHandle?.mutePeer(peerId),
    centerBeacon: () => {
      const b = machine.getState().session.activeBeacon;
      if (!b) return;
      attentionHandle?.applyStops(
        b.stops,
        { id: b.authorId, name: b.authorName, color: b.authorColor },
        { stopIndex: b.stopIndex, recordBack: false, forceCenter: true, pointerId: b.id },
      );
    },
  };

  // Single shared FlushScheduler across all 21 compiled Paperclip Metal panels!
  const scheduler = createScheduler();
  let syncScheduled = false;
  let stageBinder: ReturnType<typeof createStageBinder> | null = null;
  let bottomDockBinder: ReturnType<typeof createBottomDockBinder> | null = null;
  let topBarBinder: ReturnType<typeof createTopBarBinder> | null = null;
  let leftPanelBinder: ReturnType<typeof createLeftPanelBinder> | null = null;
  let rightPanelBinder: ReturnType<typeof createRightPanelBinder> | null = null;
  let quickFindBinder: ReturnType<typeof createQuickFindBinder> | null = null;
  let modalsBinder: ReturnType<typeof createModalsBinder> | null = null;
  let homeLibraryBinder: ReturnType<typeof createHomeLibraryBinder> | null = null;
  let overlaysBinder: ReturnType<typeof createSessionOverlaysBinder> | null = null;

  // Build root DOM shell (pure Paperclip `StudioViewportShell` + `StudioWorkspace`)
  const viewportShell = createStudioViewportShell({});
  const viewportEl = viewportShell.root as HTMLDivElement;
  viewportEl.classList.add('dw-studio-viewport');

  const homeHostEl = document.createElement('div');
  homeHostEl.style.cssText = 'display:none;width:100%;height:100%;';

  const ws = createStudioWorkspace({ previewMode: false });
  const stageSlotEl = document.createElement('div');
  stageSlotEl.style.cssText = 'position:relative;width:100%;height:100%;';
  const leftSlotEl = document.createElement('div');
  leftSlotEl.style.cssText = 'display:contents;';
  const topBarSlotEl = document.createElement('div');
  topBarSlotEl.style.cssText = 'display:contents;';
  const bottomDockSlotEl = document.createElement('div');
  bottomDockSlotEl.style.cssText = 'display:contents;';
  const rightSlotEl = document.createElement('div');
  rightSlotEl.style.cssText = 'display:contents;';
  const overlaysSlotEl = document.createElement('div');
  overlaysSlotEl.style.cssText = 'display:contents;';

  ws.slots.stage.set([stageSlotEl]);
  ws.slots.leftPanel.set([leftSlotEl]);
  ws.slots.topBar.set([topBarSlotEl]);
  ws.slots.bottomDock.set([bottomDockSlotEl]);
  ws.slots.rightPanel.set([rightSlotEl]);
  ws.slots.overlays.set([overlaysSlotEl]);

  const quickFindHostEl = document.createElement('div');
  const modalsHostEl = document.createElement('div');
  const codeExportHostEl = document.createElement('div');
  const variationsHostEl = document.createElement('div');

  viewportShell.slots.content.set([
    homeHostEl,
    ws.root,
    quickFindHostEl,
    modalsHostEl,
    codeExportHostEl,
    variationsHostEl,
  ]);
  rootEl.replaceChildren(viewportEl);

  let prevSyncState: ReturnType<typeof machine.getState> | null = null;
  let prevHistorySnap: ReturnType<typeof historyReel.getSnapshot> | null = null;
  let prevCompareSnap: ReturnType<typeof canvasCompare.getSnapshot> | null = null;
  let prevCodeExportSnap: ReturnType<typeof codeExport.getSnapshot> | null = null;
  let prevVariationsSnap: ReturnType<typeof variationsGallery.getSnapshot> | null = null;
  let prevShellScreen: string | null = null;
  let prevCanvasInlineTextEdit: unknown = null;
  let prevCanvasMenu: unknown = null;
  let prevCanvasToolId: string | null = null;
  let prevCanvasToolMode: string | null = null;
  let forceNextSync = true;

  const syncAllBinders = () => {
    if (disposed) return;
    machine.group.batch(() => {
      const st = machine.getState();
      const histSnap = historyReel.getSnapshot();
      const compareSnap = canvasCompare.getSnapshot();
      const codeExportSnap = codeExport.getSnapshot();
      const variationsSnap = variationsGallery.getSnapshot();
      const shell = machine.contexts.studioShell.views.ui();
      const canvasUi = machine.contexts.canvas.views.ui();
      const prev = prevSyncState;
      const canvasOnly =
        !forceNextSync &&
        prev !== null &&
        st.canvas !== prev.canvas &&
        st.canvas.placingComment === prev.canvas.placingComment &&
        st.canvas.frames === prev.canvas.frames &&
        st.canvas.activeFrameId === prev.canvas.activeFrameId &&
        canvasUi.inlineTextEdit === prevCanvasInlineTextEdit &&
        canvasUi.canvasMenu === prevCanvasMenu &&
        canvasUi.selectedCanvasToolId === prevCanvasToolId &&
        canvasUi.canvasToolMode === prevCanvasToolMode &&
        st.stage === prev.stage &&
        st.selection === prev.selection &&
        st.workspace === prev.workspace &&
        st.session === prev.session &&
        st.notes === prev.notes &&
        st.designer === prev.designer &&
        st.pipeline === prev.pipeline &&
        histSnap === prevHistorySnap &&
        compareSnap === prevCompareSnap &&
        codeExportSnap === prevCodeExportSnap &&
        variationsSnap === prevVariationsSnap &&
        shell.screen === prevShellScreen;

      prevSyncState = st;
      prevHistorySnap = histSnap;
      prevCompareSnap = compareSnap;
      prevCodeExportSnap = codeExportSnap;
      prevVariationsSnap = variationsSnap;
      prevShellScreen = shell.screen;
      prevCanvasInlineTextEdit = canvasUi.inlineTextEdit;
      prevCanvasMenu = canvasUi.canvasMenu;
      prevCanvasToolId = canvasUi.selectedCanvasToolId;
      prevCanvasToolMode = canvasUi.canvasToolMode;
      forceNextSync = false;

      if (canvasOnly) {
        // 120Hz camera-only fast path: pan/zoom/resize touches ONLY stage camera, bottom zoom pill, minimap, and active attention beacon!
        stageBinder?.syncCamera();
        bottomDockBinder?.sync();
        rightPanelBinder?.syncMinimap();
        if (st.session.activeBeacon) overlaysBinder?.sync();
        return;
      }

      const showHome = shell.screen === 'home' && !env.getHideHome();
      homeHostEl.style.display = showHome ? '' : 'none';
      (ws.root as HTMLElement).style.display = showHome ? 'none' : '';
      ws.update({ previewMode: st.workspace.previewMode });

      canvasCompare.syncAvailability();
      variationsGallery.syncFromStaging();
      homeLibraryBinder?.sync();
      stageBinder?.sync();
      topBarBinder?.sync();
      bottomDockBinder?.sync();
      leftPanelBinder?.sync();
      rightPanelBinder?.sync();
      overlaysBinder?.sync();
      quickFindBinder?.sync();
      modalsBinder?.sync();
    });
  };

  const rootSyncTask = {
    depth: 0,
    alive: true,
    flush() {
      syncScheduled = false;
      syncAllBinders();
    },
  };
  const scheduleSync = (force = false) => {
    if (disposed) return;
    if (force) forceNextSync = true;
    if (syncScheduled) return;
    syncScheduled = true;
    scheduler.schedule(rootSyncTask);
  };

  const onSurfaceMount = (el: HTMLElement | null) => {
    if (el === surfaceRef.current && (el === null || hostRef.current !== null)) return;
    resizeObs?.disconnect();
    resizeObs = null;
    if (hostRef.current) {
      canvasCompare.dismiss();
      variationsGallery.resetForProjectSwitch();
      codeExport.close();
      previewLease.reset();
      payloadHydrator.clearCompare();
      hostRef.current.dispose();
      hostRef.current = null;
    }
    surfaceRef.current = el;
    if (!el) return;

    const state = machine.getState();
    const activeProject = selectActiveProject(state) ?? projectRef.current;
    const resolvedTargetId =
      activeProject.engine === 'render-module' && activeProject.renderModuleId
        ? 'dotwork/skin'
        : (activeProject.targetId ??
          (isDomSurfaceProject(activeProject) ? 'html' : 'dotwork/brushwork'));
    const registeredPlugin = engineRegistry.get(resolvedTargetId);
    const created = engineRegistry.createHost(resolvedTargetId, {
      signals: signalBus,
      onRequestAiFix: requestEngineAiFix,
      moduleId: activeProject.renderModuleId,
      initialSnapshot: state.stage.renderBoardsByProject[activeProject.id] ?? null,
    });
    if (!created) return;

    hostRef.current = created;
    created.authoring?.attachSurfaceElement?.('main', el);
    for (const [boardId, boardEl] of boardEls) {
      created.authoring?.attachSurfaceElement?.(boardId, boardEl);
    }
    if (pendingEngineSnapshot.has(resolvedTargetId)) {
      const savedSnap = pendingEngineSnapshot.get(resolvedTargetId);
      pendingEngineSnapshot.delete(resolvedTargetId);
      restoreEngineSnapshot(created, savedSnap);
    }
    for (const cb of [...hostWaiters]) cb(created);
    scheduleSync(true);

    const targetCaps = registeredPlugin?.capabilities;
    const initialPcPath = state.session.activePcPath ?? activeProject.pcPath ?? null;
    if (sessionClient && initialPcPath) {
      const gen = payloadHydrator.nextGen();
      void sessionClient
        .compilePcFile(initialPcPath)
        .then((compiled) => {
          if (!compiled || !payloadHydrator.isCurrent(gen) || hostRef.current !== created) return;
          payloadHydrator.apply({
            compiled,
            pcPath: initialPcPath,
            projectId: activeProject.id,
            plugin: registeredPlugin,
            host: created,
            state: machine.getState(),
            studio: machine,
            sceneIndex: activeProject.sceneIndex ?? 0,
            syncHoldTransformRoute: true,
          });
          if (targetCaps?.surfaceKind === 'dom') {
            machine.actions.requestAutoFit({ kind: 'all' });
          }
        })
        .catch(() => {});
    }

    const measureTarget = el.closest('.dw-stage-shell') ?? el;
    const renderLayerTarget = el.closest('.dw-render-layer') as HTMLElement | null;
    const viewportTarget = el.closest('.dw-studio-viewport') ?? measureTarget;
    const measure = () => {
      const r = measureTarget.getBoundingClientRect();
      const vp = viewportTarget.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        machine.actions.resizeCanvas({
          size: { width: r.width, height: r.height },
          viewportWidth: vp.width > 0 ? vp.width : r.width,
        });
      }
      machine.actions.syncSurfaceSize();
    };
    resizeObs = new ResizeObserver(measure);
    resizeObs.observe(measureTarget);
    if (renderLayerTarget && renderLayerTarget !== measureTarget) {
      resizeObs.observe(renderLayerTarget);
    }
    if (viewportTarget !== measureTarget) resizeObs.observe(viewportTarget);
    measure();
  };

  const env: StudioMountEnv = {
    studio: machine,
    scheduler,
    commandRegistry,
    isMacPlatform,
    engineRegistry,
    previewProvider,
    historyReel,
    compare: canvasCompare,
    codeExport,
    variations: variationsGallery,
    attention: attentionActions,
    getSessionClient: () => sessionClient,
    getStageHost: () => hostRef.current,
    getHideChat: () => Boolean(props.hideChat),
    getHideHome: () => true,
    getEngines: () => props.engines,
    getActiveEngineId: () => props.activeEngineId,
    getPcPages: () => undefined,
    getActivePcPagePath: () => undefined,
    getPcSearchSymbols: () => undefined,
    getPcProjectIndex: () => undefined,
    getPreviewRevision: () => undefined,
    onBackHome: props.onBackHome,
    onSelectEngine: (id) => props.onSelectEngine?.(id),
    onSurfaceMount,
    onBoardSurfaceElement: (surfaceId, el) => {
      if (el) boardEls.set(surfaceId, el);
      else boardEls.delete(surfaceId);
      hostRef.current?.authoring?.attachSurfaceElement?.(surfaceId, el);
    },
    onComponentDragStart: (source: DropSource) => {
      machine.contexts.studioShell.in.dragSourceChanged({ source });
      dragLocked = true;
      hostRef.current?.authoring?.setDragInflation?.(true);
    },
    onComponentDragEnd: () => {
      machine.contexts.studioShell.in.dragSourceChanged({ source: null });
      dragLocked = false;
      hostRef.current?.authoring?.setDragInflation?.(false);
      flushBufferedHostCommands();
    },
    onDragActiveChange: (dragging: boolean) => {
      dragLocked = dragging;
      hostRef.current?.authoring?.setDragInflation?.(dragging);
      if (!dragging) flushBufferedHostCommands();
    },
    onDropTargetCommit: pcActions.handleDropTargetCommit,
    onControlDragStateChange: (controlId: string, dragging: boolean) => {
      const st = machine.getState();
      const docGen = st.session.pcTree?.revision ?? 0;
      const selId = st.selection.entityId ?? controlId;
      const targetRef = st.selection.selectedRef ?? {
        targetId: st.stage.pcInterface?.target ?? 'html',
        surfaceId: 'main',
        mountPath: [],
        runtimeId: selId,
        virtId: selId,
      };
      if (dragging) {
        editCommitCtrl.beginControlDrag(controlId, docGen, targetRef);
        return;
      }
      void editCommitCtrl.endControlDrag(controlId, docGen);
      holdTransformCommitter?.flush();
      machine.contexts.stage.in.controlDragReleased({ controlId });
    },
    onCaptureFilmstrip: () => {
      if (hostRef.current) machine.contexts.session.in.filmstripCaptureStarted();
    },
    onScrubFilmstripTime: (timeSecs: number) => {
      const host = hostRef.current;
      if (!host) return;
      host.send({ kind: 'setPlaying', playing: false });
      host.send({ kind: 'seek', timeSeconds: timeSecs });
    },
    onPcLayerMutate: sessionClient ? pcActions.handlePcLayerMutate : undefined,
    onPcRefactor: sessionClient ? pcActions.handlePcRefactor : undefined,
    onOverridePcSlot: sessionClient ? pcActions.handleOverridePcSlot : undefined,
    onSelectPcPage: sessionClient ? pcActions.handleSelectPcPage : undefined,
    onCreatePcPage: sessionClient ? pcActions.handleCreatePcPage : undefined,
    onSaveColorToken: sessionClient ? pcActions.handleSaveColorToken : undefined,
    onSendFeedback: sessionClient
      ? async (message, options) => {
          const st = machine.getState();
          const activeProj = selectActiveProject(st);
          const focus = buildStudioFocus(st, st.session.recentEdits, {
            telemetry: machine.telemetry.getSnapshot(),
          });
          const host = hostRef.current;
          let preview: string | null = null;
          if (typeof host?.captureFrame === 'function') {
            const captured = await host.captureFrame({ format: 'png' }).catch(() => null);
            preview = captured?.dataUrl ?? null;
          } else {
            const canvasEl = resolveSurfaceCanvas(st.stage.activeCanvasId);
            preview = canvasEl ? await captureCanvasPngAsync(canvasEl) : null;
          }
          await sessionClient.syncContext(focus, preview).catch(() => {});
          return sessionClient.submitFeedback({
            message,
            category: options?.category ?? 'studio-feedback',
            source: 'desktop-chat',
            sessionId: props.sessionId,
            projectTitle: activeProj?.title,
            selectedEntity: st.selection.entityId,
            contextText: options?.contextText,
            fileGithubIssue: Boolean(options?.fileGithubIssue),
          });
        }
      : undefined,
    onRecordRecentEdit: recordRecentEdit,
    onToggleFieldLock: (() => {
      let lockOpSeq = 0;
      const inFlightLockSeq = new Map<string, number>();
      return (path: string, locked: boolean, label?: string) => {
        if (!sessionClient) return;
        const cleanPath = normalizeFieldLockPath(path);
        if (!cleanPath) return;
        lockOpSeq += 1;
        const mySeq = lockOpSeq;
        inFlightLockSeq.set(cleanPath, mySeq);
        machine.contexts.session.in.fieldLockUpdated({
          path: cleanPath,
          owner: 'human:designer',
          locked,
        });
        if (label) {
          recordRecentEdit({ kind: locked ? 'lock' : 'unlock', target: label });
        }
        void sessionClient
          .setFieldLock(cleanPath, locked)
          .then((snap) => {
            if (disposed) return;
            if (inFlightLockSeq.get(cleanPath) === mySeq) {
              inFlightLockSeq.delete(cleanPath);
            }
            // Only apply whole-set snapshot if no newer lock mutation is still in flight
            if (mySeq === lockOpSeq && inFlightLockSeq.size === 0) {
              machine.contexts.session.in.fieldLocksSynced({
                locks: parseSnapshotFieldLocks(snap),
              });
            }
          })
          .catch((err) => {
            if (disposed) return;
            const isLatestForPath = inFlightLockSeq.get(cleanPath) === mySeq;
            if (isLatestForPath) {
              inFlightLockSeq.delete(cleanPath);
            }
            machine.group.batch(() => {
              if (isLatestForPath) {
                machine.contexts.session.in.fieldLockUpdated({
                  path: cleanPath,
                  owner: null,
                  locked: !locked,
                });
              }
              machine.contexts.studioShell.in.noticeShown({
                kind: 'error',
                text: err instanceof Error ? err.message : String(err),
              });
            });
          });
      };
    })(),
    onPreviewVariation: (id) => {
      void sessionClient?.previewVariation(id).catch(() => {});
    },
    onKeepVariation: (id, label) => {
      recordRecentEdit({ kind: 'keep', target: label });
      void sessionClient?.applyVariation(id).catch(() => {});
    },
    onDismissVariations: () => {
      void sessionClient?.discardVariations().catch(() => {});
    },
    resolveBlobUrl: (sha256) => channelClientRef.current?.blobUrl(sha256) ?? '',
  };

  // Mount all binders
  homeLibraryBinder = createHomeLibraryBinder(homeHostEl, env);
  stageBinder = createStageBinder(stageSlotEl, env);
  topBarBinder = createTopBarBinder(topBarSlotEl, env);
  bottomDockBinder = createBottomDockBinder(bottomDockSlotEl, env);
  leftPanelBinder = createLeftPanelBinder(leftSlotEl, env);
  rightPanelBinder = createRightPanelBinder(rightSlotEl, env);
  overlaysBinder = createSessionOverlaysBinder(overlaysSlotEl, env);
  quickFindBinder = createQuickFindBinder(quickFindHostEl, env);
  modalsBinder = createModalsBinder(modalsHostEl, env);
  const codeExportMount = mountCodeExportDrawerView(codeExportHostEl, codeExport.ctx, { scheduler });
  const variationsMount = mountVariationsGalleryView(variationsHostEl, variationsGallery.ctx, { scheduler });

  // Start Studio machine & open initial project
  machine.startHostEffects();
  machine.actions.appOpened({ projectId: props.project.id, projects: [props.project] });
  if (props.initialRightTab) {
    machine.contexts.studioShell.in.rightTabSelected({ tab: props.initialRightTab });
  }

  // Attach WS live session sync
  const wsCleanup = sessionClient
    ? attachStudioSessionWs({
        sessionClient,
        getState: () => machine.getState(),
        studio: machine,
        getProject: () => projectRef.current,
        getHost: () => hostRef.current,
        setHost: (nextHost) => {
          canvasCompare.dismiss();
          previewLease.reset();
          hostRef.current = nextHost;
          for (const cb of [...hostWaiters]) cb(nextHost);
          scheduleSync(true);
        },
        getSurfaceElement: () => surfaceRef.current,
        getBoardElements: () => boardEls,
        findActiveCanvas: () => resolveSurfaceCanvas(machine.getState().stage.activeCanvasId),
        engineRegistry,
        signalBus,
        compiledOutputCache,
        isDragLocked: () => dragLocked,
        pushBufferedCommand: (cmd) => bufferedHostCommands.push(cmd),
        getLiveCssOverlay: () => liveCssOverlay,
        getDraggingControls: () => editCommitCtrl.draggingControls(),
        getPendingEngineSnapshotMap: () => pendingEngineSnapshot,
        syncSnapshotIntoMachine,
        notifySessionMutated,
        onExportProgress: (prog) => onExportProgressRef.current?.(prog),
        onPresenceChange: (others) => onPresenceChangeRef.current?.(others),
        onRequestAiFix: requestEngineAiFix,
        selectPcPage: (path, focusTargetId, selectNodeId, opts) => {
          handleSelectPcPageRef.current?.(path, focusTargetId, selectNodeId, opts);
        },
        isHistoryModeActive: () => historyReel.isActive(),
        isCanvasPreviewActive: () => previewLease.isActive(),
        getCanvasPreviewOwner: () => previewLease.getOwner(),
        onLiveUpdateDuringPreview: () => previewLease.markLiveDirty(),
        payloadHydrator,
        onLiveUpdateDuringHistoryMode: () => historyReel.actions.notifyLiveUpdated(),
        onTakesUpdated: (takes, refs) => historyReel.actions.syncActiveTakes(takes, refs),
      })
    : () => {};

  // Keyboard shortcuts
  const handleHistoryEscape = (): boolean => {
    if (variationsGallery.isOpen()) {
      variationsGallery.close();
      return true;
    }
    if (codeExport.isOpen()) {
      codeExport.close();
      return true;
    }
    if (canvasCompare.isComparing()) {
      canvasCompare.dismiss();
      return true;
    }
    const hrSnap = historyReel.getSnapshot();
    const decision = decideEscapeCore(
      buildEscapeContext(machine.getState(), {
        historyActive: hrSnap.state.active,
        historyPrepared: Boolean(hrSnap.state.prepared || hrSnap.state.preparing),
      }),
    );
    if (decision.kind === 'dismissHistoryPrepared') {
      historyReel.actions.dismissPrepared();
      return true;
    }
    if (decision.kind === 'exitHistoryMode') {
      void historyReel.actions.exitHistoryMode();
      return true;
    }
    return false;
  };
  const unbindKeymap = bindStudioKeymap(commandRegistry, () => ({
    state: machine.getState(),
    studio: machine,
    handleHistoryEscape,
    createComponentFromSelection: pcActions.createComponentFromSelection,
    centerSelectedInCanvas: pcActions.centerSelectedInCanvas,
    deleteSelectedPcNode: pcActions.deleteSelectedPcNode,
    duplicateSelectedPcNode: pcActions.duplicateSelectedPcNode,
    startCompareBefore: () => canvasCompare.startHold(),
    endCompareBefore: () => canvasCompare.endHold(),
    toggleCodeExport: () => codeExport.toggle(),
    toggleVariationsGallery: () => variationsGallery.toggle(),
    isModalOverlayOpen: () => variationsGallery.isOpen() || codeExport.isOpen(),
  }));

  // Viewport pointer presence + file drag-and-drop listeners
  const onPointerEnter = () => {
    const rect = viewportEl.getBoundingClientRect();
    const sz = machine.getState().canvas.size;
    viewportOrigin = {
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: rect.height,
      vpW: sz.width,
      vpH: sz.height,
    };
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!sessionClient) return;
    const st = machine.getState();
    if (!st.session.collaborators.some((p) => p.kind !== 'agent')) return;
    const sz = st.canvas.size;
    if (!viewportOrigin || viewportOrigin.vpW !== sz.width || viewportOrigin.vpH !== sz.height) {
      const rect = viewportEl.getBoundingClientRect();
      viewportOrigin = {
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
        vpW: sz.width,
        vpH: sz.height,
      };
    }
    const { x: tx, y: ty, z } = st.canvas.transform;
    const safeZ = z > 0 ? z : 1;
    const wx = Math.round((e.clientX - viewportOrigin.left - tx) / safeZ);
    const wy = Math.round((e.clientY - viewportOrigin.top - ty) / safeZ);
    const prev = localCursorRef.current;
    if (!prev || Math.abs(wx - prev[0]) > 4 || Math.abs(wy - prev[1]) > 4) {
      localCursorRef.current = [wx, wy];
      const now = Date.now();
      if (now - lastCursorEmitAt >= 32) {
        lastCursorEmitAt = now;
        const ch = channelClientRef.current;
        if (ch?.currentSessionId) {
          const activeDoc =
            (st.session.activePcPath ?? projectRef.current.pcPath ?? '')
              .replace(/^\/+/, '')
              .replace(/^pc\//, '') || undefined;
          ch.publishVolatile({
            ...(activeDoc ? { activeDocument: activeDoc } : {}),
            cursor: { x: wx, y: wy, visible: true },
            selection: st.selection.entityIds,
            viewport: {
              x: Math.round(tx),
              y: Math.round(ty),
              width: Math.round(viewportOrigin.width),
              height: Math.round(viewportOrigin.height),
              zoom: Number(safeZ.toFixed(3)),
            },
          });
        } else {
          schedulePresenceSyncRef.current?.(false);
        }
      }
    }
  };
  const onPointerLeave = () => {
    viewportOrigin = null;
    if (localCursorRef.current) {
      localCursorRef.current = null;
      const st = machine.getState();
      if (st.session.collaborators.some((p) => p.kind !== 'agent')) {
        const ch = channelClientRef.current;
        if (ch?.currentSessionId) {
          const activeDoc =
            (st.session.activePcPath ?? projectRef.current.pcPath ?? '')
              .replace(/^\/+/, '')
              .replace(/^pc\//, '') || undefined;
          ch.publishVolatile({
            ...(activeDoc ? { activeDocument: activeDoc } : {}),
            cursor: { x: 0, y: 0, visible: false },
            selection: st.selection.entityIds,
          });
        } else {
          schedulePresenceSyncRef.current?.(false);
        }
      }
    }
  };
  const onDragOver = (e: DragEvent) => {
    if (e.dataTransfer && Array.from(e.dataTransfer.types).includes('Files')) {
      e.preventDefault();
      machine.contexts.studioShell.in.fileDragChanged({ dragging: true });
    }
  };
  const onDragLeave = (e: DragEvent) => {
    if (e.target === viewportEl) {
      machine.contexts.studioShell.in.fileDragChanged({ dragging: false });
    }
  };
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    machine.contexts.studioShell.in.fileDragChanged({ dragging: false });
    const files = Array.from(e.dataTransfer?.files ?? []);
    if (files.length === 0) return;

    const dotworkFile = files.find((f) => f.name.toLowerCase().endsWith('.dotwork'));
    if (dotworkFile) {
      if (props.onImportDotworkFile) {
        void props.onImportDotworkFile(dotworkFile);
      } else if (sessionClient) {
        void dotworkFile
          .arrayBuffer()
          .then((buf) => sessionClient.importDotwork(new Uint8Array(buf), dotworkFile.name, true));
      }
      return;
    }

    const host = hostRef.current;
    if (!host?.authoring?.onDropAction) return;
    const st = machine.getState();
    const activeTargetId = selectActiveProject(st)?.targetId ?? st.session.pcTree?.target ?? null;
    const plugin = activeTargetId ? engineRegistry.get(activeTargetId) : null;
    if (!plugin?.dropActions) return;
    for (const dropped of files) {
      const kind = classifyDropSourceKind(dropped.name, dropped.type);
      const actions = plugin.dropActions(kind);
      const chosen = actions.find((a) => a.defaultAction) ?? actions[0];
      if (!chosen) continue;
      void dropped
        .arrayBuffer()
        .then((buf) => {
          const bytes = new Uint8Array(buf);
          const isTextKind = kind === 'json' || kind === 'svg' || kind === 'text' || kind === 'pc';
          return host.authoring?.onDropAction?.(chosen.id, {
            id: `drop-${Date.now().toString(36)}`,
            kind,
            filename: dropped.name,
            text: isTextKind ? new TextDecoder().decode(bytes) : undefined,
            bytes,
            mimeType: dropped.type || undefined,
          });
        })
        .catch(() => {});
      break;
    }
  };
  viewportEl.addEventListener('pointerenter', onPointerEnter);
  viewportEl.addEventListener('pointermove', onPointerMove);
  viewportEl.addEventListener('pointerleave', onPointerLeave);
  viewportEl.addEventListener('dragover', onDragOver);
  viewportEl.addEventListener('dragleave', onDragLeave);
  viewportEl.addEventListener('drop', onDrop);

  // Machine & History & Attention subscriptions
  let prevSelectedId = machine.getState().selection.entityId;
  let prevCollab = machine.getState().session.collaborators;
  let prevRects = machine.getState().stage.rects;
  let prevPendingArtboards = machine.getState().session.pendingArtboards;
  let prevPcInterface = machine.getState().stage.pcInterface;
  let prevFollowMode = machine.getState().session.followMode;
  let prevFollowingPeerId = machine.getState().session.followingPeerId;
  let prevFollowKey: string | null = null;

  const resolveFollowPrincipal = (st: ReturnType<typeof machine.getState>): string | null => {
    const fm = st.session.followMode;
    if (fm.kind === 'off' || fm.paused) return null;
    const peerId = fm.kind === 'peer' ? fm.peerId : fm.activePeerId;
    if (!peerId) return null;
    const peer = st.session.collaborators.find((c) => c.id === peerId);
    const pid = (peer as { principalId?: string } | undefined)?.principalId ?? peerId;
    return pid === 'p:local-owner' ? 'local' : pid;
  };

  const unsubMachine = machine.subscribe(() => {
    const st = machine.getState();

    // 1. History element time-machine selection sync
    const selectedId = st.selection.entityId;
    if (selectedId !== prevSelectedId) {
      prevSelectedId = selectedId;
      if (!(syncingScopeRectKey && selectedId === syncingScopeRectKey)) {
        const hrSnap = historyReel.getSnapshot();
        if (hrSnap.state.active && !st.canvas.placingComment) {
          const scope = hrSnap.state.elementScope;
          if (!selectedId) {
            if (scope) void historyReel.actions.clearElementTimeMachine();
          } else {
            const target = resolveHistoryElementTarget(
              st.session.pcTree,
              selectedId,
              st.session.activePcPath ?? hrSnap.state.canvasPath,
              st.stage.sceneIndex,
            );
            if (
              target &&
              !(
                scope &&
                scope.elementId === target.elementId &&
                scope.rectKey === target.rectKey &&
                scope.file === target.file
              )
            ) {
              void historyReel.actions.enterElementTimeMachine(target);
            }
          }
        }
      }
    }

    // 2. Attention & follow camera sync
    let shouldSyncFollowCamera = false;
    if (st.session.collaborators !== prevCollab) {
      prevCollab = st.session.collaborators;
      attentionHandle?.onCollaboratorsChanged();
      shouldSyncFollowCamera = true;
    }
    if (st.stage.rects !== prevRects) {
      prevRects = st.stage.rects;
      attentionHandle?.onRectsCaptured();
      shouldSyncFollowCamera = true;
    }
    if (st.session.pendingArtboards !== prevPendingArtboards) {
      prevPendingArtboards = st.session.pendingArtboards;
      shouldSyncFollowCamera = true;
    }
    if (st.stage.pcInterface !== prevPcInterface) {
      prevPcInterface = st.stage.pcInterface;
      shouldSyncFollowCamera = true;
    }
    if (
      st.session.followMode !== prevFollowMode ||
      st.session.followingPeerId !== prevFollowingPeerId
    ) {
      prevFollowMode = st.session.followMode;
      prevFollowingPeerId = st.session.followingPeerId;
      shouldSyncFollowCamera = true;
    }
    if (shouldSyncFollowCamera) attentionHandle?.syncFollowedPeerCamera();
    const nextFollow = resolveFollowPrincipal(st);
    if (nextFollow !== prevFollowKey) {
      prevFollowKey = nextFollow;
      onFollowChangeRef.current?.(nextFollow);
    }

    scheduleSync();
  });

  const unsubHistory = historyReel.subscribe(() => scheduleSync());
  const unsubCompare = canvasCompare.subscribe(() => scheduleSync(true));
  const unsubCodeExport = codeExport.subscribe(() => scheduleSync(true));
  const unsubVariations = variationsGallery.subscribe(() => scheduleSync(true));
  const unsubPayloadCompare = payloadHydrator.subscribeCompare(() => {
    canvasCompare.syncAvailability();
    scheduleSync();
  });
  const unsubTelemetry = machine.telemetry.subscribe(() => {
    if (!disposed) bottomDockBinder?.sync();
  });

  // Initial synchronous render!
  syncAllBinders();

  // Track last applied dynamic props so parent React re-renders (e.g. DotworkStudio.tsx)
  // never clobber user-toggled panels, right-panel tabs, or active `.pc` page selection!
  let prevEnableSelfHostHmr = Boolean(props.enableSelfHostHmr);
  let prevIsActive = props.isActive ?? true;
  let prevPcPath = props.project.pcPath;
  let prevInitialRightTab = props.initialRightTab;
  let prevHideChat = Boolean(props.hideChat);
  let prevLayout = props.layout ?? 'full';
  let prevActiveTrigger = props.activeTrigger;

  const applyPropUpdates = (next: Partial<DotworkStudioProps>) => {
    props = { ...props, ...next };
    projectRef.current = props.project;
    sessionIdRef.current = props.sessionId ?? null;
    onPresenceChangeRef.current = props.onPresenceChange;
    onSelectionContextRef.current = props.onSelectionContext;
    onRightTabChangeRef.current = props.onRightTabChange;
    onDirtyRef.current = props.onDirty;
    onTriggersChangeRef.current = props.onTriggersChange;
    onSelectTriggerRef.current = props.onSelectTrigger;
    onExportRef.current = props.onExportDotwork;
    onExportProgressRef.current = props.onExportProgress;
    onSessionMutatedRef.current = props.onSessionMutated;
    onFollowChangeRef.current = props.onFollowChange;
    env.onBackHome = props.onBackHome;

    const nextEnableSelfHostHmr = Boolean(props.enableSelfHostHmr);
    if (nextEnableSelfHostHmr !== prevEnableSelfHostHmr) {
      prevEnableSelfHostHmr = nextEnableSelfHostHmr;
      syncSelfHostHmr(nextEnableSelfHostHmr);
    }

    const nextIsActive = props.isActive ?? true;
    if (nextIsActive !== prevIsActive) {
      prevIsActive = nextIsActive;
      if (hostRef.current) {
        const desiredPlaying = nextIsActive ? (machine.getState().stage.playing ?? true) : false;
        hostRef.current.send({ kind: 'setPlaying', playing: desiredPlaying });
      }
    }

    const s = machine.getState();
    const nextPcPath = props.project.pcPath;
    if (nextPcPath !== prevPcPath) {
      prevPcPath = nextPcPath;
      if (nextPcPath && nextPcPath !== s.session.activePcPath) {
        machine.actions.setActivePcPath(nextPcPath);
      }
    }

    const nextInitialRightTab = props.initialRightTab;
    const nextHideChat = Boolean(props.hideChat);
    if (nextInitialRightTab !== prevInitialRightTab || nextHideChat !== prevHideChat) {
      prevInitialRightTab = nextInitialRightTab;
      prevHideChat = nextHideChat;
      const targetTab =
        nextHideChat && nextInitialRightTab === 'chat' ? 'design' : nextInitialRightTab;
      if (targetTab && s.workspace.rightPanelTab !== targetTab) {
        machine.contexts.studioShell.in.rightTabSelected({ tab: targetTab });
      } else if (nextHideChat && s.workspace.rightPanelTab === 'chat') {
        machine.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
      }
    }

    const nextLayout = props.layout ?? 'full';
    if (nextLayout !== prevLayout) {
      prevLayout = nextLayout;
      const wantLeft = nextLayout === 'full';
      const wantRight = nextLayout !== 'canvas';
      if (s.workspace.leftPanelOpen !== wantLeft) {
        machine.contexts.studioShell.in.panelToggled({ side: 'left' });
      }
      if (s.workspace.rightPanelOpen !== wantRight) {
        machine.contexts.studioShell.in.panelToggled({ side: 'right' });
      }
    }

    const nextActiveTrigger = props.activeTrigger;
    if (nextActiveTrigger !== prevActiveTrigger) {
      prevActiveTrigger = nextActiveTrigger;
      if (nextActiveTrigger) {
        if (
          s.stage.canvases.some((c) => c.id === nextActiveTrigger) &&
          s.stage.activeCanvasId !== nextActiveTrigger
        ) {
          machine.actions.selectCanvas(nextActiveTrigger);
        } else if (s.stage.playtest?.cues.some((c) => c.id === nextActiveTrigger)) {
          machine.actions.fireCue(nextActiveTrigger);
        }
      }
    }
    scheduleSync(true);
  };

  return {
    update: applyPropUpdates,
    capturePreviewPng(): string | null {
      const st = machine.getState();
      if (st.stage.loading) return null;
      const candidate = resolveSurfaceCanvas(st.stage.activeCanvasId);
      if (
        !candidate ||
        candidate.style?.display === 'none' ||
        candidate.width === 0 ||
        candidate.height === 0
      ) {
        return null;
      }
      try {
        return candidate.toDataURL('image/png');
      } catch {
        return null;
      }
    },
    capturePreviewPngAsync: capturePreviewPngAsyncImpl,
    exportDotwork: exportDotworkImpl,
    executeCommand(commandId: string): boolean {
      return commandRegistry.execute(commandId, {
        state: machine.getState(),
        studio: machine,
        handleHistoryEscape,
        createComponentFromSelection: pcActions.createComponentFromSelection,
        centerSelectedInCanvas: pcActions.centerSelectedInCanvas,
        deleteSelectedPcNode: pcActions.deleteSelectedPcNode,
        duplicateSelectedPcNode: pcActions.duplicateSelectedPcNode,
        startCompareBefore: () => canvasCompare.startHold(),
        endCompareBefore: () => canvasCompare.endHold(),
        toggleCodeExport: () => codeExport.toggle(),
        toggleVariationsGallery: () => variationsGallery.toggle(),
        isModalOverlayOpen: () => variationsGallery.isOpen() || codeExport.isOpen(),
      });
    },
    listCommands(): CommandListEntry[] {
      return commandRegistry.list(machine.getState(), isMacPlatform);
    },
    followPrincipal(principalId: string | null): void {
      const wanted = principalId?.trim() || null;
      if (!wanted) {
        machine.actions.toggleFollowPeer(null);
        return;
      }
      const st = machine.getState();
      const isLocalAlias = (id: string | undefined) => id === 'local' || id === 'p:local-owner';
      const hit = st.session.collaborators.find((c) => {
        const cPid = (c as { principalId?: string }).principalId;
        return (
          c.id === wanted ||
          cPid === wanted ||
          (isLocalAlias(wanted) && (isLocalAlias(cPid) || isLocalAlias(c.id)))
        );
      });
      if (hit) {
        machine.contexts.session.in.followModeUpdated({
          mode: { kind: 'peer', peerId: hit.id, paused: false },
        });
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      rootSyncTask.alive = false;
      viewportEl.removeEventListener('pointerenter', onPointerEnter);
      viewportEl.removeEventListener('pointermove', onPointerMove);
      viewportEl.removeEventListener('pointerleave', onPointerLeave);
      viewportEl.removeEventListener('dragover', onDragOver);
      viewportEl.removeEventListener('dragleave', onDragLeave);
      viewportEl.removeEventListener('drop', onDrop);
      unbindKeymap();
      unsubTelemetry();
      unsubPayloadCompare();
      unsubVariations();
      unsubCodeExport();
      unsubCompare();
      unsubHistory();
      unsubMachine();
      wsCleanup();
      attentionHandle?.dispose();
      attentionHandle = null;
      unbindBundlerConfirm?.();
      liveCssOverlay?.dispose();
      homeLibraryBinder?.dispose();
      stageBinder?.dispose();
      topBarBinder?.dispose();
      bottomDockBinder?.dispose();
      leftPanelBinder?.dispose();
      rightPanelBinder?.dispose();
      overlaysBinder?.dispose();
      quickFindBinder?.dispose();
      modalsBinder?.dispose();
      variationsMount.destroy();
      codeExportMount.destroy();
      ws.destroy();
      viewportShell.destroy();
      variationsGallery.dispose();
      codeExport.dispose();
      canvasCompare.dispose();
      historyReel.dispose();
      editCommitCtrl.dispose();
      machine.dispose();
      previewProvider.dispose();
      resizeObs?.disconnect();
      hostRef.current?.dispose();
      hostRef.current = null;
      surfaceRef.current = null;
      rootEl.replaceChildren();
    },
  };
}
