import React, {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useReducer,
  useRef,
} from 'react';
import { createMachine, type Stamped } from '@fourthplaces/machine';
import { MachineProvider } from '@fourthplaces/machine/react';
import {
  loadCodeModule,
  loadCustomEnginePlugin,
  registerPortableGpuWebGL2RunnerFactory,
  restoreEngineSnapshot,
} from '@dotwork/code-runtime';
import {
  PortableGpuWebGL2Runner,
  type PortableGpuInstanceAttr,
  type PortableGpuPassSpec,
} from '@dotwork/render-host/gpu';
import {
  ShortcutsModal,
} from '@dotwork/ui';
import { formatAgentStepBadge } from './session/agentUi.ts';
import { useHistoryReel } from './session/useHistoryReel.ts';
import type { WorkspaceChannelClient } from './session/channelClient.ts';
import {
  createStudioAttentionController,
  type StudioAttentionHandle,
} from './session/attentionController.ts';
import {
  createLiveCssOverlayController,
  type LiveCssOverlayController,
} from './session/pcSelfHostHmr.ts';
import { buildFilmstripTimes } from './session/motionChoreography.ts';
import {
  bindStudioKeymap,
  createStudioCommandRegistry,
  type CommandListEntry,
} from './commands/registry.ts';
import {
  createHtmlPreviewProvider,
  createHtmlStageHost,
  htmlEnginePlugin,
  type HtmlCssOutput,
} from '@dotwork/html-host';
import { brushworkEnginePlugin, createMainStageHost } from '@dotwork/particle-host';
import {
  classifyDropSourceKind,
  createSignalBus,
  RenderEngineRegistry,
  type BookDocument,
  type ComponentPreviewProvider,
  type DropSource,
  type PersistedBoardSnapshot,
  type RenderEnginePlugin,
  type RendererCommand,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  createSkinStageHost,
  skinEnginePlugin,
} from '@dotwork/render-host';
import { initialState, type DotworkState } from './app/state.ts';
import type { DotworkEvent } from './app/events.ts';
import {
  findStyleSchemaForControl,
  registerEnginePluginMeta,
} from './app/inspector.ts';
import { rootReducer } from './app/reducer.ts';
import {
  buildEscapeContext,
  createInitialEditSessionState,
  decideEscapeCore,
  transitionEditSessionCore,
  type EditSessionState,
} from './app/designerCore.ts';
import {
  selectActiveBranch,
  selectActiveProject,
  selectActiveVariantCombo,
} from './app/selectors.ts';
import type { RightPanelTab } from './domains/workspace/state.ts';
import {
  INITIAL_STUDIO_SHELL,
  studioShellReducer,
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  type StudioProject,
} from './app/projectFactories.ts';
import {
  applyPatchToHost,
  buildStudioFocus,
  captureCanvasPngAsync,
  waitAnimationFrames,
} from './session/focusAndPatch.ts';
import { attachStudioSessionWs } from './session/wsSessionSync.ts';
import { createPcActions } from './session/pcActions.ts';
import { catalogEngine, type CatalogEngineDeps } from './domains/catalog/engine.ts';
import { stageEngine, type StageEngineDeps } from './domains/stage/engine.ts';
import {
  buildStageSessionSyncEvent,
  stageSessionSyncEngine,
  type StageSessionSyncDeps,
} from './domains/stage/pcSyncEngine.ts';
import { storeEngine, type StoreEngineDeps } from './domains/store/engine.ts';
import { designerEngine, type DesignerEngineDeps } from './domains/designer/engine.ts';
import { logEngine, type LogEngineDeps } from './domains/log/engine.ts';
import { roomEngine, type RoomEngineDeps } from './domains/notes/roomEngine.ts';
import { pipelineEngine, type PipelineEngineDeps } from './domains/pipeline/engine.ts';
import { sessionEngine, type SessionEngineDeps } from './domains/session/engine.ts';
import { channelEngine, type ChannelEngineDeps } from './domains/session/channelEngine.ts';
import { App } from './containers/App.tsx';
import { SessionOverlays } from './containers/SessionOverlays.tsx';
import { DotworkSessionClient } from './session/client.ts';
import {
  buildBrushworkTransformParams,
  createHoldTransformCommitter,
} from './session/brushworkTransform.ts';
import { hostBridgeEngine, type HostBridgeEngineDeps } from './session/hostBridgeEngine.ts';
import {
  resolveComponentInsertPlan,
  resolveHistoryElementTarget,
  resolvePcNodeByRuntimeId,
  resolveScopedInspectVirtId,
} from './session/pcLayerTree.ts';
import {
  buildInsertComponentOp,
  buildPcControlMutations,
  buildPcResetMutations,
  findComponentForSelection,
} from './session/pcInspector.ts';
import type {
  ExportDotworkResult,
  ParticipantPresence,
  PcLayerNode,
  PcMutationOp,
  StudioExportProgress,
  StudioRecentEdit,
  StudioSessionSnapshot,
  StudioTrigger,
} from './session/types.ts';
import { FALLBACK_BOOK } from './domains/catalog/loader.ts';

export {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  type StudioProject,
};

function computePortableInstanceAttributes(
  layout: readonly { name: string; format: PortableGpuInstanceAttr['format'] }[],
): PortableGpuInstanceAttr[] {
  const meta: Record<PortableGpuInstanceAttr['format'], { size: number; align: number }> = {
    f32: { size: 4, align: 4 },
    f32x2: { size: 8, align: 4 },
    f32x3: { size: 12, align: 4 },
    f32x4: { size: 16, align: 4 },
    unorm8x4: { size: 4, align: 4 },
    u32: { size: 4, align: 4 },
  };
  let offset = 0;
  return layout.map((field, location) => {
    const info = meta[field.format] ?? { size: 4, align: 4 };
    offset = Math.ceil(offset / info.align) * info.align;
    const attr: PortableGpuInstanceAttr = {
      name: field.name,
      location,
      format: field.format,
      offsetBytes: offset,
    };
    offset += info.size;
    return attr;
  });
}

// Register the shared WebGL2 `portable-gpu` runner once so any `defineGpuEngine()` custom engine
// loaded from `/engines-esm/` executes its compiled WGSL->GLSL ES 300 passes directly on WebGL2.
registerPortableGpuWebGL2RunnerFactory((gl, passes, layout, strideBytes) => {
  const instanceAttributes = computePortableInstanceAttributes(layout);
  const specs: PortableGpuPassSpec[] = passes.map((p) => {
    const scaleMatch = p.size ? /\*\s*([0-9.]+)/.exec(p.size) : null;
    const scale = scaleMatch ? Number(scaleMatch[1]) || 1 : 1;
    return {
      id: p.id,
      glslEs300Vs: p.compiled?.glslEs300Vs ?? '',
      glslEs300Fs: p.compiled?.glslEs300Fs ?? '',
      glslVertexUboBlocks: p.compiled?.glslVertexUboBlocks ?? [],
      glslFragmentUboBlocks: p.compiled?.glslFragmentUboBlocks ?? [],
      glslUsesFirstInstanceUniform: p.compiled?.glslUsesFirstInstanceUniform,
      blend: p.blend,
      loadOp: p.loadOp,
      isFinalPresent: p.isFinalPresent,
      feedback: Boolean(p.feedback),
      scale,
      drawMode: p.drawMode,
      instanceStrideBytes: p.isFinalPresent ? undefined : strideBytes,
      instanceAttributes: p.isFinalPresent ? undefined : instanceAttributes,
    };
  });
  const runner = new PortableGpuWebGL2Runner(gl, specs);
  return {
    draw: (w, h, input) => runner.draw(w, h, input),
    clearOffscreen: () => runner.clearOffscreen(),
    dispose: () => runner.dispose(),
  };
});

type EmbeddedEngineDeps = CatalogEngineDeps &
  StageEngineDeps &
  StageSessionSyncDeps &
  StoreEngineDeps &
  DesignerEngineDeps &
  LogEngineDeps &
  RoomEngineDeps &
  PipelineEngineDeps &
  SessionEngineDeps &
  ChannelEngineDeps &
  HostBridgeEngineDeps;

export interface DotworkStudioHandle {
  /** Captures a PNG data URL from the live WebGL2/WebGPU canvas for `.dotproj` thumbnails. */
  capturePreviewPng(): string | null;
  /** Exports the current design as a `.dotwork` bundle via the session endpoint or live host. */
  exportDotwork(): Promise<ExportDotworkResult | null>;
  /** Executes a registered Studio command by ID (e.g. from native OS menus or command palettes). */
  executeCommand(commandId: string): boolean;
  /** Lists all registered Studio commands with active-context flags & formatted shortcuts. */
  listCommands(): CommandListEntry[];
  /** Engages or clears Follow Mode on a collaborator matching `principalId` (or session `id`). */
  followPrincipal(principalId: string | null): void;
}

export interface DotworkStudioProps {
  /** The project to load inside the real Dotwork Studio canvas. */
  project: StudioProject;
  /** Optional custom Brushwork book loader (defaults to built-in Twin Orbs starter). */
  bookLoader?: (project: StudioProject) => Promise<BookDocument>;
  /** Optional persisted render-board snapshot to hydrate tuned dials/roles/scenes. */
  initialSnapshot?: PersistedBoardSnapshot | null;
  /** Optional active session ID on `dotwork-server`. */
  sessionId?: string;
  /** Optional host-provided per-session HTTP endpoint on `dotwork-server`. */
  endpoint?: string;
  /** Optional capabilities endpoint; defaults to `<parent-of-endpoint>/capabilities`. */
  capabilitiesEndpoint?: string;
  /** `'full'` (left + right panels open), `'slim'` (left panel collapsed for side-by-side embeds), or `'canvas'` (both sidebars collapsed for compact tiles). */
  layout?: 'full' | 'slim' | 'canvas';
  /** Host -> Studio active trigger/scene sync. */
  activeTrigger?: string | null;
  /** Studio -> Host callback when the user switches scenes/triggers inside the Studio. */
  onSelectTrigger?: (triggerId: string) => void;
  /** Studio -> Host callback exposing the active design's scenes & cues. */
  onTriggersChange?: (triggers: StudioTrigger[]) => void;
  /** Called when clicking the Home button in the Left Entities panel. */
  onBackHome?: () => void;
  /** Called when the user modifies dials, roles, layers, or canvases in this project. */
  onDirty?: () => void;
  /** Called when the user exports a `.dotwork` bundle. */
  onExportDotwork?: (result: ExportDotworkResult) => void | Promise<void>;
  /** Called with live non-blocking export progress updates (`preparing` -> `capturing` -> `encoding` -> `done` | `error`). */
  onExportProgress?: (progress: StudioExportProgress) => void;
  /** Called when collaborator or AI agent presence changes on this session. */
  onPresenceChange?: (participants: ParticipantPresence[]) => void;
  /** Called when a `.dotwork` file is dropped directly onto the Studio canvas. */
  onImportDotworkFile?: (file: File) => void | Promise<void>;
  /** Called when Chat re-renders from sources or History Undo/Redo restores the project state. */
  onSessionMutated?: (
    snapshot: StudioSessionSnapshot,
    reason: 'resynthesized' | 'restored' | 'turn',
  ) => void;
  /** Optional custom fetch implementation. */
  fetchImpl?: typeof globalThis.fetch;
  /** Optional additional target engine plugins (e.g. custom WebGL/Canvas/Game engines). */
  enginePlugins?: RenderEnginePlugin[];
  /** Optional list of target rendering engines to show in the left sidebar Engine dropdown. */
  engines?: Array<{ id: string; label: string }>;
  /** Currently active target engine ID for the left sidebar Engine dropdown. */
  activeEngineId?: string | null;
  /** Called when the user switches rendering engines from the left sidebar Engine dropdown. */
  onSelectEngine?: (engineId: string) => void;
  /** Optional initial right sidebar tab (`'design' | 'properties' | 'chat'`), preserved across studio reloads. */
  initialRightTab?: RightPanelTab;
  /** Called whenever the user switches the right sidebar tab (`'design' | 'properties' | 'chat'`). */
  onRightTabChange?: (tab: RightPanelTab) => void;
  /**
   * Explicit opt-in for live Paperclip self-host CSS HMR (e.g. when the host verifies the open
   * workspace is Dotwork Studio's own `libs/ui/src/studio-ui.dotproj`). Defaults to `false`.
   */
  enableSelfHostHmr?: boolean;
  /** Stable per-window identity (`?window=<id>` or tab-minted on load) isolating multi-window steering. */
  windowId?: string | null;
  /** True when `windowId` came from an explicit `?window=<id>` host/agent binding. */
  windowBound?: boolean;
  /** Hide the built-in Chat tab, for hosts whose own agent drives the session over MCP. */
  hideChat?: boolean;
  /** Called when the person selects (or clears) something on the canvas, so a host can show it
   *  to its agent. `data` is `null` when the selection is cleared. */
  onSelectionContext?: (context: StudioSelectionContext) => void;
  /** Called when internal Follow Mode starts, switches target, or breaks free (`null`). */
  onFollowChange?: (targetPrincipalId: string | null) => void;
}

/** What the person has selected on the canvas, as a host shows it to its agent. */
export interface StudioSelectionContext {
  label: string;
  data: { sessionId: string | null; entityId: string; name: string; parentId: string | null } | null;
}

/**
 * The portable Dotwork Studio experience (`Stage` + Paperclip `ToolsLayer` +
 * `LeftEntitiesPanel` + `RightDesignerPanel` + `Explore` + `Transitions` + `States` + `AI Designer`)
 * with zero Home gallery, zero `localStorage`, and zero hardcoded `/api/*` coupling.
 */
export const DotworkStudio = forwardRef<DotworkStudioHandle, DotworkStudioProps>(
  function DotworkStudio(props, ref) {
    const {
      project,
      bookLoader,
      initialSnapshot = null,
      endpoint,
      capabilitiesEndpoint,
      layout = 'full',
      activeTrigger,
      onSelectTrigger,
      onTriggersChange,
      onBackHome,
      onDirty,
      onExportDotwork,
      onExportProgress,
      onPresenceChange,
      onImportDotworkFile,
      onSessionMutated,
      fetchImpl,
      enginePlugins,
      engines,
      activeEngineId,
      onSelectEngine,
      initialRightTab,
      onRightTabChange,
      hideChat = false,
      windowId = null,
      windowBound = false,
      onSelectionContext,
      onFollowChange,
      enableSelfHostHmr = false,
    } = props;

    const windowIdRef = useRef<string | null>(windowId ?? null);
    windowIdRef.current = windowId ?? null;
    const windowBoundRef = useRef<boolean>(Boolean(windowBound && windowId));
    windowBoundRef.current = Boolean(windowBound && windowId);

    const liveCssOverlayRef = useRef<LiveCssOverlayController | null>(null);
    useEffect(() => {
      if (!enableSelfHostHmr) {
        liveCssOverlayRef.current?.dispose();
        liveCssOverlayRef.current = null;
        return;
      }
      const ctrl = createLiveCssOverlayController({
        showSafeModePill: false,
        onPickSource: (picked) => {
          machineRef.current?.dispatch({
            type: 'canvas/targetFocused',
            targetId: picked.component,
            select: true,
          });
        },
      });
      liveCssOverlayRef.current = ctrl;

      // Reconcile per-file live overlays cleanly when Vite's Paperclip HMR plugin confirms disk CSS.
      const hot = (
        import.meta as unknown as {
          hot?: {
            on?: (ev: string, cb: (data: { compiled?: Array<{ file: string; styleHash: string }> }) => void) => void;
            off?: (ev: string, cb: (data: { compiled?: Array<{ file: string; styleHash: string }> }) => void) => void;
          };
        }
      ).hot;
      const onBundlerConfirm = (data: { compiled?: Array<{ file: string; styleHash: string }> }) => {
        for (const item of data?.compiled ?? []) {
          const baseName = item.file.split('/').pop() ?? item.file;
          ctrl.confirmBundlerHash(item.file, item.styleHash) ||
            ctrl.confirmBundlerHash(baseName, item.styleHash);
        }
      };
      hot?.on?.('paperclip:bundler-confirm', onBundlerConfirm);

      return () => {
        hot?.off?.('paperclip:bundler-confirm', onBundlerConfirm);
        ctrl.dispose();
        liveCssOverlayRef.current = null;
        if (typeof document !== 'undefined') {
          document.documentElement.removeAttribute('data-pc-variant');
        }
      };
    }, [enableSelfHostHmr]);

    const [shell, dispatchShell] = useReducer(studioShellReducer, INITIAL_STUDIO_SHELL);
    const shortcutsOpenRef = useRef(shell.shortcutsOpen);
    shortcutsOpenRef.current = shell.shortcutsOpen;
    const commandRegistry = useMemo(() => createStudioCommandRegistry(), []);
    const isMacPlatform = useMemo(
      () => typeof navigator !== 'undefined' && /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent),
      [],
    );
    const previewBaselineRef = useRef<PersistedBoardSnapshot | null>(null);
    const draggingControlsRef = useRef<Set<string>>(new Set());
    const editSessionRef = useRef<EditSessionState>(createInitialEditSessionState());
    const heldAiParamsRef = useRef<Map<string, unknown>>(new Map());
    const pendingEngineSnapshotRef = useRef<Map<string, unknown>>(new Map());
    const recentEditsRef = useRef<StudioRecentEdit[]>([]);

    const recordRecentEdit = useCallback((entry: Omit<StudioRecentEdit, 'at'>) => {
      const list = recentEditsRef.current;
      const now = Date.now();
      const prev = list[list.length - 1];
      if (prev && prev.kind === entry.kind && prev.target === entry.target && now - prev.at < 1500) {
        list[list.length - 1] = { ...entry, at: now };
      } else {
        list.push({ ...entry, at: now });
        if (list.length > 24) list.splice(0, list.length - 24);
      }
    }, []);

    const pcScrubQueueRef = useRef<{
      inFlight: boolean;
      timer: ReturnType<typeof setTimeout> | null;
      flush: (() => void) | null;
      pending: Map<
        string,
        {
          targetId: string | null;
          controlId: string;
          value: import('@dotwork/stage-protocol').InspectorControlValue;
          seq?: number;
        }
      >;
    }>({ inFlight: false, timer: null, flush: null, pending: new Map() });
    const holdTransformCommitterRef = useRef<ReturnType<typeof createHoldTransformCommitter> | null>(
      null,
    );

    const handleControlDragStateChange = useCallback((controlId: string, dragging: boolean) => {
      const st = machineRef.current?.getState();
      const docGen = st?.session.pcTree?.revision ?? 0;
      const selId = st?.selection.entityId ?? controlId;
      const targetRef = st?.selection.selectedRef ?? {
        targetId: st?.stage.pcInterface?.target ?? 'html',
        surfaceId: 'main',
        mountPath: [],
        runtimeId: selId,
        virtId: selId,
      };
      if (dragging) {
        draggingControlsRef.current.add(controlId);
        const beginRes = transitionEditSessionCore(editSessionRef.current, {
          type: 'begin',
          docGeneration: docGen,
          surfaceId: 'main',
          target: targetRef,
          originValues: {},
        });
        editSessionRef.current = beginRes.state;
        return;
      }
      draggingControlsRef.current.delete(controlId);
      const queue = pcScrubQueueRef.current;
      if (queue.timer) {
        clearTimeout(queue.timer);
        queue.timer = null;
      }
      let shouldFlush = true;
      const activeEdit = editSessionRef.current.active;
      if (activeEdit) {
        const commitRes = transitionEditSessionCore(editSessionRef.current, {
          type: 'commit',
          editId: activeEdit.editId,
          docGeneration: docGen,
        });
        editSessionRef.current = commitRes.state;
        // Only flush AST commit when Rust EditSession confirms dirty release for this docGeneration.
        shouldFlush = commitRes.effects.some((e) => e.kind === 'commitWorkspaceTransaction');
        if (!shouldFlush) {
          queue.pending.clear();
        }
      }
      if (shouldFlush) {
        queue.flush?.();
      }
      holdTransformCommitterRef.current?.flush();
      const host = hostRef.current;
      if (!host?.authoring) return;
      const ctrlBare = controlId.includes('.') ? (controlId.split('.').pop() ?? controlId) : controlId;
      for (const [k, v] of Array.from(heldAiParamsRef.current.entries())) {
        const bare = k.includes('.') ? (k.split('.').pop() ?? k) : k;
        if (k === controlId || bare === controlId || bare === ctrlBare) {
          heldAiParamsRef.current.delete(k);
          if ((k.includes('.') || k.includes(':')) && host.authoring.setControl) {
            host.authoring.setControl(k, v as number | string | boolean);
          } else {
            host.authoring.setParam?.(k, v);
          }
        }
      }
    }, []);

    const sessionClient = useMemo(
      () =>
        endpoint
          ? new DotworkSessionClient({ endpoint, capabilitiesEndpoint, fetchImpl })
          : null,
      [endpoint, capabilitiesEndpoint, fetchImpl],
    );

    const engineRegistry = useMemo(() => {
      const reg = new RenderEngineRegistry();
      reg.register(skinEnginePlugin);
      reg.register(brushworkEnginePlugin);
      reg.register({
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
                  const state = machineRef.current?.getState();
                  const activeProj = (state ? selectActiveProject(state) : null) ?? projectRef.current;
                  const targetPcPath = state?.session.activePcPath ?? activeProj.pcPath;
                  if (!targetPcPath) return;
                  void sessionClient
                    .compilePcFile(targetPcPath)
                    .then((compiled) => {
                      if (compiled?.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
                        hostRef.current?.send({
                          kind: 'updateMountedArtifacts',
                          artifacts: compiled.mountedArtifacts,
                        });
                        machineRef.current?.dispatch({
                          type: 'stage/mountedArtifactsSynced',
                          artifacts: compiled.mountedArtifacts,
                        });
                      }
                      if (compiled?.payload) {
                        hostRef.current?.send({ kind: 'applyPayload', payload: compiled.payload });
                      }
                    })
                    .catch(() => {});
                }
              : undefined,
          }),
      });
      for (const extra of enginePlugins ?? []) {
        reg.register(extra);
      }
      for (const plugin of reg.list()) {
        registerEnginePluginMeta(plugin);
      }
      return reg;
    }, [sessionClient, enginePlugins]);

    const signalBus = useMemo(() => createSignalBus(), []);
    const hostRef = useRef<StageHost | null>(null);
    const localCursorRef = useRef<[number, number] | null>(null);
    const lastCursorEmitAtRef = useRef<number>(0);
    const viewportOriginRef = useRef<{
      left: number;
      top: number;
      width: number;
      height: number;
      vpW: number;
      vpH: number;
    } | null>(null);
    const schedulePresenceSyncRef = useRef<((forcePreview?: boolean) => void) | null>(null);
    const handleSelectPcPageRef = useRef<
      ((path: string, focusComponent?: string, focusNodeId?: string, opts?: { preserveFollow?: boolean }) => void) | null
    >(null);
    const handlePcLayerMutateRef = useRef<
      ((op: PcMutationOp | PcMutationOp[], label?: string) => void) | null
    >(null);
    const dragLockedRef = useRef(false);
    const bufferedHostCommandsRef = useRef<RendererCommand[]>([]);
    const compiledOutputCacheRef = useRef(new Map<string, HtmlCssOutput>());
    const sessionIdRef = useRef<string | null>(props.sessionId ?? null);
    sessionIdRef.current = props.sessionId ?? null;

    const previewProvider = useMemo<ComponentPreviewProvider>(() => {
      const domProvider = createHtmlPreviewProvider({
        resolveOutput: async (file) => {
          const pcPath =
            file ||
            machineRef.current?.getState().session.pcTree?.entry ||
            projectRef.current.pcPath ||
            '';
          if (!pcPath) return null;
          const cached = compiledOutputCacheRef.current.get(pcPath);
          if (cached) return cached;
          if (!sessionClient) return null;
          const compiled = await sessionClient.compilePcFile(pcPath).catch(() => null);
          const payload = compiled?.payload as HtmlCssOutput | undefined;
          if (payload && Array.isArray(payload.components)) {
            compiledOutputCacheRef.current.set(pcPath, payload);
            return payload;
          }
          return null;
        },
      });
      const delegateProviders = new Map<string, ComponentPreviewProvider>();
      return {
        acquire(req, onFrame) {
          const caps = engineRegistry.get(req.targetId)?.capabilities;
          if (caps?.surfaceKind === 'dom') {
            return domProvider.acquire(req, onFrame);
          }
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
    }, [engineRegistry, sessionClient]);

    const previewProviderRef = useRef(previewProvider);
    previewProviderRef.current = previewProvider;
    const machineRef = useRef<ReturnType<typeof createMachine<DotworkState, DotworkEvent>> | null>(null);
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const surfaceRef = useRef<HTMLElement | null>(null);
    const boardElsRef = useRef(new Map<string, HTMLCanvasElement>());
    const resizeObsRef = useRef<ResizeObserver | null>(null);
    const hostWaitersRef = useRef(new Set<(host: StageHost) => void>());
    const onDirtyRef = useRef(onDirty);
    onDirtyRef.current = onDirty;
    const onExportRef = useRef(onExportDotwork);
    onExportRef.current = onExportDotwork;
    const onExportProgressRef = useRef(onExportProgress);
    onExportProgressRef.current = onExportProgress;
    const onPresenceChangeRef = useRef(onPresenceChange);
    onPresenceChangeRef.current = onPresenceChange;
    const onSelectTriggerRef = useRef(onSelectTrigger);
    onSelectTriggerRef.current = onSelectTrigger;
    const onTriggersChangeRef = useRef(onTriggersChange);
    onTriggersChangeRef.current = onTriggersChange;
    const onSessionMutatedRef = useRef(onSessionMutated);
    onSessionMutatedRef.current = onSessionMutated;
    const initialRightTabRef = useRef(initialRightTab);
    initialRightTabRef.current = initialRightTab;
    const onRightTabChangeRef = useRef(onRightTabChange);
    onRightTabChangeRef.current = onRightTabChange;
    const onSelectionContextRef = useRef(onSelectionContext);
    onSelectionContextRef.current = onSelectionContext;
    const onFollowChangeRef = useRef(onFollowChange);
    onFollowChangeRef.current = onFollowChange;
    const lastMutatedRevRef = useRef<number>(0);
    const notifySessionMutated = useCallback(
      (snap: StudioSessionSnapshot, reason: 'resynthesized' | 'restored' | 'turn') => {
        if (snap.rev > 0 && snap.rev === lastMutatedRevRef.current) return;
        lastMutatedRevRef.current = snap.rev;
        onSessionMutatedRef.current?.(snap, reason);
      },
      [],
    );
    const syncSnapshotRef = useRef<((snap: StudioSessionSnapshot) => void) | null>(null);
    const channelClientRef = useRef<WorkspaceChannelClient | null>(null);
    const attentionHandleRef = useRef<StudioAttentionHandle | null>(null);
    const machineDispatchRef = useRef<((ev: DotworkEvent) => void) | null>(null);
    const projectRef = useRef(project);
    projectRef.current = project;

    // Session-routed Brushwork placement: recompile the routed `.pc` into the canonical Book so the
    // stage, inspector, and later edits never build on a stale (or preview-only) Book.
    const reloadRoutedBookGenRef = useRef(0);
    const reloadRoutedBook = useCallback(async () => {
      const m = machineRef.current;
      const route = m?.getState().stage.holdTransformRoute;
      if (!sessionClient || !m || !route) return;
      const gen = ++reloadRoutedBookGenRef.current;
      const compiled = await sessionClient.compilePcFile(route.path).catch(() => null);
      const book = compiled?.payload as BookDocument | null | undefined;
      const st = m.getState();
      const current = st.stage.holdTransformRoute;
      if (
        gen !== reloadRoutedBookGenRef.current ||
        machineRef.current !== m ||
        current?.projectId !== route.projectId ||
        current.path !== route.path ||
        !book ||
        !Array.isArray(book.scenes)
      ) {
        return;
      }
      m.dispatch({
        type: 'catalog/bookLoaded',
        projectId: route.projectId,
        branchId: selectActiveBranch(st).id,
        book,
        sceneIndex: Math.max(0, Math.min(st.stage.sceneIndex, book.scenes.length - 1)),
      });
    }, [sessionClient]);
    const reloadRoutedBookRef = useRef(reloadRoutedBook);
    reloadRoutedBookRef.current = reloadRoutedBook;

    const holdTransformCommitter = useMemo(
      () =>
        sessionClient
          ? createHoldTransformCommitter({
              send: (params) => sessionClient.transformBrushworkEntity(params),
              onCommitted: async (commit, snap) => {
                syncSnapshotRef.current?.(snap);
                await reloadRoutedBookRef.current();
                machineRef.current?.dispatch({
                  type: 'stage/holdTransformSettled',
                  key: commit.key,
                  seq: commit.seq,
                });
              },
              onFailed: (commit, err) => {
                // Drop the preview so the canvas visibly reverts to the canonical placement.
                machineRef.current?.dispatch({
                  type: 'stage/holdTransformSettled',
                  key: commit.key,
                  seq: commit.seq,
                });
                machineRef.current?.dispatch({
                  type: 'store/noticeShown',
                  kind: 'error',
                  text: `Could not save ${commit.params.holdId} placement: ${
                    err instanceof Error ? err.message : String(err)
                  }`,
                });
              },
            })
          : null,
      [sessionClient],
    );
    holdTransformCommitterRef.current = holdTransformCommitter;
    const createdMachinesRef = useRef<
      Set<ReturnType<typeof createMachine<DotworkState, DotworkEvent, EmbeddedEngineDeps>>>
    >(new Set());
    const disposedMachineRef = useRef<ReturnType<
      typeof createMachine<DotworkState, DotworkEvent, EmbeddedEngineDeps>
    > | null>(null);

    const machine = useMemo(() => {
      // NOTE: Do NOT dispose previous machines inside `useMemo`! In React StrictMode,
      // `useMemo` double-invokes and keeps the FIRST return value while discarding the second.
      // Instead, register every created machine and dispose non-committed throwaways inside
      // `useEffect` below once React commits the active `machine`.
      hostWaitersRef.current.clear();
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
          renderBoardsByProject: initialSnapshot
            ? { [project.id]: initialSnapshot }
            : {},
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
          hostBridgeEngine,
        ],
        initialState: seedState,
        deps: {
          sessionClient,
          windowId,
          windowBound,
          onChannelClientChanged: (client) => {
            channelClientRef.current = client;
          },
          onPresenceChange: (peers) => {
            onPresenceChangeRef.current?.(peers);
          },
          onRoomEntryUpdated: (message) => {
            const pid = projectRef.current?.id ?? '';
            if (pid) {
              machineDispatchRef.current?.({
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
              .then((snap) => syncSnapshotRef.current?.(snap))
              .catch(() => {});
          },
          getProjectId: () => projectRef.current.id,
          getSessionId: () => sessionIdRef.current,
          getFallbackPcPath: () => projectRef.current.pcPath ?? null,
          enableSelfHostHmr,
          buildFocusContext: (state, opts) =>
            buildStudioFocus(state, recentEditsRef.current, {
              activePcPath: state.session.activePcPath ?? projectRef.current.pcPath ?? null,
              cursor: localCursorRef.current,
              includeLiveUi: opts?.includeLiveUi ?? false,
            }),
          capturePresencePng: (state) => {
            const activeId = state.stage.activeCanvasId;
            const candidate =
              (activeId ? boardElsRef.current.get(activeId) : null) ??
              boardElsRef.current.values().next().value ??
              canvasRef.current;
            if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
            return captureCanvasPngAsync(candidate);
          },
          registerPresenceSync: (fn) => {
            schedulePresenceSyncRef.current = fn;
          },
          onFollowSwitchPcPage: (path, targetNodeId) => {
            handleSelectPcPageRef.current?.(path, targetNodeId, undefined, { preserveFollow: true });
          },
          onSelectionContext: (ctx) => onSelectionContextRef.current?.(ctx),
          onRightTabChange: (tab) => onRightTabChangeRef.current?.(tab),
          onDirty: () => onDirtyRef.current?.(),
          onTriggersChange: (triggers) => onTriggersChangeRef.current?.(triggers),
          onSelectTrigger: (triggerId) => onSelectTriggerRef.current?.(triggerId),
          recordRecentEdit,
          loadBook: async (proj) => {
            let book: BookDocument | null = null;
            if (bookLoader) {
              book = await bookLoader(proj);
            } else {
              const pcPath =
                proj.pcPath ??
                machineRef.current?.getState().session.activePcPath ??
                null;
              if (sessionClient && pcPath && proj.engine === 'particle') {
                try {
                  const compiled = await sessionClient.compilePcFile(pcPath);
                  const payload = compiled?.payload as BookDocument | null | undefined;
                  if (payload && typeof payload === 'object' && Array.isArray(payload.scenes)) {
                    book = payload;
                    if (Array.isArray(compiled?.diagnostics)) {
                      machineRef.current?.dispatch({
                        type: 'stage/pcDiagnosticsSynced',
                        diagnostics: compiled.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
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
              suggestedLook: proj.defaultLook ?? 'brushed',
            };
          },
          getStageHost: () => hostRef.current,
          onStageHostReady: (cb) => {
            hostWaitersRef.current.add(cb);
            return () => hostWaitersRef.current.delete(cb);
          },
          getDpr: () => (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1),
          log: { kept, limit: 500 },
          ids: () => crypto.randomUUID(),
          // Disable hardcoded web /api/studio-state and /api/playbook in embedded mode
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
            if (sessionClient) {
              try {
                const exported = await sessionClient.exportDotwork();
                await onExportRef.current?.(exported);
                return;
              } catch {
                /* fall through to direct bundleJson export */
              }
            }
            const bytes = new TextEncoder().encode(bundleJson);
            await onExportRef.current?.({ filename, skinHash: '', bytes });
          },
          sessionUndo: async () => {
            if (!sessionClient) return;
            const res = await sessionClient.undo();
            syncSnapshotRef.current?.(res.snapshot);
            void reloadRoutedBookRef.current();
            if (res.restored) {
              notifySessionMutated(res.snapshot, 'restored');
            }
          },
          sessionRedo: async () => {
            if (!sessionClient) return;
            const res = await sessionClient.redo();
            syncSnapshotRef.current?.(res.snapshot);
            void reloadRoutedBookRef.current();
            if (res.restored) {
              notifySessionMutated(res.snapshot, 'restored');
            }
          },
          sessionRestoreHistory: async (cursor) => {
            if (!sessionClient) return;
            const res = await sessionClient.restoreHistory({ cursor });
            syncSnapshotRef.current?.(res.snapshot);
            void reloadRoutedBookRef.current();
            if (res.restored) {
              notifySessionMutated(res.snapshot, 'restored');
            }
          },
          onPcControlChange: async (targetId, controlId, value, coalesceKey, seq) => {
            if (!sessionClient) return;
            const executePcControlChange = async (
              tId: string | null,
              cId: string,
              val: import('@dotwork/stage-protocol').InspectorControlValue,
              commitSeq?: number,
            ) => {
              const st = machineRef.current?.getState();
              const iface = st?.stage.pcInterface ?? null;
              const inspected = st?.stage.pcInspectedNode ?? null;
              const activeNode = inspected;
              const parentPcPath =
                st?.session.pcTree?.entry ??
                iface?.entry ??
                projectRef.current.pcPath ??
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
                  machineRef.current?.dispatch({
                    type: 'stage/liveControlCommitted',
                    key: overrideKey,
                    seq: commitSeq,
                  });
                }
                return;
              }
              const snap = await sessionClient.mutatePc(targetPcPath, ops);
              syncSnapshotRef.current?.(snap);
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
                machineRef.current?.dispatch({
                  type: 'stage/pcInterfaceSynced',
                  pcInterface: refreshedIface,
                });
              }
              if (refreshedInspected) {
                machineRef.current?.dispatch({
                  type: 'stage/pcInspectedSynced',
                  pcInspectedNode: refreshedInspected,
                });
              }
              if (typeof commitSeq === 'number') {
                const latestSeq =
                  machineRef.current?.getState().stage.liveControlOverrides[overrideKey]?.seq;
                if (latestSeq === commitSeq) {
                  hostRef.current?.authoring?.clearPreviewControl?.(cId, tId);
                }
                machineRef.current?.dispatch({
                  type: 'stage/liveControlCommitted',
                  key: overrideKey,
                  seq: commitSeq,
                });
              }
            };

            // Two-lane persistence: live preview runs synchronously at 0ms in stageEngine, while
            // AST writes are trailing-debounced during active drags (140ms) and single-flight
            // coalesced so pointer release always commits cleanly with zero slider jumps.
            const queue = pcScrubQueueRef.current;
            const pendingKey = `${targetId ?? ''}::${controlId}`;
            const drainQueue = async () => {
              if (queue.inFlight) return;
              queue.inFlight = true;
              try {
                while (queue.pending.size > 0) {
                  const batch = Array.from(queue.pending.values());
                  queue.pending.clear();
                  for (const next of batch) {
                    try {
                      await executePcControlChange(next.targetId, next.controlId, next.value, next.seq);
                    } catch {
                      // Isolate single control write failures so remaining queued controls still flush
                    }
                  }
                }
              } finally {
                queue.inFlight = false;
              }
            };
            queue.flush = () => {
              if (queue.pending.size > 0 && !queue.inFlight) {
                void drainQueue();
              }
            };

            if (coalesceKey && draggingControlsRef.current.has(controlId)) {
              const activeEdit = editSessionRef.current.active;
              const docGen = machineRef.current?.getState()?.session.pcTree?.revision ?? 0;
              if (activeEdit) {
                const prevRes = transitionEditSessionCore(editSessionRef.current, {
                  type: 'preview',
                  editId: activeEdit.editId,
                  docGeneration: docGen,
                  values: { [controlId]: value },
                });
                editSessionRef.current = prevRes.state;
              }
              queue.pending.set(pendingKey, { targetId, controlId, value, seq });
              // T4 60fps fast-lane: when the live surface already handles ephemeral CSS-var
              // previewing synchronously (`previewControl`), defer AST commits completely until
              // `pointerup` (`handleControlDragStateChange(controlId, false)`) for zero mid-drag
              // AST round-trips and a single atomic undoable commit on release!
              const liveTarget = machineRef.current?.getState()?.stage.pcInterface?.target;
              const hasLiveCssScrub =
                Boolean(hostRef.current?.authoring?.previewControl) &&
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
            const st = machineRef.current?.getState();
            const iface = st?.stage.pcInterface ?? null;
            const inspected = st?.stage.pcInspectedNode ?? null;
            const activeNode = inspected;
            const parentPcPath =
              st?.session.pcTree?.entry ??
              iface?.entry ??
              projectRef.current.pcPath ??
              'brushwork.pc';
            const scopeStack = st?.selection.scopeStack ?? [];
            const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
            // Resetting an "Overridden at call site" prop while drilled in clears the outer mount's call-site arg!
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
              isEngineStyleControl && activeScope?.sourceFile
                ? activeScope.sourceFile
                : parentPcPath;
            const snap = await sessionClient.mutatePc(targetPcPath, ops);
            syncSnapshotRef.current?.(snap);
            const refreshed = await sessionClient.getPcInterface(parentPcPath);
            if (refreshed) {
              machineRef.current?.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: refreshed });
            }
          },
          onPcComponentInsert: async (componentName) => {
            if (!sessionClient) return;
            const st = machineRef.current?.getState();
            const iface = st?.stage.pcInterface ?? null;
            const pcPath = iface?.entry ?? projectRef.current.pcPath ?? 'brushwork.pc';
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
            const snap = await sessionClient.mutatePc(pcPath, ops, 'designer', `Insert ${componentName}`);
            syncSnapshotRef.current?.(snap);
            const refreshed = await sessionClient.getPcInterface(pcPath);
            if (refreshed) {
              machineRef.current?.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: refreshed });
            }
          },
          onPcLayerMutate: (ops, label) => {
            if (machineRef.current !== createdMachine) return;
            handlePcLayerMutateRef.current?.(ops, label);
          },
          onHoldTransform: ({ key, entry, controlId, coalesceKey, gesturePhase }) => {
            const committer = holdTransformCommitterRef.current;
            if (!committer || machineRef.current !== createdMachine) return;
            if (!entry) {
              committer.cancel(key);
              return;
            }
            const st = createdMachine.getState();
            const route = st.stage.holdTransformRoute;
            // Path and Book scene name are captured now, so later scene switches never retarget it.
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
            // Canvas gestures commit on `end`; inspector scrubs commit on slider release (flush).
            const final = gesturePhase
              ? gesturePhase === 'end'
              : !(coalesceKey && draggingControlsRef.current.has(controlId));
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
            await sessionClient.resolveRoomThread(
              req.threadId,
              req.resolved ? 'resolved' : 'open',
            );
          },
          onRoomCancelThread: async (threadId) => {
            if (channelClientRef.current) {
              try {
                await channelClientRef.current.requestCancel(threadId);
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
            if (txGroupId && channelClientRef.current) {
              try {
                await channelClientRef.current.revertGroup(txGroupId);
                const snap = await sessionClient.getSnapshot();
                syncSnapshotRef.current?.(snap);
                return;
              } catch {
                /* fall back to direct tx.revert */
              }
            }
            const snap = await sessionClient.revertTx(txId);
            syncSnapshotRef.current?.(snap);
          },
          onRoomTyping: async ({ threadId, typing }) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.typing(threadId || 'main', typing ? 3500 : 0);
          },
          onRoomAnswerPrompt: async (req) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.answerPrompt({ ...req, appendReply: true });
          },
          onRoomSelectGallery: async ({ entryId, galleryId, itemId }) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.selectGallery(entryId, galleryId, itemId);
          },
          onRoomReact: async ({ entryId, emoji }) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.react(entryId, emoji);
          },
          onRoomMarkRead: async ({ threadId, lastEntryId }) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.markRead(threadId, lastEntryId);
          },
          onThreadUploadFile: async ({ threadId, file }) => {
            const ch = channelClientRef.current;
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
            channelClientRef.current?.publishVolatile({ liveStroke });
          },
          onDoodleStrokeCommit: async (req) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.doodleUpsertStroke(req);
          },
          onDoodleEraseStroke: async (strokeId) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.doodleEraseStroke(strokeId);
          },
          onDoodleClear: async (document) => {
            if (!channelClientRef.current) return;
            await channelClientRef.current.doodleClear(document);
          },
          // Inject session-backed Rust dotwork-server LLM Designer
          supportsFrameCapture: () =>
            Boolean(activeEngineId && engineRegistry.get(activeEngineId)?.capabilities?.supportsFrameCapture),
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
            machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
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
            machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
            syncSnapshotRef.current?.(res.snapshot);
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
            machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
          },
          sessionCancelWorker: async (runId, workerId) => {
            if (!sessionClient) return;
            await sessionClient.cancelShotgun(runId, workerId);
          },
        },
      });
      createdMachinesRef.current.add(createdMachine);
      return createdMachine;
    }, [project.id, project.renderModuleId, sessionClient, bookLoader, initialSnapshot, shell.machineBump]);

    machineRef.current = machine;

    // Sync server session history & immutable sources into Studio machine.
    const syncSnapshotIntoMachine = useCallback(
      (snap: StudioSessionSnapshot) => {
        machine.dispatch(buildStageSessionSyncEvent(snap, sessionClient?.endpoint ?? ''));
      },
      [machine, sessionClient],
    );
    syncSnapshotRef.current = syncSnapshotIntoMachine;

    // Boot machine on mount (opens the single active project directly — never Home)
    // and dispose all engines/hosts cleanly on unmount (with StrictMode remount recovery).
    useEffect(() => {
      // Dispose any React StrictMode throwaway machines that were never committed.
      for (const candidate of Array.from(createdMachinesRef.current)) {
        if (candidate !== machine) {
          createdMachinesRef.current.delete(candidate);
          try {
            candidate.dispose();
          } catch {
            /* ignore throwaway dispose errors */
          }
        }
      }
      if (disposedMachineRef.current === machine) {
        disposedMachineRef.current = null;
        dispatchShell({ type: 'bumpMachine' });
        return;
      }
      const current = projectRef.current;
      machine.dispatch({
        type: 'ui/appOpened',
        projectId: current.id,
        projects: [current],
      });
      if (initialRightTabRef.current) {
        machine.dispatch({ type: 'ui/rightTabSelected', tab: initialRightTabRef.current });
      }
      return () => {
        disposedMachineRef.current = machine;
        machine.dispose();
        previewProviderRef.current.dispose();
        resizeObsRef.current?.disconnect();
        hostRef.current?.dispose();
        hostRef.current = null;
        surfaceRef.current = null;
        canvasRef.current = null;
      };
    }, [machine]);

    // Forward external host prop changes (`project.pcPath`, `initialRightTab`, `hideChat`,
    // `layout`, `activeTrigger`) into the Studio machine without tearing down the active stage.
    useEffect(() => {
      const s = machine.getState();
      if (project.pcPath && project.pcPath !== s.session.activePcPath) {
        machine.dispatch({ type: 'session/activePcPathChanged', path: project.pcPath });
      }
      const targetTab =
        hideChat && initialRightTab === 'chat' ? 'design' : initialRightTab;
      if (targetTab && s.workspace.rightPanelTab !== targetTab) {
        machine.dispatch({ type: 'ui/rightTabSelected', tab: targetTab });
      } else if (hideChat && s.workspace.rightPanelTab === 'chat') {
        machine.dispatch({ type: 'ui/rightTabSelected', tab: 'design' });
      }
      const wantLeft = layout === 'full';
      const wantRight = layout !== 'canvas';
      if (s.workspace.leftPanelOpen !== wantLeft) {
        machine.dispatch({ type: 'ui/panelToggled', side: 'left' });
      }
      if (s.workspace.rightPanelOpen !== wantRight) {
        machine.dispatch({ type: 'ui/panelToggled', side: 'right' });
      }
      if (activeTrigger) {
        if (
          s.stage.canvases.some((c) => c.id === activeTrigger) &&
          s.stage.activeCanvasId !== activeTrigger
        ) {
          machine.dispatch({ type: 'ui/canvasSelected', canvasId: activeTrigger });
        } else if (s.stage.playtest?.cues.some((c) => c.id === activeTrigger)) {
          machine.dispatch({ type: 'ui/cueFired', cueId: activeTrigger });
        }
      }
    }, [project.pcPath, initialRightTab, hideChat, layout, activeTrigger, machine]);

    machineDispatchRef.current = machine.dispatch;

    const requestEngineAiFix = useCallback(
      (err: import('@dotwork/stage-protocol').EngineAiFixError) => {
        const curState = machine.getState();
        const activeProj = selectActiveProject(curState) ?? projectRef.current;
        const loc = err.file ? ` at ${err.file}${err.line ? `:${err.line}` : ''}` : '';
        machine.dispatch({ type: 'ui/rightTabSelected', tab: 'chat' });
        machine.dispatch({
          type: 'ui/messageSubmitted',
          projectId: activeProj.id,
          entityId: null,
          pinId: null,
          text: `Fix custom engine error in ${err.moduleName}${loc} (${err.phase}): ${err.message}`,
          isRule: false,
          attachments: [],
        });
      },
      [machine],
    );

    const syncingScopeRectKeyRef = useRef<string | null>(null);
    const historyReel = useHistoryReel({
      sessionClient: sessionClient ?? null,
      getHost: () => hostRef.current,
      getActiveCanvasPath: () => {
        const st = machine.getState();
        return st.session.activePcPath ?? selectActiveProject(st)?.pcPath ?? projectRef.current.pcPath ?? null;
      },
      onSnapshotApplied: (snap) => syncSnapshotRef.current?.(snap),
      onNotice: (kind, text) => machine.dispatch({ type: 'store/noticeShown', kind, text }),
      onElementScopeActivated: (target) => {
        // 1:1 Selection <-> History Invariant: if History resolved a deep-selected shadow child
        // (e.g. Cmd-clicked `instId/leafId` or `instId.leafId`) or bare text leaf to its owning
        // spliceable AST instance/element, snap Stage selection to `target.rectKey` so the blue
        // selection box and isolated History scope can never disagree.
        if (target.rectKey && machine.getState().selection.entityId !== target.rectKey) {
          syncingScopeRectKeyRef.current = target.rectKey;
          try {
            machine.dispatch({
              type: 'ui/entitySelected',
              entityId: target.rectKey,
              mode: 'replace',
            });
          } finally {
            syncingScopeRectKeyRef.current = null;
          }
        }
      },
    });
    const historyReelRef = useRef(historyReel);
    historyReelRef.current = historyReel;

    // While in History Mode, clicking any element on canvas immediately isolates that element's
    // timeline (and clicking empty backdrop exits element isolation back to full-screen History Mode).
    // Tracking `prevSelectedId` ensures clicking `×` on the scope chip never gets overridden.
    useEffect(() => {
      let prevSelectedId = machine.getState().selection.entityId;
      return machine.subscribe(() => {
        const st = machine.getState();
        const selectedId = st.selection.entityId;
        if (selectedId === prevSelectedId) return;
        prevSelectedId = selectedId;
        if (syncingScopeRectKeyRef.current && selectedId === syncingScopeRectKeyRef.current) {
          return;
        }

        const reel = historyReelRef.current;
        if (!reel.state.active || st.canvas.placingComment) return;
        const scope = reel.state.elementScope;
        if (!selectedId) {
          if (scope) {
            void reel.actions.clearElementTimeMachine();
          }
          return;
        }
        const target = resolveHistoryElementTarget(
          st.session.pcTree,
          selectedId,
          st.session.activePcPath ?? reel.state.canvasPath,
          st.stage.sceneIndex,
        );
        if (!target) return;
        if (
          scope &&
          scope.elementId === target.elementId &&
          scope.rectKey === target.rectKey &&
          scope.file === target.file
        ) {
          return;
        }
        void reel.actions.enterElementTimeMachine(target);
      });
    }, [machine]);

    // Attach studio live-socket capture, HMR, and staging sync onto the channel owned by `channelEngine`.
    useEffect(() => {
      if (!sessionClient) return;
      const wsCleanup = attachStudioSessionWs({
        sessionClient,
        getState: () => machine.getState(),
        dispatch: (ev) => machine.dispatch(ev),
        getProject: () => projectRef.current,
        getHost: () => hostRef.current,
        setHost: (nextHost) => {
          hostRef.current = nextHost;
          dispatchShell({ type: 'setActiveHost', host: nextHost });
          for (const cb of [...hostWaitersRef.current]) cb(nextHost);
        },
        getSurfaceElement: () => surfaceRef.current,
        findActiveCanvas: () => {
          const activeId = machine.getState().stage.activeCanvasId;
          return (
            (activeId ? boardElsRef.current.get(activeId) : null) ??
            boardElsRef.current.values().next().value ??
            canvasRef.current ??
            null
          );
        },
        engineRegistry,
        signalBus,
        compiledOutputCache: compiledOutputCacheRef.current,
        isDragLocked: () => dragLockedRef.current,
        pushBufferedCommand: (cmd) => {
          bufferedHostCommandsRef.current.push(cmd);
        },
        getLiveCssOverlay: () => liveCssOverlayRef.current,
        getDraggingControls: () => draggingControlsRef.current,
        getHeldAiParams: () => heldAiParamsRef.current,
        getPendingEngineSnapshotMap: () => pendingEngineSnapshotRef.current,
        getPreviewBaseline: () => previewBaselineRef.current,
        setPreviewBaseline: (snap) => {
          previewBaselineRef.current = snap;
        },
        syncSnapshotIntoMachine,
        notifySessionMutated,
        onExportProgress: (prog) => onExportProgressRef.current?.(prog),
        onPresenceChange: (others) => onPresenceChangeRef.current?.(others),
        onRequestAiFix: requestEngineAiFix,
        selectPcPage: (path, focusTargetId, selectNodeId, opts) => {
          handleSelectPcPageRef.current?.(path, focusTargetId, selectNodeId, opts);
        },
        isHistoryModeActive: () => historyReelRef.current.isActiveRef.current,
        onLiveUpdateDuringHistoryMode: () => {
          historyReelRef.current.actions.notifyLiveUpdated();
        },
        onTakesUpdated: (takes, refs) => {
          historyReelRef.current.actions.syncActiveTakes(takes, refs);
        },
      });

      return () => {
        wsCleanup();
      };
    }, [
      machine,
      sessionClient,
      engineRegistry,
      signalBus,
      syncSnapshotIntoMachine,
      notifySessionMutated,
      requestEngineAiFix,
    ]);

    const flushBufferedHostCommands = useCallback(() => {
      if (bufferedHostCommandsRef.current.length === 0) return;
      const queued = bufferedHostCommandsRef.current.splice(0);
      const host = hostRef.current;
      if (!host) return;
      for (const cmd of queued) host.send(cmd);
    }, []);

    const handleDragActiveChange = useCallback(
      (dragging: boolean) => {
        dragLockedRef.current = dragging;
        hostRef.current?.authoring?.setDragInflation?.(dragging);
        if (!dragging) {
          flushBufferedHostCommands();
        }
      },
      [flushBufferedHostCommands],
    );

    const handleComponentDragStart = useCallback((source: DropSource) => {
      dispatchShell({ type: 'setActiveDragSource', source });
      dragLockedRef.current = true;
      hostRef.current?.authoring?.setDragInflation?.(true);
    }, []);

    const handleComponentDragEnd = useCallback(() => {
      dispatchShell({ type: 'setActiveDragSource', source: null });
      dragLockedRef.current = false;
      hostRef.current?.authoring?.setDragInflation?.(false);
      flushBufferedHostCommands();
    }, [flushBufferedHostCommands]);

    const pcActions = useMemo(
      () =>
        createPcActions({
          sessionClient,
          getState: () => machine.getState(),
          dispatch: (ev) => machine.dispatch(ev),
          getProject: () => projectRef.current,
          getHost: () => hostRef.current,
          getActiveEngineId: () => activeEngineId,
          getEnginePlugin: (targetId) => engineRegistry.get(targetId),
          onSelectEngine,
          syncSnapshot: (snap) => syncSnapshotRef.current?.(snap),
          recordRecentEdit,
          clearDragAndFlush: () => {
            dragLockedRef.current = false;
            hostRef.current?.authoring?.setDragInflation?.(false);
            dispatchShell({ type: 'setActiveDragSource', source: null });
            flushBufferedHostCommands();
          },
        }),
      [
        sessionClient,
        machine,
        activeEngineId,
        onSelectEngine,
        recordRecentEdit,
        flushBufferedHostCommands,
      ],
    );
    const {
      handleDropTargetCommit,
      handlePcLayerMutate,
      handleOverridePcSlot,
      createComponentFromSelection,
      centerSelectedInCanvas,
      handlePcRefactor,
      deleteSelectedPcNode,
      duplicateSelectedPcNode,
      handleSelectPcPage,
      handleCreatePcPage,
      handleSaveColorToken,
    } = pcActions;
    handleSelectPcPageRef.current = handleSelectPcPage;
    handlePcLayerMutateRef.current = handlePcLayerMutate;

    // Bind context-aware Studio keymap (zoom, undo/redo, hold-to-isolate, comment tool, panels, shortcuts)
    useEffect(() => {
      return bindStudioKeymap(commandRegistry, () => ({
        state: machine.getState(),
        dispatch: (ev) => {
          if (ev.type === 'ui/escapePressed') {
            const hr = historyReelRef.current;
            const decision = decideEscapeCore(
              buildEscapeContext(machine.getState(), {
                shortcutsOpen: shortcutsOpenRef.current,
                historyActive: hr.isActiveRef.current,
                historyPrepared: Boolean(hr.state.prepared || hr.state.preparing),
              }),
            );
            if (decision.kind === 'closeShortcutsModal') {
              dispatchShell({ type: 'setShortcutsOpen', open: false });
              return;
            }
            if (decision.kind === 'dismissHistoryPrepared') {
              hr.actions.dismissPrepared();
              return;
            }
            if (decision.kind === 'exitHistoryMode') {
              void hr.actions.exitHistoryMode();
              return;
            }
          }
          machine.dispatch(ev);
        },
        toggleShortcuts: () => dispatchShell({ type: 'toggleShortcuts' }),
        createComponentFromSelection,
        focusFilesSearch: () => dispatchShell({ type: 'bumpFocusFilesSearch' }),
        focusDirectPrompt: () => dispatchShell({ type: 'bumpDirectPromptFocus' }),
        centerSelectedInCanvas,
        deleteSelectedPcNode,
        duplicateSelectedPcNode,
      }));
    }, [
      commandRegistry,
      machine,
      createComponentFromSelection,
      centerSelectedInCanvas,
      deleteSelectedPcNode,
      duplicateSelectedPcNode,
    ]);

    useImperativeHandle(
      ref,
      () => ({
        capturePreviewPng(): string | null {
          const activeId = machine.getState().stage.activeCanvasId;
          const candidate =
            (activeId ? boardElsRef.current.get(activeId) : null) ??
            boardElsRef.current.values().next().value ??
            canvasRef.current;
          if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
          try {
            return candidate.toDataURL('image/png');
          } catch {
            return null;
          }
        },
        async exportDotwork(): Promise<ExportDotworkResult | null> {
          if (sessionClient) {
            return sessionClient.exportDotwork();
          }
          return null;
        },
        executeCommand(commandId: string): boolean {
          return commandRegistry.execute(commandId, {
            state: machine.getState(),
            dispatch: (ev) => {
              if (ev.type === 'ui/escapePressed') {
                const hr = historyReelRef.current;
                const decision = decideEscapeCore(
                  buildEscapeContext(machine.getState(), {
                    shortcutsOpen: shortcutsOpenRef.current,
                    historyActive: hr.isActiveRef.current,
                    historyPrepared: Boolean(hr.state.prepared || hr.state.preparing),
                  }),
                );
                if (decision.kind === 'closeShortcutsModal') {
                  dispatchShell({ type: 'setShortcutsOpen', open: false });
                  return;
                }
                if (decision.kind === 'dismissHistoryPrepared') {
                  hr.actions.dismissPrepared();
                  return;
                }
                if (decision.kind === 'exitHistoryMode') {
                  void hr.actions.exitHistoryMode();
                  return;
                }
              }
              machine.dispatch(ev);
            },
            toggleShortcuts: () => dispatchShell({ type: 'toggleShortcuts' }),
            createComponentFromSelection,
            focusFilesSearch: () => dispatchShell({ type: 'bumpFocusFilesSearch' }),
            focusDirectPrompt: () => dispatchShell({ type: 'bumpDirectPromptFocus' }),
            centerSelectedInCanvas,
            deleteSelectedPcNode,
            duplicateSelectedPcNode,
          });
        },
        listCommands(): CommandListEntry[] {
          return commandRegistry.list(machine.getState(), isMacPlatform);
        },
        followPrincipal(principalId: string | null): void {
          const wanted = principalId?.trim() || null;
          if (!wanted) {
            machine.dispatch({ type: 'session/followPeerToggled', peerId: null });
            return;
          }
          const st = machine.getState();
          const isLocalAlias = (id: string | undefined) =>
            id === 'local' || id === 'p:local-owner';
          const hit = st.session.collaborators.find((c) => {
            const cPid = (c as { principalId?: string }).principalId;
            return (
              c.id === wanted ||
              cPid === wanted ||
              (isLocalAlias(wanted) && (isLocalAlias(cPid) || isLocalAlias(c.id)))
            );
          });
          if (hit) {
            machine.dispatch({
              type: 'session/followModeUpdated',
              mode: { kind: 'peer', peerId: hit.id, paused: false },
            });
          }
        },
      }),
      [
        centerSelectedInCanvas,
        commandRegistry,
        createComponentFromSelection,
        deleteSelectedPcNode,
        duplicateSelectedPcNode,
        isMacPlatform,
        machine,
        sessionClient,
      ],
    );

    const onCanvasMount = useCallback(
      (canvas: HTMLCanvasElement | null) => {
        if (canvas === canvasRef.current) return;
        resizeObsRef.current?.disconnect();
        resizeObsRef.current = null;
        if (hostRef.current) {
          hostRef.current.dispose();
          hostRef.current = null;
          dispatchShell({ type: 'setActiveHost', host: null });
        }
        canvasRef.current = canvas;
        if (!canvas) return;

        const state = machine.getState();
        const activeProject = selectActiveProject(state) ?? projectRef.current;
        const targetId = activeProject.targetId ?? null;
        const registeredPlugin = targetId ? engineRegistry.get(targetId) : undefined;
        if (activeProject.engine === 'render-module' && activeProject.renderModuleId) {
          hostRef.current = createSkinStageHost({
            moduleId: activeProject.renderModuleId,
            initialSnapshot: state.stage.renderBoardsByProject[activeProject.id] ?? null,
          });
          hostRef.current.authoring?.attachCanvasElement?.('main', canvas);
        } else if (
          targetId &&
          registeredPlugin &&
          registeredPlugin !== skinEnginePlugin &&
          registeredPlugin !== brushworkEnginePlugin
        ) {
          const created = engineRegistry.createHost(targetId, {
            signals: signalBus,
            onRequestAiFix: requestEngineAiFix,
          });
          if (created) {
            hostRef.current = created;
            if (created.authoring?.attachCanvasElement) {
              created.authoring.attachCanvasElement('main', canvas);
            } else {
              created.authoring?.attachSurfaceElement?.('main', canvas);
            }
            if (pendingEngineSnapshotRef.current.has(targetId)) {
              const savedSnap = pendingEngineSnapshotRef.current.get(targetId);
              pendingEngineSnapshotRef.current.delete(targetId);
              restoreEngineSnapshot(created, savedSnap);
            }
            const initialPcPath = state.session.activePcPath ?? activeProject.pcPath;
            if (sessionClient && initialPcPath) {
              void sessionClient
                .compilePcFile(initialPcPath)
                .then((compiled) => {
                  if (compiled && hostRef.current === created) {
                    created.send({ kind: 'applyPayload', payload: compiled.payload });
                    if (Array.isArray(compiled.diagnostics)) {
                      machine.dispatch({
                        type: 'stage/pcDiagnosticsSynced',
                        diagnostics: compiled.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
                      });
                    }
                  }
                })
                .catch(() => {});
            }
          } else {
            hostRef.current = createMainStageHost(canvas);
          }
        } else {
          const created = createMainStageHost(canvas);
          hostRef.current = created;
          const initialPcPath =
            state.session.activePcPath ??
            activeProject.pcPath ??
            null;
          if (sessionClient && initialPcPath) {
            void sessionClient
              .compilePcFile(initialPcPath)
              .then((compiled) => {
                if (!compiled || hostRef.current !== created) return;
                const payload = compiled.payload as BookDocument | null | undefined;
                if (payload && typeof payload === 'object' && Array.isArray(payload.scenes)) {
                  const branch = selectActiveBranch(machine.getState());
                  const payloadLook = (payload as unknown as { look?: unknown }).look;
                  const payloadPreset =
                    typeof payloadLook === 'string' && payloadLook.trim()
                      ? payloadLook.trim()
                      : payloadLook &&
                          typeof payloadLook === 'object' &&
                          typeof (payloadLook as Record<string, unknown>).preset === 'string'
                        ? String((payloadLook as Record<string, unknown>).preset).trim()
                        : undefined;
                  machine.dispatch({
                    type: 'catalog/bookLoaded',
                    projectId: activeProject.id,
                    branchId: branch.id,
                    book: payload,
                    sceneIndex: activeProject.sceneIndex ?? 0,
                    suggestedLook: payloadPreset || activeProject.defaultLook || 'brushed',
                  });
                  // A session-compiled Brushwork Book persists placement edits into this `.pc`.
                  machine.dispatch({
                    type: 'stage/holdTransformRouteSynced',
                    route:
                      registeredPlugin === brushworkEnginePlugin
                        ? { projectId: activeProject.id, path: initialPcPath }
                        : null,
                  });
                  created.send({ kind: 'applyPayload', payload });
                }
                if (Array.isArray(compiled.diagnostics)) {
                  machine.dispatch({
                    type: 'stage/pcDiagnosticsSynced',
                    diagnostics: compiled.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
                  });
                }
              })
              .catch(() => {});
          }
        }
        dispatchShell({ type: 'setActiveHost', host: hostRef.current });

        for (const cb of [...hostWaitersRef.current]) cb(hostRef.current);

        const measureTarget = canvas.closest('.dw-stage-shell') ?? canvas;
        const viewportTarget = canvas.closest('.dw-studio-viewport') ?? measureTarget;
        const measure = () => {
          const r = measureTarget.getBoundingClientRect();
          const vp = viewportTarget.getBoundingClientRect();
          if (r.width > 0 && r.height > 0) {
            machine.dispatch({
              type: 'ui/canvasResized',
              size: { width: r.width, height: r.height },
              viewportWidth: vp.width > 0 ? vp.width : r.width,
            });
          }
        };
        resizeObsRef.current = new ResizeObserver(measure);
        resizeObsRef.current.observe(measureTarget);
        if (viewportTarget !== measureTarget) {
          resizeObsRef.current.observe(viewportTarget);
        }
        measure();
      },
      [machine, engineRegistry, signalBus, sessionClient, requestEngineAiFix],
    );

    const onSurfaceMount = useCallback(
      (el: HTMLElement | null) => {
        if (el === surfaceRef.current && (el === null || hostRef.current !== null)) return;
        resizeObsRef.current?.disconnect();
        resizeObsRef.current = null;
        if (hostRef.current) {
          hostRef.current.dispose();
          hostRef.current = null;
          dispatchShell({ type: 'setActiveHost', host: null });
        }
        surfaceRef.current = el;
        if (!el) return;

        const state = machine.getState();
        const activeProject = selectActiveProject(state) ?? projectRef.current;
        const targetId = activeProject.targetId ?? 'html';
        const created = engineRegistry.createHost(targetId, {
          signals: signalBus,
          onRequestAiFix: requestEngineAiFix,
        });
        if (!created) return;

        hostRef.current = created;
        dispatchShell({ type: 'setActiveHost', host: created });
        created.authoring?.attachSurfaceElement?.('main', el);
        if (pendingEngineSnapshotRef.current.has(targetId)) {
          const savedSnap = pendingEngineSnapshotRef.current.get(targetId);
          pendingEngineSnapshotRef.current.delete(targetId);
          restoreEngineSnapshot(created, savedSnap);
        }
        for (const cb of [...hostWaitersRef.current]) cb(created);

        // Hydrate initial compiled `.pc` payload for any plugin surface host that accepts compiled `.pc` trees
        const targetCaps = engineRegistry.get(targetId)?.capabilities;
        const initialPcPath = state.session.activePcPath ?? activeProject.pcPath;
        if (
          sessionClient &&
          initialPcPath &&
          (targetCaps?.surfaceKind === 'dom' || targetCaps?.supportsNodeRects)
        ) {
          void sessionClient
            .compilePcFile(initialPcPath)
            .then((compiled) => {
              if (compiled && hostRef.current === created) {
                if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
                  created.send({
                    kind: 'updateMountedArtifacts',
                    artifacts: compiled.mountedArtifacts,
                  });
                  machine.dispatch({
                    type: 'stage/mountedArtifactsSynced',
                    artifacts: compiled.mountedArtifacts,
                  });
                }
                machine.dispatch({ type: 'ui/canvasAutoFitRequested', target: { kind: 'all' } });
                created.send({ kind: 'applyPayload', payload: compiled.payload });
                if (Array.isArray(compiled.diagnostics)) {
                  machine.dispatch({
                    type: 'stage/pcDiagnosticsSynced',
                    diagnostics: compiled.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
                  });
                }
              }
            })
            .catch(() => {});
        }

        const measureTarget = el.closest('.dw-stage-shell') ?? el;
        const viewportTarget = el.closest('.dw-studio-viewport') ?? measureTarget;
        const measure = () => {
          const r = measureTarget.getBoundingClientRect();
          const vp = viewportTarget.getBoundingClientRect();
          if (r.width > 0 && r.height > 0) {
            machine.dispatch({
              type: 'ui/canvasResized',
              size: { width: r.width, height: r.height },
              viewportWidth: vp.width > 0 ? vp.width : r.width,
            });
          }
        };
        resizeObsRef.current = new ResizeObserver(measure);
        resizeObsRef.current.observe(measureTarget);
        if (viewportTarget !== measureTarget) {
          resizeObsRef.current.observe(viewportTarget);
        }
        measure();
      },
      [machine, engineRegistry, signalBus, sessionClient, requestEngineAiFix],
    );

    const onBoardCanvasElement = useCallback((canvasId: string, el: HTMLCanvasElement | null) => {
      if (el) boardElsRef.current.set(canvasId, el);
      else boardElsRef.current.delete(canvasId);
      hostRef.current?.authoring?.attachCanvasElement?.(canvasId, el);
    }, []);

    const handleDrop = useCallback(
      (e: React.DragEvent) => {
        e.preventDefault();
        e.stopPropagation();
        dispatchShell({ type: 'setDragging', dragging: false });
        const files = Array.from(e.dataTransfer.files);
        if (files.length === 0) return;

        const dotworkFile = files.find((f) => f.name.toLowerCase().endsWith('.dotwork'));
        if (dotworkFile) {
          if (onImportDotworkFile) {
            void onImportDotworkFile(dotworkFile);
          } else if (sessionClient) {
            void dotworkFile.arrayBuffer().then((buf) =>
              sessionClient.importDotwork(new Uint8Array(buf), dotworkFile.name, true),
            );
          }
          return;
        }

        // Route any other dropped local asset to the active engine's declarative `dropActions`.
        const host = hostRef.current;
        if (!host?.authoring?.onDropAction) return;
        const st = machine.getState();
        const activeTargetId =
          selectActiveProject(st)?.targetId ?? st.session.pcTree?.target ?? null;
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
              const isTextKind =
                kind === 'json' || kind === 'svg' || kind === 'text' || kind === 'pc';
              const text = isTextKind ? new TextDecoder().decode(bytes) : undefined;
              return host.authoring?.onDropAction?.(chosen.id, {
                id: `drop-${Date.now().toString(36)}`,
                kind,
                filename: dropped.name,
                text,
                bytes,
                mimeType: dropped.type || undefined,
              });
            })
            .catch(() => {});
          break;
        }
      },
      [engineRegistry, machine, onImportDotworkFile, sessionClient],
    );

    const handleCaptureFilmstrip = useCallback(() => {
      const host = hostRef.current;
      if (!host) return;
      const times = buildFilmstripTimes(2.4, 6);
      const reqId = `filmstrip-${Date.now()}`;
      machine.dispatch({ type: 'ui/filmstripCaptureStarted' });
      const timer = setTimeout(() => {
        unsub();
        machine.dispatch({
          type: 'session/filmstripCaptured',
          frames: machine.getState().session.filmstripFrames,
        });
      }, 6000);
      const unsub = host.subscribe((fact) => {
        if (fact.kind === 'framesCaptured' && fact.requestId === reqId) {
          clearTimeout(timer);
          unsub();
          machine.dispatch({
            type: 'session/filmstripCaptured',
            frames: fact.frames.map((url, idx) => ({
              time: times[idx] ?? idx * 0.4,
              url,
            })),
          });
        }
      });
      host.send({ kind: 'captureFrames', requestId: reqId, times });
    }, [machine]);

    const handleScrubFilmstripTime = useCallback((timeSecs: number) => {
      const host = hostRef.current;
      if (!host) return;
      host.send({ kind: 'setPlaying', playing: false });
      host.send({ kind: 'seek', timeSeconds: timeSecs });
    }, []);

    useEffect(() => {
      const ctrl = createStudioAttentionController({
        getState: () => machine.getState(),
        dispatch: (ev) => machine.dispatch(ev),
        getHost: () => hostRef.current,
        getMySessionId: () => channelClientRef.current?.currentSessionId ?? null,
        getMyPrincipalId: () => channelClientRef.current?.currentPrincipalId ?? null,
        getMyWindowId: () => windowIdRef.current,
        isMyWindowBound: () => windowBoundRef.current,
        getSessionWorkspaceId: () => sessionIdRef.current,
        getDraggingControls: () => draggingControlsRef.current,
        selectPcPage: (path, comp, nodeId, opts) => {
          handleSelectPcPageRef.current?.(path, comp, nodeId, opts);
        },
      });
      attentionHandleRef.current = ctrl;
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
      const unsub = machine.subscribe(() => {
        const st = machine.getState();
        let shouldSyncFollowCamera = false;
        if (st.session.collaborators !== prevCollab) {
          prevCollab = st.session.collaborators;
          ctrl.onCollaboratorsChanged();
          shouldSyncFollowCamera = true;
        }
        if (st.stage.rects !== prevRects) {
          prevRects = st.stage.rects;
          ctrl.onRectsCaptured();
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
        if (shouldSyncFollowCamera) {
          ctrl.syncFollowedPeerCamera();
        }
        const nextFollow = resolveFollowPrincipal(st);
        if (nextFollow !== prevFollowKey) {
          prevFollowKey = nextFollow;
          onFollowChangeRef.current?.(nextFollow);
        }
      });
      return () => {
        unsub();
        ctrl.dispose();
        if (attentionHandleRef.current === ctrl) {
          attentionHandleRef.current = null;
        }
      };
    }, [machine]);

    const attentionActions = useMemo(
      () => ({
        stepTour: (delta: number) => attentionHandleRef.current?.stepTour(delta),
        cycleInstance: (delta: number) => attentionHandleRef.current?.cycleInstance(delta),
        restoreBack: () => attentionHandleRef.current?.restoreBack(),
        dismissBeacon: () => attentionHandleRef.current?.dismissBeacon(),
        setBeaconHover: (hovering: boolean) => attentionHandleRef.current?.setBeaconHover(hovering),
        acceptNudge: () => attentionHandleRef.current?.acceptNudge(),
        dismissNudge: () => attentionHandleRef.current?.dismissNudge(),
        mutePeer: (peerId: string) => attentionHandleRef.current?.mutePeer(peerId),
        centerBeacon: () => {
          const b = machine.getState().session.activeBeacon;
          if (!b) return;
          attentionHandleRef.current?.applyStops(
            b.stops,
            { id: b.authorId, name: b.authorName, color: b.authorColor },
            { stopIndex: b.stopIndex, recordBack: false, forceCenter: true, pointerId: b.id },
          );
        },
      }),
      [machine],
    );

    const handleSendFeedback = useCallback(
      async (
        message: string,
        options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
      ) => {
        if (!sessionClient) return;
        const st = machine.getState();
        const activeProj = selectActiveProject(st);
        const focus = buildStudioFocus(st, recentEditsRef.current);
        const canvasEl = canvasRef.current ?? boardElsRef.current.values().next().value ?? null;
        const preview = canvasEl ? await captureCanvasPngAsync(canvasEl) : null;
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
      },
      [machine, sessionClient, props.sessionId],
    );

    return (
      <div
        className="dw-studio-viewport"
        onPointerEnter={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const sz = machine.getState().canvas.size;
          viewportOriginRef.current = {
            left: rect.left,
            top: rect.top,
            width: rect.width,
            height: rect.height,
            vpW: sz.width,
            vpH: sz.height,
          };
        }}
        onPointerMove={(e) => {
          if (!sessionClient) return;
          const st = machine.getState();
          // Skip cursor world-coord & presence sync work completely when no human peer is present.
          if (!st.session.collaborators.some((p) => p.kind !== 'agent')) return;
          const sz = st.canvas.size;
          let origin = viewportOriginRef.current;
          if (!origin || origin.vpW !== sz.width || origin.vpH !== sz.height) {
            const rect = e.currentTarget.getBoundingClientRect();
            origin = {
              left: rect.left,
              top: rect.top,
              width: rect.width,
              height: rect.height,
              vpW: sz.width,
              vpH: sz.height,
            };
            viewportOriginRef.current = origin;
          }
          const { x: tx, y: ty, z } = st.canvas.transform;
          const safeZ = z > 0 ? z : 1;
          const wx = Math.round((e.clientX - origin.left - tx) / safeZ);
          const wy = Math.round((e.clientY - origin.top - ty) / safeZ);
          const prev = localCursorRef.current;
          if (!prev || Math.abs(wx - prev[0]) > 4 || Math.abs(wy - prev[1]) > 4) {
            localCursorRef.current = [wx, wy];
            const now = Date.now();
            if (now - lastCursorEmitAtRef.current >= 32) {
              lastCursorEmitAtRef.current = now;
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
                    width: Math.round(origin.width),
                    height: Math.round(origin.height),
                    zoom: Number(safeZ.toFixed(3)),
                  },
                });
              } else {
                schedulePresenceSyncRef.current?.(false);
              }
            }
          }
        }}
        onPointerLeave={() => {
          viewportOriginRef.current = null;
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
        }}
        onDragOver={(e) => {
          if (Array.from(e.dataTransfer.types).includes('Files')) {
            e.preventDefault();
            dispatchShell({ type: 'setDragging', dragging: true });
          }
        }}
        onDragLeave={(e) => {
          if (e.currentTarget === e.target) dispatchShell({ type: 'setDragging', dragging: false });
        }}
        onDrop={handleDrop}
      >
        <MachineProvider machine={machine}>
          <App
            getState={() => machine.getState()}
            onCanvasMount={onCanvasMount}
            onSurfaceMount={onSurfaceMount}
            onBoardCanvasElement={onBoardCanvasElement}
            onBackHome={onBackHome}
            hideHome
            hideChat={hideChat}
            engines={engines}
            activeEngineId={activeEngineId}
            engineRegistry={engineRegistry}
            sessionClient={sessionClient}
            stageHost={shell.activeHost}
            previewProvider={previewProvider}
            activeDragSource={shell.activeDragSource}
            onComponentDragStart={handleComponentDragStart}
            onComponentDragEnd={handleComponentDragEnd}
            onDragActiveChange={handleDragActiveChange}
            onDropTargetCommit={handleDropTargetCommit}
            onSelectEngine={onSelectEngine}
            onControlDragStateChange={handleControlDragStateChange}
            onCaptureFilmstrip={handleCaptureFilmstrip}
            onScrubFilmstripTime={handleScrubFilmstripTime}
            onPcLayerMutate={sessionClient ? handlePcLayerMutate : undefined}
            onPcRefactor={sessionClient ? handlePcRefactor : undefined}
            onOverridePcSlot={sessionClient ? handleOverridePcSlot : undefined}
            focusFilesSearchNonce={shell.focusFilesSearchNonce}
            directPromptFocusNonce={shell.directPromptFocusNonce}
            onSelectPcPage={sessionClient ? handleSelectPcPage : undefined}
            onCreatePcPage={sessionClient ? handleCreatePcPage : undefined}
            onSaveColorToken={sessionClient ? handleSaveColorToken : undefined}
            onSendFeedback={sessionClient ? handleSendFeedback : undefined}
            resolveBlobUrl={(sha256) => channelClientRef.current?.blobUrl(sha256) ?? ''}
            onPreviewVariation={(id) => {
              void sessionClient?.previewVariation(id).catch(() => {});
            }}
            onKeepVariation={(id, label) => {
              recordRecentEdit({ kind: 'keep', target: label });
              void sessionClient?.applyVariation(id).catch(() => {});
            }}
            onDismissVariations={() => {
              void sessionClient?.discardVariations().catch(() => {});
            }}
            onRecordRecentEdit={recordRecentEdit}
            attention={attentionActions}
            historyReel={historyReel}
          />
          <SessionOverlays
            sessionClient={sessionClient}
            engineRegistry={engineRegistry}
            onRecordRecentEdit={recordRecentEdit}
            onPcRefactor={sessionClient ? handlePcRefactor : undefined}
            attention={attentionActions}
          />
        </MachineProvider>

        {shell.isDragging ? (
          <div className="dw-studio-drop-overlay">
            <div className="dw-studio-drop-pill">Drop .dotwork file to import into this project</div>
          </div>
        ) : null}

        <ShortcutsModal
          open={shell.shortcutsOpen}
          commands={shell.shortcutsOpen ? commandRegistry.list(machine.getState(), isMacPlatform) : []}
          onClose={() => dispatchShell({ type: 'setShortcutsOpen', open: false })}
        />
      </div>
    );
  },
);
