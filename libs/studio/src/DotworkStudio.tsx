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
  captureEngineSnapshot,
  loadCodeModule,
  loadCustomEnginePlugin,
  restoreEngineSnapshot,
} from '@dotwork/code-runtime';
import {
  ShortcutsModal,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from '@dotwork/ui';
import { formatAgentStepBadge } from './session/agentUi.ts';
import {
  buildSaveColorTokenPlan,
  resolveCanonicalColorTokenTarget,
} from './session/pcColorTokens.ts';
import {
  captureLivePcScreenMap,
  createLiveCssOverlayController,
  type LiveCssEnvelope,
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
  HTML_ENGINE_CAPABILITIES,
  htmlEnginePlugin,
  type HtmlCssOutput,
} from '@dotwork/html-host';
import { brushworkEnginePlugin, createMainStageHost } from '@dotwork/particle-host';
import {
  createSignalBus,
  RenderEngineRegistry,
  type BookDocument,
  type ComponentPreviewProvider,
  type DropSource,
  type DropTarget,
  type PersistedBoardSnapshot,
  type RenderEnginePlugin,
  type RendererCommand,
  type StageHost,
} from '@dotwork/stage-protocol';
import {
  createSkinStageHost,
  loadPlayerWasm,
  loadStarterRenderModule,
  buildDefaultRenderDocument,
  skinEnginePlugin,
  STARTER_RENDER_PROJECTS,
} from '@dotwork/render-host';
import { initialState, type DotworkState } from './app/state.ts';
import type { DotworkEvent } from './app/events.ts';
import {
  findStyleSchemaForControl,
  registerEnginePluginMeta,
} from './app/inspector.ts';
import { getStageTelemetrySnapshot } from './app/telemetryBus.ts';
import { rootReducer } from './app/reducer.ts';
import { selectActiveProject, selectInspectorSections } from './app/selectors.ts';
import type { ProjectSummary, RightPanelTab } from './domains/workspace/state.ts';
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
import { artworkEngine, type ArtworkEngineDeps, type ArtworkModule } from './domains/artwork/engine.ts';
import { App } from './containers/App.tsx';
import { SessionOverlays } from './containers/SessionOverlays.tsx';
import { DotworkSessionClient } from './session/client.ts';
import { hostBridgeEngine, type HostBridgeEngineDeps } from './session/hostBridgeEngine.ts';
import {
  selectHtmlCanvasCommand,
  selectMountedArtifactsCommand,
} from './session/pcHtmlUpdate.ts';
import {
  findRuntimeIdForPcNode,
  resolveComponentInsertPlan,
  resolvePcNodeByRuntimeId,
} from './session/pcLayerTree.ts';
import {
  buildInsertComponentOp,
  buildPcControlMutations,
  buildPcResetMutations,
  findComponentForSelection,
} from './session/pcInspector.ts';
import type {
  CapturePlan,
  CapturedFramePayload,
  DesignerPatch,
  ExportDotworkResult,
  ParticipantPresence,
  PcLayerNode,
  PcMutationOp,
  StudioExportProgress,
  StudioFocus,
  StudioRecentEdit,
  StudioSessionSnapshot,
  StudioTrigger,
  VariationProposal,
} from './session/types.ts';
import { FALLBACK_BOOK } from './domains/catalog/loader.ts';

function waitAnimationFrames(count = 2, maxWaitMs = 180): Promise<void> {
  return new Promise((resolve) => {
    let settled = false;
    let remaining = count;
    const finish = () => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve();
    };
    // Guard against backgrounded/occluded WebView rAF throttling (macOS WKWebView)
    const timer = setTimeout(finish, maxWaitMs);
    const step = () => {
      if (settled) return;
      remaining -= 1;
      if (remaining <= 0) finish();
      else requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
}

function yieldToMainThread(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function captureCanvasPngAsync(canvas: HTMLCanvasElement): Promise<string | null> {
  if (canvas.width === 0 || canvas.height === 0) return Promise.resolve(null);
  if (typeof canvas.toBlob === 'function') {
    return new Promise((resolve) => {
      try {
        canvas.toBlob((blob) => {
          if (!blob) {
            try {
              resolve(canvas.toDataURL('image/png'));
            } catch {
              resolve(null);
            }
            return;
          }
          const reader = new FileReader();
          reader.onloadend = () => {
            resolve(typeof reader.result === 'string' ? reader.result : null);
          };
          reader.onerror = () => resolve(null);
          reader.readAsDataURL(blob);
        }, 'image/png');
      } catch {
        resolve(null);
      }
    });
  }
  try {
    return Promise.resolve(canvas.toDataURL('image/png'));
  } catch {
    return Promise.resolve(null);
  }
}

function buildStudioFocus(
  s: DotworkState,
  recentEdits: StudioRecentEdit[] = [],
  extras?: { activePcPath?: string | null; cursor?: [number, number] | null },
): StudioFocus {
  const activeCanvas =
    s.stage.canvases.find((c) => c.id === s.stage.activeCanvasId) ?? s.stage.canvases[0] ?? null;
  const layers: Array<Record<string, unknown>> = [];
  let selectedLayerId: string | null = null;
  let selectedLayerName: string | null = null;
  for (const c of s.stage.canvases) {
    for (const l of c.layers ?? []) {
      if (l.selected) {
        selectedLayerId = l.id;
        selectedLayerName = l.name;
      }
      layers.push({
        canvasId: c.id,
        id: l.id,
        name: l.name,
        kind: l.kind,
        badge: l.badge ?? null,
        hidden: Boolean(l.hidden),
        selected: Boolean(l.selected),
      });
    }
  }

  const lockedParams: string[] = [];
  const controls: Array<Record<string, unknown>> = [];
  for (const sec of selectInspectorSections(s)) {
    for (const ctrl of sec.controls) {
      if ('locked' in ctrl && ctrl.locked) {
        lockedParams.push(ctrl.id);
      }
      controls.push({
        section: sec.title,
        id: ctrl.id,
        label: ctrl.label,
        kind: ctrl.kind,
        value: 'value' in ctrl ? ctrl.value : undefined,
        min: 'min' in ctrl ? ctrl.min : undefined,
        max: 'max' in ctrl ? ctrl.max : undefined,
        options: 'options' in ctrl ? ctrl.options : undefined,
        locked: 'locked' in ctrl ? Boolean(ctrl.locked) : false,
      });
    }
  }

  const activeVariant = s.stage.playtest?.variants?.find((v) => v.active);

  return {
    activeCanvasId: activeCanvas?.id ?? null,
    activeCanvasTitle: activeCanvas?.title ?? null,
    ...(extras?.activePcPath ? { activePcPath: extras.activePcPath } : {}),
    selectedLayerId,
    selectedLayerName,
    selectedEntityId: s.selection.entityId ?? null,
    focusedEntityId: s.selection.focusedEntityId ?? null,
    activeTab: s.workspace.rightPanelTab,
    activeStateLabel: activeVariant?.label ?? null,
    playback: {
      playing: s.stage.playing,
    },
    pin: s.selection.draftPin
      ? { x: s.selection.draftPin.x, y: s.selection.draftPin.y }
      : null,
    ...(extras?.cursor ? { cursor: extras.cursor } : {}),
    lockedParams,
    layers,
    controls,
    viewport: {
      x: s.canvas.transform.x,
      y: s.canvas.transform.y,
      width: s.canvas.size.width,
      height: s.canvas.size.height,
      zoom: s.canvas.transform.z,
    },
    perf: {
      fps: getStageTelemetrySnapshot().fps || s.stage.fps,
      dotCount: getStageTelemetrySnapshot().dotCount || s.stage.dotCount,
      entityCount: s.stage.entities.length,
      sceneIndex: s.stage.sceneIndex,
    },
    ...(Object.keys(s.stage.rects).length > 0 ? { rects: s.stage.rects } : {}),
    ...(s.stage.progressText && !s.stage.loading ? { runtimeErrors: [s.stage.progressText] } : {}),
    ...(s.session.gesturePath.length >= 2 ? { gesturePath: s.session.gesturePath } : {}),
    ...(recentEdits.length > 0 ? { recentEdits: recentEdits.slice(-12) } : {}),
    ...(() => {
      const liveUi = captureLivePcScreenMap();
      return liveUi.length > 0 ? { liveUi } : {};
    })(),
  };
}

interface PatchPoliteness {
  lockedParams?: ReadonlySet<string>;
  draggingControls?: ReadonlySet<string>;
  heldParams?: Map<string, unknown>;
}

function setContainsControl(set: ReadonlySet<string> | undefined, key: string): boolean {
  if (!set || set.size === 0) return false;
  if (set.has(key)) return true;
  const bare = key.includes('.') ? (key.split('.').pop() ?? key) : key;
  if (set.has(bare)) return true;
  for (const entry of set) {
    const entryBare = entry.includes('.') ? (entry.split('.').pop() ?? entry) : entry;
    if (entryBare === bare) return true;
  }
  return false;
}

function applyPatchToHost(
  host: StageHost | null,
  patch: DesignerPatch | null | undefined,
  politeness?: PatchPoliteness,
): void {
  if (!host || !patch) return;
  if (patch.setScene && host.authoring?.setControl) {
    host.authoring.setControl('render.scene', patch.setScene);
  }
  if (patch.setRoles && host.authoring?.setControl) {
    for (const [role, hex] of Object.entries(patch.setRoles)) {
      const cid = `role.${role}`;
      if (setContainsControl(politeness?.lockedParams, cid)) continue;
      host.authoring.setControl(cid, hex);
    }
  }
  if (patch.setParams && host.authoring) {
    for (const [k, v] of Object.entries(patch.setParams)) {
      if (setContainsControl(politeness?.lockedParams, k)) {
        continue;
      }
      if (setContainsControl(politeness?.draggingControls, k)) {
        politeness?.heldParams?.set(k, v);
        continue;
      }
      if ((k.includes('.') || k.includes(':')) && host.authoring.setControl) {
        host.authoring.setControl(k, v as number | string | boolean);
      } else {
        host.authoring.setParam?.(k, v);
      }
    }
  }
  if (patch.fireCue) {
    host.send({ kind: 'fireCue', cueId: patch.fireCue });
  }
}

type EmbeddedEngineDeps = CatalogEngineDeps &
  StageEngineDeps &
  StageSessionSyncDeps &
  StoreEngineDeps &
  DesignerEngineDeps &
  LogEngineDeps &
  RoomEngineDeps &
  PipelineEngineDeps &
  SessionEngineDeps &
  HostBridgeEngineDeps &
  ArtworkEngineDeps;

type StudioShellState = {
  isDragging: boolean;
  shortcutsOpen: boolean;
  activeHost: StageHost | null;
  activeDragSource: DropSource | null;
  focusFilesSearchNonce: number;
  machineBump: number;
};

type StudioShellAction =
  | { type: 'setDragging'; dragging: boolean }
  | { type: 'setShortcutsOpen'; open: boolean }
  | { type: 'toggleShortcuts' }
  | { type: 'setActiveHost'; host: StageHost | null }
  | { type: 'setActiveDragSource'; source: DropSource | null }
  | { type: 'bumpFocusFilesSearch' }
  | { type: 'bumpMachine' };

const INITIAL_STUDIO_SHELL: StudioShellState = {
  isDragging: false,
  shortcutsOpen: false,
  activeHost: null,
  activeDragSource: null,
  focusFilesSearchNonce: 0,
  machineBump: 0,
};

function studioShellReducer(state: StudioShellState, action: StudioShellAction): StudioShellState {
  switch (action.type) {
    case 'setDragging':
      return state.isDragging === action.dragging ? state : { ...state, isDragging: action.dragging };
    case 'setShortcutsOpen':
      return state.shortcutsOpen === action.open
        ? state
        : { ...state, shortcutsOpen: action.open };
    case 'toggleShortcuts':
      return { ...state, shortcutsOpen: !state.shortcutsOpen };
    case 'setActiveHost':
      return state.activeHost === action.host ? state : { ...state, activeHost: action.host };
    case 'setActiveDragSource':
      return state.activeDragSource === action.source
        ? state
        : { ...state, activeDragSource: action.source };
    case 'bumpFocusFilesSearch':
      return { ...state, focusFilesSearchNonce: state.focusFilesSearchNonce + 1 };
    case 'bumpMachine':
      return { ...state, machineBump: state.machineBump + 1 };
  }
}

/** Public project descriptor accepted by `<DotworkStudio />`. */
export type StudioProject = ProjectSummary;

/** Create a WGSL/Render-Module project descriptor for `<DotworkStudio />` without touching internal fields. */
export function createRenderProject(options: {
  id: string;
  title: string;
  renderModuleId: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  const starter = STARTER_RENDER_PROJECTS.find((s) => s.moduleId === options.renderModuleId);
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? starter?.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'render-module',
    targetId: skinEnginePlugin.targetId,
    surfaceKind: skinEnginePlugin.capabilities.surfaceKind ?? 'canvas',
    renderModuleId: options.renderModuleId,
    engineBadge: options.badge ?? starter?.badge ?? skinEnginePlugin.capabilities.categoryLabel ?? 'Skin',
    pipeline: { canvas: true },
  };
}

/** Create a Brushwork/particle project descriptor for `<DotworkStudio />` without touching internal fields. */
export function createBrushworkProject(options: {
  id: string;
  title: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'particle',
    targetId: brushworkEnginePlugin.targetId,
    surfaceKind: brushworkEnginePlugin.capabilities.surfaceKind ?? 'canvas',
    engineBadge: options.badge ?? brushworkEnginePlugin.capabilities.categoryLabel ?? 'Brushwork',
    pipeline: { canvas: true },
  };
}

/** Create a Paperclip `target html` project descriptor for `<DotworkStudio />` with live Shadow DOM patching. */
export function createHtmlProject(options: {
  id: string;
  title: string;
  pcPath?: string;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: 'html',
    targetId: HTML_ENGINE_CAPABILITIES.targetId,
    surfaceKind: HTML_ENGINE_CAPABILITIES.surfaceKind ?? 'dom',
    pcPath: options.pcPath ?? HTML_ENGINE_CAPABILITIES.defaultEntryFile ?? 'card.pc',
    engineBadge: options.badge ?? HTML_ENGINE_CAPABILITIES.categoryLabel ?? 'HTML',
    pipeline: { canvas: true },
  };
}

/** Create an engine-agnostic project descriptor from any registered target's declarative capabilities. */
export function createTargetProject(options: {
  id: string;
  title: string;
  targetId: string;
  surfaceKind?: import('@dotwork/stage-protocol').EngineSurfaceKind;
  pcPath?: string;
  renderModuleId?: string | null;
  collectionTitle?: string;
  badge?: string;
}): StudioProject {
  const surfaceKind = options.surfaceKind ?? 'dom';
  return {
    id: options.id,
    title: options.title,
    collectionTitle: options.collectionTitle ?? 'Project',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    engine: surfaceKind === 'dom' ? 'html' : options.renderModuleId ? 'render-module' : 'particle',
    targetId: options.targetId,
    surfaceKind,
    ...(options.pcPath ? { pcPath: options.pcPath } : {}),
    ...(options.renderModuleId ? { renderModuleId: options.renderModuleId } : {}),
    engineBadge: options.badge ?? options.targetId,
    pipeline: { canvas: true },
  };
}

export interface DotworkStudioHandle {
  /** Captures a PNG data URL from the live WebGL2/WebGPU canvas for `.dotproj` thumbnails. */
  capturePreviewPng(): string | null;
  /** Exports the current design as a `.dotwork` bundle via the session endpoint or live host. */
  exportDotwork(): Promise<ExportDotworkResult | null>;
  /** Executes a registered Studio command by ID (e.g. from native OS menus or command palettes). */
  executeCommand(commandId: string): boolean;
  /** Lists all registered Studio commands with active-context flags & formatted shortcuts. */
  listCommands(): CommandListEntry[];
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
  /** Hide the built-in Chat tab, for hosts whose own agent drives the session over MCP. */
  hideChat?: boolean;
  /** Called when the person selects (or clears) something on the canvas, so a host can show it
   *  to its agent. `data` is `null` when the selection is cleared. */
  onSelectionContext?: (context: StudioSelectionContext) => void;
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
      onSelectionContext,
      enableSelfHostHmr = false,
    } = props;

    const liveCssOverlayRef = useRef<LiveCssOverlayController | null>(null);
    useEffect(() => {
      if (!enableSelfHostHmr) {
        liveCssOverlayRef.current?.dispose();
        liveCssOverlayRef.current = null;
        return;
      }
      const ctrl = createLiveCssOverlayController({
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
    const commandRegistry = useMemo(() => createStudioCommandRegistry(), []);
    const isMacPlatform = useMemo(
      () => typeof navigator !== 'undefined' && /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent),
      [],
    );
    const previewBaselineRef = useRef<PersistedBoardSnapshot | null>(null);
    const draggingControlsRef = useRef<Set<string>>(new Set());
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
      pending: {
        targetId: string | null;
        controlId: string;
        value: import('@dotwork/stage-protocol').InspectorControlValue;
        seq?: number;
      } | null;
    }>({ inFlight: false, timer: null, flush: null, pending: null });

    const handleControlDragStateChange = useCallback((controlId: string, dragging: boolean) => {
      if (dragging) {
        draggingControlsRef.current.add(controlId);
        return;
      }
      draggingControlsRef.current.delete(controlId);
      // Immediately flush any trailing debounced Paperclip AST commit when drag ends.
      const queue = pcScrubQueueRef.current;
      if (queue.timer) {
        clearTimeout(queue.timer);
        queue.timer = null;
      }
      queue.flush?.();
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
              ? (src) => loadCodeModule(sessionClient.codeEsmUrl(src), Date.now())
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
    const schedulePresenceSyncRef = useRef<((forcePreview?: boolean) => void) | null>(null);
    const handleSelectPcPageRef = useRef<
      ((path: string, focusComponent?: string, focusNodeId?: string, opts?: { preserveFollow?: boolean }) => void) | null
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
    const artworkElsRef = useRef(new Map<string, HTMLCanvasElement>());
    const artworkWatchersRef = useRef(new Set<(id: string, el: HTMLCanvasElement | null) => void>());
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
    const projectRef = useRef(project);
    projectRef.current = project;

    const machine = useMemo(() => {
      const kept: Stamped<DotworkEvent>[] = [];
      const loadArtworkModule = async (moduleId: string): Promise<ArtworkModule> => {
        await loadPlayerWasm().catch(() => {});
        const loaded = await loadStarterRenderModule(moduleId);
        const manifest = loaded.manifest;
        const spec = STARTER_RENDER_PROJECTS.find((s) => s.moduleId === moduleId);
        return {
          moduleId,
          params: manifest.params.map((p) => ({ id: p.id, type: p.type })),
          supportsCutout: spec?.supportsCutout ?? false,
          slotTexts: {},
          studioDocJson: (values, locked) => {
            const doc = buildDefaultRenderDocument(manifest);
            const mainNode = doc.nodes.find((n) => n.id === 'main');
            if (mainNode) (mainNode as { params: Record<string, unknown> }).params = values;
            return JSON.stringify({
              revision: 0,
              published: doc,
              locked_params: locked.map((id) => ({ node: 'main', param: id })),
            });
          },
        };
      };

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

      return createMachine<DotworkState, DotworkEvent, EmbeddedEngineDeps>({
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
          hostBridgeEngine,
          artworkEngine,
        ],
        initialState: seedState,
        deps: {
          sessionClient,
          getProjectId: () => projectRef.current.id,
          getSessionId: () => sessionIdRef.current,
          getFallbackPcPath: () => projectRef.current.pcPath ?? null,
          enableSelfHostHmr,
          buildFocusContext: (state) =>
            buildStudioFocus(state, recentEditsRef.current, {
              activePcPath: state.session.activePcPath ?? projectRef.current.pcPath ?? null,
              cursor: localCursorRef.current,
            }),
          capturePresencePng: (state) => {
            const activeId = state.stage.activeCanvasId;
            const candidate =
              (activeId ? boardElsRef.current.get(activeId) : null) ??
              boardElsRef.current.values().next().value ??
              artworkElsRef.current.values().next().value ??
              canvasRef.current;
            if (!candidate || candidate.width === 0 || candidate.height === 0) return null;
            try {
              return candidate.toDataURL('image/png');
            } catch {
              return null;
            }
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
            } else if (endpoint) {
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
            if (res.restored) {
              notifySessionMutated(res.snapshot, 'restored');
            }
          },
          sessionRedo: async () => {
            if (!sessionClient) return;
            const res = await sessionClient.redo();
            syncSnapshotRef.current?.(res.snapshot);
            if (res.restored) {
              notifySessionMutated(res.snapshot, 'restored');
            }
          },
          sessionRestoreHistory: async (cursor) => {
            if (!sessionClient) return;
            const res = await sessionClient.restoreHistory({ cursor });
            syncSnapshotRef.current?.(res.snapshot);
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
              const evaluated = st?.stage.pcEvaluatedNode ?? null;
              const activeNode = inspected ?? evaluated;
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
              const activeStyleVariants = (st?.stage.playtest?.variants ?? [])
                .filter((v) => v.active && v.kind === 'flag')
                .map((v) => v.id);
              const variantCombo =
                activeStyleVariants.length > 0
                  ? activeStyleVariants
                  : (st?.stage.activeDocVariants ?? []);
              const match = findComponentForSelection(iface, activeNode, tId);
              const ops = buildPcControlMutations(cId, val, {
                elementId: inspected?.sourceId ?? evaluated?.sourceId ?? tId,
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
                (tId ? (tId.includes('::') ? tId.split('::')[0]! : tId) : null);
              const activeVariants = Array.from(
                new Set([
                  ...(st?.stage.activeDocVariants ?? []),
                  ...activeStyleVariants,
                ]),
              );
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
            const drainQueue = async () => {
              if (queue.inFlight) return;
              queue.inFlight = true;
              try {
                while (queue.pending) {
                  const next = queue.pending;
                  queue.pending = null;
                  await executePcControlChange(next.targetId, next.controlId, next.value, next.seq);
                }
              } finally {
                queue.inFlight = false;
              }
            };
            queue.flush = () => {
              if (queue.pending && !queue.inFlight) {
                void drainQueue();
              }
            };

            if (coalesceKey && draggingControlsRef.current.has(controlId)) {
              queue.pending = { targetId, controlId, value, seq };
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
            queue.pending = { targetId, controlId, value, seq };
            await drainQueue();
          },
          onPcControlReset: async (targetId, controlId) => {
            if (!sessionClient) return;
            const st = machineRef.current?.getState();
            const iface = st?.stage.pcInterface ?? null;
            const inspected = st?.stage.pcInspectedNode ?? null;
            const evaluated = st?.stage.pcEvaluatedNode ?? null;
            const activeNode = inspected ?? evaluated;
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
            const activeStyleVariants = (st?.stage.playtest?.variants ?? [])
              .filter((v) => v.active && v.kind === 'flag')
              .map((v) => v.id);
            const variantCombo =
              activeStyleVariants.length > 0
                ? activeStyleVariants
                : (st?.stage.activeDocVariants ?? []);
            const activeStyleSchema = findStyleSchemaForControl(
              effectiveControlId,
              activeScope?.targetId ?? iface?.target,
            );
            const isEngineStyleControl = Boolean(activeStyleSchema);
            const ops = buildPcResetMutations(effectiveControlId, {
              elementId: isEngineStyleControl
                ? (inspected?.sourceId ?? targetId)
                : (outerMountNode?.sourceId ?? inspected?.sourceId ?? evaluated?.sourceId ?? targetId),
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
          // Inject session-backed Rust dotwork-server LLM Designer
          sessionStatus: async () => {
            if (!sessionClient) return { ready: false, provider: null, model: null };
            const caps = await sessionClient.getCapabilities();
            return {
              ready: Boolean(caps?.designer?.ready),
              provider: caps?.designer?.provider ?? null,
              model: caps?.designer?.model ?? null,
            };
          },
          sessionTurn: async (prompt, frames) => {
            if (!sessionClient) throw new Error('No session LLM backend connected.');
            machineRef.current?.dispatch({ type: 'session/agentStepsCleared' });
            // Push latest sketched gesturePath right before the turn starts so the agent sees it.
            const curState = machineRef.current?.getState() ?? initialState;
            if (curState.session.gesturePath.length >= 2) {
              const focus = buildStudioFocus(curState, recentEditsRef.current);
              await sessionClient.syncContext(focus, null).catch(() => {});
            }
            const res = await sessionClient.designerTurn(prompt, frames);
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
          // Artwork engine deps
          loadArtworkModule,
          createArtworkHost: (moduleId, snap) =>
            createSkinStageHost({ moduleId, initialSnapshot: snap }),
          watchArtworkElements: (cb) => {
            artworkWatchersRef.current.add(cb);
            return () => artworkWatchersRef.current.delete(cb);
          },
          getArtworkElement: (canvasId) => artworkElsRef.current.get(canvasId) ?? null,
          captureThumbnail: (canvasId) => {
            const el = artworkElsRef.current.get(canvasId);
            if (!el || el.width === 0) return null;
            try {
              return el.toDataURL('image/png');
            } catch {
              return null;
            }
          },
        },
      });
    }, [project.id, project.renderModuleId, sessionClient, bookLoader, initialSnapshot, shell.machineBump]);

    machineRef.current = machine;
    const disposedMachineRef = useRef<typeof machine | null>(null);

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

    // Live Server -> Studio bidirectional WebSocket (real-time MCP edits, staged variations, & filmstrip eyes).
    useEffect(() => {
      if (!sessionClient) return;

      const findActiveCanvas = (): HTMLCanvasElement | null => {
        const activeId = machine.getState().stage.activeCanvasId;
        return (
          (activeId ? boardElsRef.current.get(activeId) : null) ??
          boardElsRef.current.values().next().value ??
          artworkElsRef.current.values().next().value ??
          canvasRef.current ??
          null
        );
      };

      const captureCurrentPngAsync = async (): Promise<string | null> => {
        const candidate = findActiveCanvas();
        if (candidate) return captureCanvasPngAsync(candidate);
        const captured = await hostRef.current?.captureFrame?.({ format: 'png' });
        if (captured?.dataUrl && captured.dataUrl.startsWith('data:image/png')) {
          return captured.dataUrl;
        }
        return null;
      };

      const restoreBaseline = () => {
        if (previewBaselineRef.current && hostRef.current?.authoring?.hydrateSnapshot) {
          hostRef.current.authoring.hydrateSnapshot(previewBaselineRef.current);
          previewBaselineRef.current = null;
        }
      };

      const handleCaptureRequest = async ({
        plan,
        reportProgress,
      }: {
        requestId: string;
        plan: CapturePlan;
        reportProgress: (completed: number, total: number) => void;
      }): Promise<CapturedFramePayload[]> => {
        const host = hostRef.current;
        if (!host) throw new Error('Stage host not mounted yet.');
        const savedSnap =
          machine.getState().stage.renderBoardsByProject[projectRef.current.id] ?? null;
        const wasPlaying = machine.getState().stage.playing;
        const frames: CapturedFramePayload[] = [];

        try {
          if (plan.previewPatch) {
            applyPatchToHost(host, plan.previewPatch);
          }

          if (plan.kind === 'single') {
            if (typeof plan.atSecs === 'number') {
              host.send({ kind: 'setPlaying', playing: false });
              host.send({ kind: 'seek', timeSeconds: plan.atSecs });
            }
            await waitAnimationFrames(3);
            const png = await captureCurrentPngAsync();
            if (png) {
              frames.push({
                label: typeof plan.atSecs === 'number' ? `t=${plan.atSecs.toFixed(2)}s` : 'live',
                pngBase64: png,
              });
            }
            reportProgress(1, 1);
          } else if (plan.kind === 'filmstrip') {
            host.send({ kind: 'setPlaying', playing: false });
            if (plan.fromState && host.authoring?.setControl) {
              host.authoring.setControl('render.scene', plan.fromState);
              await waitAnimationFrames(2);
            }
            if (plan.toState && host.authoring?.setControl) {
              host.authoring.setControl('render.scene', plan.toState);
            }
            if (plan.cue) {
              host.send({ kind: 'fireCue', cueId: plan.cue });
            }
            const sampleTimes = plan.times.slice(0, 240);
            const total = sampleTimes.length;
            const settle = total > 16 ? 2 : 3;
            for (let i = 0; i < total; i += 1) {
              const t = sampleTimes[i]!;
              host.send({ kind: 'seek', timeSeconds: t });
              await waitAnimationFrames(settle);
              const png = await captureCurrentPngAsync();
              if (png) {
                frames.push({ label: `t=${t.toFixed(2)}s`, pngBase64: png });
              }
              reportProgress(i + 1, total);
              if (i % 4 === 3) {
                await yieldToMainThread();
              }
            }
          } else if (plan.kind === 'driverSweep') {
            host.send({ kind: 'setPlaying', playing: false });
            const samples = plan.samples.slice(0, 8);
            for (let i = 0; i < samples.length; i += 1) {
              const val = samples[i]!;
              host.send({ kind: 'setDriver', driver: plan.driver, value: val });
              await waitAnimationFrames(3);
              const png = await captureCurrentPngAsync();
              if (png) {
                frames.push({ label: `${plan.driver}=${val.toFixed(2)}`, pngBase64: png });
              }
              reportProgress(i + 1, samples.length);
            }
          } else if (plan.kind === 'simulateInput') {
            const steps = (plan.steps ?? []).slice(0, 24);
            const captureEach = plan.captureAfterEach !== false;
            const canvasEl = findActiveCanvas();
            const emitPointer = (
              type: 'pointermove' | 'pointerdown' | 'pointerup',
              nx: number,
              ny: number,
            ) => {
              host.send({ kind: 'setDriver', driver: 'pointerX', value: nx });
              host.send({ kind: 'setDriver', driver: 'pointerY', value: ny });
              if (type === 'pointerdown' || type === 'pointerup') {
                host.send({
                  kind: 'setDriver',
                  driver: 'pointerDown',
                  value: type === 'pointerdown',
                });
              }
              if (canvasEl && typeof PointerEvent !== 'undefined') {
                const rect = canvasEl.getBoundingClientRect();
                canvasEl.dispatchEvent(
                  new PointerEvent(type, {
                    bubbles: true,
                    clientX: rect.left + nx * rect.width,
                    clientY: rect.top + ny * rect.height,
                    buttons: type === 'pointerdown' ? 1 : 0,
                  }),
                );
              }
            };
            const waitMs = (ms: number) =>
              new Promise<void>((resolve) => setTimeout(resolve, Math.min(2000, Math.max(0, ms))));

            for (let i = 0; i < steps.length; i += 1) {
              const step = steps[i]!;
              let label: string = step.action;
              switch (step.action) {
                case 'pointerMove':
                  emitPointer('pointermove', step.x, step.y);
                  label = `move(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
                  break;
                case 'pointerDown':
                  emitPointer('pointerdown', step.x, step.y);
                  label = `down(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
                  break;
                case 'pointerUp':
                  emitPointer('pointerup', step.x, step.y);
                  label = `up(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
                  break;
                case 'click':
                  emitPointer('pointerdown', step.x, step.y);
                  await waitAnimationFrames(2);
                  emitPointer('pointerup', step.x, step.y);
                  label = `click(${step.x.toFixed(2)},${step.y.toFixed(2)})`;
                  break;
                case 'drag': {
                  const n = Math.max(2, Math.min(16, step.steps ?? 5));
                  emitPointer('pointerdown', step.fromX, step.fromY);
                  for (let k = 1; k <= n; k += 1) {
                    const t = k / n;
                    emitPointer(
                      'pointermove',
                      step.fromX + (step.toX - step.fromX) * t,
                      step.fromY + (step.toY - step.fromY) * t,
                    );
                    await waitAnimationFrames(1);
                  }
                  emitPointer('pointerup', step.toX, step.toY);
                  label = `drag→(${step.toX.toFixed(2)},${step.toY.toFixed(2)})`;
                  break;
                }
                case 'keyPress':
                  if (typeof window !== 'undefined' && typeof KeyboardEvent !== 'undefined') {
                    window.dispatchEvent(new KeyboardEvent('keydown', { key: step.key, bubbles: true }));
                    await waitAnimationFrames(2);
                    window.dispatchEvent(new KeyboardEvent('keyup', { key: step.key, bubbles: true }));
                  }
                  label = `key:${step.key}`;
                  break;
                case 'setDriver':
                  host.send({ kind: 'setDriver', driver: step.driver, value: step.value });
                  label = `${step.driver}=${step.value.toFixed(2)}`;
                  break;
                case 'fireCue':
                  host.send({ kind: 'fireCue', cueId: step.cueId });
                  label = `cue:${step.cueId}`;
                  break;
                case 'wait':
                  await waitMs(step.ms);
                  label = `wait:${step.ms}ms`;
                  break;
              }
              if ('holdMs' in step && typeof step.holdMs === 'number' && step.holdMs > 0) {
                await waitMs(step.holdMs);
              }
              await waitAnimationFrames(2);
              if (captureEach || i === steps.length - 1) {
                const png = await captureCurrentPngAsync();
                if (png) frames.push({ label, pngBase64: png });
              }
              reportProgress(i + 1, steps.length);
            }
          }
        } finally {
          if (plan.previewPatch && savedSnap && host.authoring?.hydrateSnapshot) {
            host.authoring.hydrateSnapshot(savedSnap);
          }
          host.send({ kind: 'setPlaying', playing: wasPlaying });
        }

        return frames;
      };

      const disconnect = sessionClient.connectLiveSocket({
        onCaptureRequest: handleCaptureRequest,
        onExportProgress: (prog) => {
          onExportProgressRef.current?.(prog);
        },
        onPresenceChanged: (participants, selfId) => {
          const others = participants.filter((p) => {
            if (selfId && p.id === selfId) return false;
            if (p.id === 'human:local') return false;
            if (p.kind === 'agent' && p.activity?.status === 'idle') return false;
            return true;
          });
          machine.dispatch({ type: 'session/collaboratorsUpdated', collaborators: others });
          onPresenceChangeRef.current?.(others);
        },
        onEvent: (ev) => {
          const payload = ev.payload as Record<string, unknown> | undefined;
          if (!payload) return;

          // Live engine-owned synthesis progress (e.g. during Chat re-render from sources)
          if (ev.eventType === 'synthesis_progress') {
            const label =
              typeof payload.label === 'string' && payload.label
                ? payload.label
                : 'Synthesizing…';
            const detail = typeof payload.detail === 'string' ? payload.detail : '';
            const frac =
              typeof payload.fraction === 'number' && Number.isFinite(payload.fraction)
                ? payload.fraction
                : null;
            machine.dispatch({
              type: 'stage/synthesisProgress',
              label,
              detail,
              value: frac,
              done: frac !== null && frac >= 1,
            });
            return;
          }

          if (ev.eventType === 'style_synthesized') {
            machine.dispatch({
              type: 'stage/synthesisProgress',
              label: '',
              detail: '',
              value: null,
              done: true,
            });
            void sessionClient
              .getSnapshot()
              .then((snap) => {
                syncSnapshotIntoMachine(snap);
                notifySessionMutated(snap, 'resynthesized');
              })
              .catch(() => {});
            return;
          }

          if (ev.eventType === 'project_restored') {
            void sessionClient
              .getSnapshot()
              .then((snap) => {
                syncSnapshotIntoMachine(snap);
                notifySessionMutated(snap, 'restored');
              })
              .catch(() => {});
            return;
          }

          if (ev.eventType === 'sources_updated') {
            void sessionClient
              .getSnapshot()
              .then((snap) => syncSnapshotIntoMachine(snap))
              .catch(() => {});
            return;
          }

          if (ev.eventType === 'engine_updated') {
            const relPath = typeof payload.path === 'string' ? payload.path : '';
            const rev = typeof payload.rev === 'number' ? payload.rev : Date.now();
            const isScript = /\.(?:ts|tsx|js|mjs)$/.test(relPath);
            const cleanEp = sessionClient.endpoint.replace(/\/$/, '');
            if (payload.bundleOk !== false && isScript && cleanEp) {
              const savedSnap = captureEngineSnapshot(hostRef.current);
              const esmUrl = `${cleanEp}/engines-esm/${encodeURI(relPath)}`;
              void loadCustomEnginePlugin(esmUrl, {
                cacheBust: rev,
                sourceFile: `engines/${relPath}`,
                onRequestAiFix: (err) => {
                  const activeProj = selectActiveProject(machine.getState()) ?? projectRef.current;
                  const loc = err.file && err.line ? ` at ${err.file}:${err.line}` : '';
                  machine.dispatch({
                    type: 'ui/messageSubmitted',
                    projectId: activeProj.id,
                    text: `Fix custom engine error in ${err.moduleName}${loc}: ${err.message}`,
                    isRule: false,
                    entityId: null,
                    pinId: null,
                    attachments: [],
                  });
                },
              })
                .then((reloadedPlugin) => {
                  engineRegistry.register(reloadedPlugin);
                  const activeProj = selectActiveProject(machine.getState()) ?? projectRef.current;
                  const el = surfaceRef.current;
                  if (el && activeProj.targetId === reloadedPlugin.targetId) {
                    hostRef.current?.dispose();
                    const nextHost = engineRegistry.createHost(reloadedPlugin.targetId, {
                      signals: signalBus,
                    });
                    if (nextHost) {
                      hostRef.current = nextHost;
                      dispatchShell({ type: 'setActiveHost', host: nextHost });
                      nextHost.authoring?.attachSurfaceElement?.('main', el);
                      if (savedSnap !== undefined) {
                        restoreEngineSnapshot(nextHost, savedSnap);
                      }
                      const activePc = machine.getState().session.activePcPath ?? activeProj.pcPath;
                      if (activePc) {
                        void sessionClient.compilePcFile(activePc).then((compiled) => {
                          if (compiled && hostRef.current === nextHost) {
                            nextHost.send({ kind: 'applyPayload', payload: compiled.payload });
                          }
                        });
                      }
                    }
                  } else if (savedSnap !== undefined) {
                    pendingEngineSnapshotRef.current.set(reloadedPlugin.targetId, savedSnap);
                  }
                  machine.dispatch({ type: 'session/previewRevisionBumped' });
                })
                .catch(() => {});
            } else if (payload.schemaUpdated === true) {
              machine.dispatch({ type: 'session/previewRevisionBumped' });
            }
            return;
          }

          // Live Paperclip HTML incremental VDOM/CSSOM patching + refresh inferred Paperclip interface
          if (ev.eventType === 'pc_updated') {
            if (Array.isArray(payload.diagnostics)) {
              machine.dispatch({
                type: 'stage/pcDiagnosticsSynced',
                diagnostics: payload.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
              });
            }
            if (Array.isArray(payload.refactorSuggestions) && payload.refactorSuggestions.length > 0) {
              machine.dispatch({
                type: 'session/refactorSuggestionsReceived',
                suggestions:
                  payload.refactorSuggestions as import('./session/types.ts').PcRefactorSuggestion[],
              });
            }
            const activeProj = selectActiveProject(machine.getState()) ?? projectRef.current;
            const activeEntryPath = machine.getState().session.activePcPath ?? activeProj.pcPath;
            // Skip expensive interface re-inference during rapid mid-stream token chunks;
            // refresh on commit/abort when AST structure stabilizes.
            if (payload.streaming !== true) {
              compiledOutputCacheRef.current.clear();
              machine.dispatch({ type: 'session/previewRevisionBumped' });
              void sessionClient
                .getPcInterface(activeEntryPath)
                .then((iface) => {
                  if (iface) machine.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
                })
                .catch(() => {});
            }
            const host = hostRef.current;
            const projCaps = activeProj.targetId
              ? engineRegistry.get(activeProj.targetId)?.capabilities
              : undefined;
            if (host && (projCaps?.surfaceKind === 'dom' || activeProj.surfaceKind === 'dom')) {
              const mountCmd = selectMountedArtifactsCommand(payload);
              if (mountCmd) {
                machine.dispatch({
                  type: 'stage/mountedArtifactsSynced',
                  artifacts: mountCmd.artifacts,
                  merge: true,
                });
                if (dragLockedRef.current) {
                  bufferedHostCommandsRef.current.push(mountCmd);
                } else {
                  host.send(mountCmd);
                }
              }
              const cmd = selectHtmlCanvasCommand(payload, activeEntryPath);
              if (cmd) {
                if (dragLockedRef.current) {
                  bufferedHostCommandsRef.current.push(cmd);
                } else {
                  host.send(cmd);
                }
              }
            }
            // Apply sanitized per-file whole-sheet live CSS envelopes when explicit self-host HMR is enabled.
            const liveOverlay = liveCssOverlayRef.current;
            if (liveOverlay && Array.isArray(payload.liveEnvelopes)) {
              for (const rawEnv of payload.liveEnvelopes) {
                if (rawEnv && typeof rawEnv === 'object') {
                  liveOverlay.applyEnvelope(rawEnv as LiveCssEnvelope);
                }
              }
            }
            return;
          }

          if (ev.eventType === 'agent_step') {
            const stepNum = typeof payload.step === 'number' ? payload.step : 0;
            const action = typeof payload.action === 'string' ? payload.action : 'step';
            const thought = typeof payload.thought === 'string' ? payload.thought : undefined;
            const ok = payload.ok !== false;
            const badge = formatAgentStepBadge({
              step: stepNum,
              action,
              thought,
              ok,
              result: payload.result,
            });
            machine.dispatch({ type: 'session/agentStepReceived', step: badge });
            return;
          }

          if (ev.eventType !== 'command_applied') return;
          const cmd = typeof payload.command === 'string' ? payload.command : '';
          const origin = typeof payload.origin === 'string' ? payload.origin : '';
          const p = (payload.params ?? {}) as Record<string, unknown>;
          if (origin === 'designer' && cmd !== 'variations.propose' && cmd !== 'variations.preview' && cmd !== 'variations.apply' && cmd !== 'variations.discard') {
            return;
          }

          const host = hostRef.current;
          const lockedSet = new Set(buildStudioFocus(machine.getState()).lockedParams);
          const politeness: PatchPoliteness = {
            lockedParams: lockedSet,
            draggingControls: draggingControlsRef.current,
            heldParams: heldAiParamsRef.current,
          };
          if (cmd === 'params.set') {
            const values = (p.values ?? p) as Record<string, unknown>;
            applyPatchToHost(host, { setParams: values }, politeness);
          } else if (cmd === 'roles.set') {
            const roles = (p.roles ?? p) as Record<string, string>;
            applyPatchToHost(host, { setRoles: roles }, politeness);
          } else if (cmd === 'trigger.select' && typeof p.trigger === 'string') {
            applyPatchToHost(host, { setScene: p.trigger }, politeness);
          } else if (cmd === 'cue.fire' && typeof p.id === 'string') {
            applyPatchToHost(host, { fireCue: p.id }, politeness);
          } else if (cmd === 'stage.focus' && typeof p.targetId === 'string') {
            const focusPath =
              typeof p.activePcPath === 'string' && p.activePcPath.trim()
                ? p.activePcPath.trim().replace(/^\/+/, '').replace(/^pc\//, '')
                : null;
            if (
              focusPath &&
              focusPath !== machine.getState().session.activePcPath &&
              handleSelectPcPageRef.current
            ) {
              handleSelectPcPageRef.current(focusPath, p.targetId, undefined, {
                preserveFollow: true,
              });
            } else {
              machine.dispatch({
                type: 'canvas/targetFocused',
                targetId: p.targetId,
                select: true,
              });
            }
          } else if (cmd === 'undo') {
            host?.authoring?.undo?.();
          } else if (cmd === 'redo') {
            host?.authoring?.redo?.();
          } else if (cmd === 'variations.propose') {
            const raw = Array.isArray(p.variations) ? (p.variations as VariationProposal[]) : [];
            const normalized = raw.map((v, idx) => ({
              ...v,
              id: v.id || `var-${idx + 1}`,
            }));
            restoreBaseline();
            machine.dispatch({
              type: 'session/stagingUpdated',
              staging: { proposals: normalized, previewingId: null },
            });
          } else if (cmd === 'variations.preview') {
            const vid = typeof p.variationId === 'string' && p.variationId ? p.variationId : null;
            const cur = machine.getState().session.staging;
            if (!vid) {
              restoreBaseline();
            } else {
              const target = cur.proposals.find((item) => item.id === vid);
              if (target && host) {
                if (!previewBaselineRef.current) {
                  previewBaselineRef.current =
                    machine.getState().stage.renderBoardsByProject[projectRef.current.id] ?? null;
                } else if (host.authoring?.hydrateSnapshot) {
                  host.authoring.hydrateSnapshot(previewBaselineRef.current);
                }
                applyPatchToHost(host, target.patch);
              }
            }
            machine.dispatch({ type: 'session/stagingPreviewChanged', previewingId: vid });
          } else if (cmd === 'variations.apply') {
            const vid = typeof p.variationId === 'string' ? p.variationId : '';
            const cur = machine.getState().session.staging;
            const target = cur.proposals.find((item) => item.id === vid);
            if (target && host) {
              restoreBaseline();
              applyPatchToHost(host, target.patch);
            }
            previewBaselineRef.current = null;
            machine.dispatch({ type: 'session/stagingCleared' });
          } else if (cmd === 'variations.discard') {
            restoreBaseline();
            machine.dispatch({ type: 'session/stagingCleared' });
          }
        },
      });

      return () => {
        restoreBaseline();
        disconnect();
      };
    }, [machine, sessionClient]);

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

    const handleDropTargetCommit = useCallback(
      (target: DropTarget, source: DropSource) => {
        dragLockedRef.current = false;
        hostRef.current?.authoring?.setDragInflation?.(false);
        dispatchShell({ type: 'setActiveDragSource', source: null });
        flushBufferedHostCommands();
        if (target.acceptance.status !== 'accepted') return;
        if (!sessionClient) {
          machine.dispatch({ type: 'ui/pcComponentInserted', componentName: source.name });
          return;
        }
        const st = machine.getState();
        const activeProj = selectActiveProject(st) ?? projectRef.current;
        const pcPath =
          st.session.pcTree?.entry ??
          st.stage.pcInterface?.entry ??
          activeProj.pcPath ??
          'scene.pc';

        const elId = `drop-${source.name.toLowerCase().replace(/[^a-z0-9]+/g, '')}-${Math.random().toString(36).slice(2, 6)}`;
        const isCrossMount = target.acceptance.composition === 'mount';
        const plan = !isCrossMount
          ? resolveComponentInsertPlan(source.name, st.stage.pcInterface, pcPath, source.file)
          : null;
        const element: Extract<PcMutationOp, { op: 'insertChildElement' }>['element'] = isCrossMount
          ? {
              id: elId,
              tag: 'Mount',
              name: null,
              args: [
                ['target', { kind: 'str', value: source.target }],
                ['component', { kind: 'str', value: source.name }],
              ],
              styles: [
                {
                  variant_combo: [],
                  declarations: [
                    ['width', { kind: 'str', value: '320px' }],
                    ['height', { kind: 'str', value: '180px' }],
                  ],
                },
              ],
              overrides: [],
              children: [],
            }
          : {
              id: elId,
              ...(plan?.namespace ? { namespace: plan.namespace } : {}),
              tag: plan?.tag ?? source.name,
              name: null,
              args: [],
              styles: [],
              overrides: [],
              children: [],
            };

        const ops: PcMutationOp[] = [];
        if (plan?.ensureImport) {
          ops.push(plan.ensureImport);
        }
        const p = target.placement;
        if (p.kind === 'inside' && p.slot && p.owner.sourceId) {
          ops.push({
            op: 'insertIntoSlot',
            instanceId: p.owner.sourceId,
            slotName: p.slot,
            element,
          });
        } else if (p.kind === 'inside' && p.owner.sourceId) {
          ops.push({
            op: 'insertChildElement',
            parentId: p.owner.sourceId,
            element,
          });
        } else if ((p.kind === 'before' || p.kind === 'after') && p.owner.sourceId) {
          ops.push(
            {
              op: 'insertChildElement',
              parentId: p.owner.sourceId,
              element,
            },
            {
              op: 'moveNode',
              nodeId: elId,
              targetId: p.siblingSourceId,
              position: p.kind,
            },
          );
        } else {
          // Spatial drop onto empty canvas: instantiate inside the first root frame or via component insert
          const firstRoot = st.session.pcTree?.nodes?.[0]?.sourceId;
          if (firstRoot) {
            ops.push({
              op: 'insertChildElement',
              parentId: firstRoot,
              element,
            });
          } else {
            machine.dispatch({ type: 'ui/pcComponentInserted', componentName: source.name });
            return;
          }
        }

        const label =
          p.kind === 'inside' && p.slot
            ? `Drop ${source.name} into slot "${p.slot}"`
            : `Drop ${source.name}`;

        void sessionClient
          .mutatePc(pcPath, ops, 'designer', label)
          .then((snap) => {
            syncSnapshotRef.current?.(snap);
            recordRecentEdit({ kind: 'dial', target: label });
            void sessionClient
              .getPcInterface(pcPath)
              .then((iface) => {
                if (iface) {
                  machine.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
                }
              })
              .catch(() => {});
          })
          .catch((err) => {
            console.warn('[dotwork] drop commit failed:', err);
          });
      },
      [machine, sessionClient, recordRecentEdit, flushBufferedHostCommands],
    );

    const handlePcLayerMutate = useCallback(
      (op: PcMutationOp | PcMutationOp[], label?: string) => {
        if (!sessionClient) return;
        const ops = Array.isArray(op) ? op : [op];
        if (ops.length === 0) return;
        const st = machine.getState();
        const activeProj = selectActiveProject(st) ?? projectRef.current;
        const parentPcPath =
          st.session.pcTree?.entry ??
          st.stage.pcInterface?.entry ??
          activeProj.pcPath ??
          'scene.pc';
        const scopeStack = st.selection.scopeStack;
        const activeScope = scopeStack.length > 1 ? scopeStack[scopeStack.length - 1] : null;
        if (activeScope?.readOnly) {
          console.warn(
            `[dotwork] Blocked layer mutation on read-only external mount "${activeScope.sourceFile}".`,
          );
          return;
        }
        const pcPath = activeScope?.sourceFile ? activeScope.sourceFile : parentPcPath;
        void sessionClient
          .mutatePc(pcPath, ops, 'designer', label)
          .then((snap) => {
            syncSnapshotRef.current?.(snap);
            if (snap.idRemap) {
              machine.dispatch({ type: 'ui/scopeRemapped', idRemap: snap.idRemap });
              const curSel = machine.getState().selection.entityId;
              if (curSel && snap.idRemap[curSel]) {
                machine.dispatch({ type: 'ui/entitySelected', entityId: snap.idRemap[curSel] });
              }
            }
            recordRecentEdit({ kind: 'dial', target: label ?? ops[ops.length - 1]!.op });
            void sessionClient
              .getPcInterface(parentPcPath)
              .then((iface) => {
                if (iface) {
                  machine.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
                }
              })
              .catch(() => {});
          })
          .catch(() => {});
      },
      [machine, sessionClient, recordRecentEdit],
    );

    const handleOverridePcSlot = useCallback(
      (instanceId: string, slotName: string) => {
        if (!sessionClient) return;
        const st = machine.getState();
        const activeProj = selectActiveProject(st) ?? projectRef.current;
        const pcPath =
          st.session.pcTree?.entry ??
          st.stage.pcInterface?.entry ??
          activeProj.pcPath ??
          'scene.pc';
        void sessionClient
          .overridePcSlot({ entry: pcPath, instanceId, slotName })
          .then((res) => {
            if (!res) return;
            syncSnapshotRef.current?.(res.snapshot);
            if (res.idRemap) {
              machine.dispatch({ type: 'ui/scopeRemapped', idRemap: res.idRemap });
            }
            const curSel = machine.getState().selection.entityId;
            if (curSel && res.idRemap[curSel]) {
              machine.dispatch({ type: 'ui/entitySelected', entityId: res.idRemap[curSel] });
            }
            recordRecentEdit({ kind: 'dial', target: `Override ${slotName}` });
            void sessionClient
              .getPcInterface(pcPath)
              .then((iface) => {
                if (iface) {
                  machine.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
                }
              })
              .catch(() => {});
          })
          .catch(() => {});
      },
      [machine, sessionClient, recordRecentEdit],
    );

    const createComponentFromSelection = useCallback((): boolean => {
      if (!sessionClient) return false;
      const st = machine.getState();
      const selectedId = st.selection.entityId;
      const tree = st.session.pcTree;
      if (!selectedId || !tree) return false;

      const target = resolvePcNodeByRuntimeId(tree, selectedId);
      if (
        !target ||
        target.isFallbackPreview ||
        !target.sourceId ||
        (target.kind !== 'element' && target.kind !== 'instance' && target.kind !== 'scene')
      ) {
        return false;
      }
      const rawName = (target.label || 'Component')
        .replace(/[^A-Za-z0-9]+/g, ' ')
        .trim()
        .split(/\s+/)
        .map((w) => (w ? w[0]!.toUpperCase() + w.slice(1) : ''))
        .join('');
      const componentName = rawName || 'NewComponent';
      handlePcLayerMutate(
        { op: 'convertToComponent', elementId: target.sourceId, name: componentName },
        `Create component ${componentName}`,
      );
      return true;
    }, [sessionClient, machine, handlePcLayerMutate]);

    const centerSelectedInCanvas = useCallback((): boolean => {
      const st = machine.getState();
      const selId = st.selection.entityId;
      if (!selId) return false;
      const runtimeId = findRuntimeIdForPcNode(st.session.pcTree, selId) ?? selId;
      const box = st.stage.rects[runtimeId] ?? st.stage.rects[selId];
      if (!box) return false;
      machine.dispatch({ type: 'ui/canvasCenterBox', box, fitZoom: false });
      return true;
    }, [machine]);

    const handlePcRefactor = useCallback(
      async (
        op: Record<string, unknown>,
        options: { dryRun?: boolean } = {},
      ): Promise<import('./session/types.ts').PcRefactorResult | null> => {
        if (!sessionClient) return null;
        try {
          const snap = (await sessionClient.refactorPc(op, {
            dryRun: options.dryRun,
          })) as StudioSessionSnapshot & {
            refactorResult?: import('./session/types.ts').PcRefactorResult;
          };
          const res = snap.refactorResult ?? { ok: true, dryRun: options.dryRun };
          if (!options.dryRun) {
            syncSnapshotRef.current?.(snap);
            machine.dispatch({ type: 'session/pcPagesRefreshRequested' });
            const st = machine.getState();
            const pcPath =
              st.session.pcTree?.entry ??
              st.session.activePcPath ??
              st.stage.pcInterface?.entry ??
              projectRef.current.pcPath ??
              undefined;
            if (pcPath) {
              void sessionClient
                .getPcInterface(pcPath)
                .then((iface) => {
                  if (iface) {
                    machine.dispatch({ type: 'stage/pcInterfaceSynced', pcInterface: iface });
                  }
                })
                .catch((err) => console.warn('[dotwork] post-refactor getPcInterface failed:', err));
            }
            recordRecentEdit({ kind: 'dial', target: `Refactor ${String(op.op ?? 'graph')}` });
          }
          return res;
        } catch (err) {
          return {
            ok: false,
            dryRun: options.dryRun,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      },
      [sessionClient, machine, recordRecentEdit],
    );

    const deleteSelectedPcNode = useCallback((): boolean => {
      if (!sessionClient) return false;
      const st = machine.getState();
      const selId = st.selection.entityId;
      const tree = st.session.pcTree;
      if (!selId || !tree) return false;
      const target = resolvePcNodeByRuntimeId(tree, selId);
      if (!target || target.isFallbackPreview || !target.sourceId) return false;
      handlePcLayerMutate({ op: 'deleteNode', nodeId: target.sourceId }, `Delete ${target.label}`);
      machine.dispatch({ type: 'ui/entitySelected', entityId: null });
      return true;
    }, [sessionClient, machine, handlePcLayerMutate]);

    const duplicateSelectedPcNode = useCallback((): boolean => {
      if (!sessionClient) return false;
      const st = machine.getState();
      const selId = st.selection.entityId;
      const tree = st.session.pcTree;
      if (!selId || !tree) return false;
      const target = resolvePcNodeByRuntimeId(tree, selId);
      if (!target || target.isFallbackPreview || !target.sourceId) return false;
      handlePcLayerMutate(
        { op: 'duplicateNode', nodeId: target.sourceId },
        `Duplicate ${target.label}`,
      );
      return true;
    }, [sessionClient, machine, handlePcLayerMutate]);

    // Bind context-aware Studio keymap (zoom, undo/redo, hold-to-isolate, comment tool, panels, shortcuts)
    useEffect(() => {
      return bindStudioKeymap(commandRegistry, () => ({
        state: machine.getState(),
        dispatch: (ev) => {
          if (ev.type === 'ui/escapePressed') {
            dispatchShell({ type: 'setShortcutsOpen', open: false });
          }
          machine.dispatch(ev);
        },
        toggleShortcuts: () => dispatchShell({ type: 'toggleShortcuts' }),
        createComponentFromSelection,
        focusFilesSearch: () => dispatchShell({ type: 'bumpFocusFilesSearch' }),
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
            artworkElsRef.current.values().next().value ??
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
                dispatchShell({ type: 'setShortcutsOpen', open: false });
              }
              machine.dispatch(ev);
            },
            toggleShortcuts: () => dispatchShell({ type: 'toggleShortcuts' }),
            createComponentFromSelection,
          });
        },
        listCommands(): CommandListEntry[] {
          return commandRegistry.list(machine.getState(), isMacPlatform);
        },
      }),
      [commandRegistry, createComponentFromSelection, isMacPlatform, machine, sessionClient],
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
        if (activeProject.engine === 'render-module' && activeProject.renderModuleId) {
          hostRef.current = createSkinStageHost({
            moduleId: activeProject.renderModuleId,
            initialSnapshot: state.stage.renderBoardsByProject[activeProject.id] ?? null,
          });
        } else {
          hostRef.current = createMainStageHost(canvas);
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
      [machine],
    );

    const onSurfaceMount = useCallback(
      (el: HTMLElement | null) => {
        if (el === surfaceRef.current) return;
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
        const created = engineRegistry.createHost(targetId, { signals: signalBus });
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

        // Hydrate initial compiled `.pc` payload for DOM or custom engine surface hosts
        const targetCaps = engineRegistry.get(targetId)?.capabilities;
        const initialPcPath = state.session.activePcPath ?? activeProject.pcPath;
        if (
          sessionClient &&
          initialPcPath &&
          (targetCaps?.surfaceKind === 'dom' || targetId.startsWith('custom/'))
        ) {
          void sessionClient.compilePcFile(initialPcPath).then((compiled) => {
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
          });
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
      [machine, engineRegistry, sessionClient],
    );

    const onBoardCanvasElement = useCallback((canvasId: string, el: HTMLCanvasElement | null) => {
      if (el) boardElsRef.current.set(canvasId, el);
      else boardElsRef.current.delete(canvasId);
      hostRef.current?.authoring?.attachCanvasElement?.(canvasId, el);
    }, []);

    const onBoardStageElement = useCallback(
      (el: HTMLDivElement | null) => {
        if (!el) return;
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          machine.dispatch({ type: 'ui/canvasResized', size: { width: r.width, height: r.height } });
        }
      },
      [machine],
    );

    const onArtworkElement = useCallback((canvasId: string, el: HTMLCanvasElement | null) => {
      if (el) artworkElsRef.current.set(canvasId, el);
      else artworkElsRef.current.delete(canvasId);
      for (const cb of artworkWatchersRef.current) cb(canvasId, el);
    }, []);

    const handleDrop = useCallback(
      (e: React.DragEvent) => {
        e.preventDefault();
        e.stopPropagation();
        dispatchShell({ type: 'setDragging', dragging: false });
        const file = Array.from(e.dataTransfer.files).find((f) =>
          f.name.toLowerCase().endsWith('.dotwork'),
        );
        if (file) {
          if (onImportDotworkFile) {
            void onImportDotworkFile(file);
          } else if (sessionClient) {
            void file.arrayBuffer().then((buf) =>
              sessionClient.importDotwork(new Uint8Array(buf), file.name, true),
            );
          }
        }
      },
      [onImportDotworkFile, sessionClient],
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

    const handleSelectPcPage = useCallback(
      (
        path: string,
        focusComponent?: string,
        focusNodeId?: string,
        opts?: { preserveFollow?: boolean },
      ) => {
        if (!sessionClient) return;
        const clean = path.replace(/^\/+/, '').replace(/^pc\//, '');
        if (!opts?.preserveFollow && machine.getState().session.followingPeerId) {
          machine.dispatch({ type: 'session/followPeerToggled', peerId: null });
        }
        machine.dispatch({ type: 'session/activePcPathChanged', path: clean });
        machine.dispatch({ type: 'ui/entitySelected', entityId: focusNodeId ?? null });

        const st = machine.getState();
        const targetEntry = st.session.pcPages.find((e) => e.path === clean);
        const activeProj = selectActiveProject(st) ?? projectRef.current;
        const currentTarget = activeProj.targetId ?? activeEngineId ?? null;

        void sessionClient
          .selectPcEntry(clean)
          .then((snap) => syncSnapshotRef.current?.(snap))
          .catch(() => {});

        if (
          targetEntry &&
          targetEntry.target &&
          targetEntry.target !== 'any' &&
          currentTarget &&
          targetEntry.target !== currentTarget &&
          onSelectEngine
        ) {
          machine.dispatch({ type: 'ui/canvasAutoFitRequested', target: { kind: 'all' } });
          onSelectEngine(targetEntry.target);
          return;
        }

        void sessionClient
          .compilePcFile(clean)
          .then((compiled) => {
            if (compiled?.payload && machine.getState().session.activePcPath === clean) {
              let targetFrameId: string | null = null;
              let pendingTarget: import('./domains/canvas/state.ts').PendingCanvasFit = {
                kind: 'all',
              };
              if (focusNodeId) {
                machine.dispatch({ type: 'ui/entitySelected', entityId: focusNodeId });
                pendingTarget = { kind: 'target', targetId: focusNodeId, fitZoom: false };
              } else if (focusComponent) {
                const payloadObj = compiled.payload as { components?: Array<{ name: string }> };
                const compIdx = (payloadObj.components ?? []).findIndex(
                  (c) => c.name === focusComponent,
                );
                if (compIdx >= 0) {
                  targetFrameId = `frame:${compIdx}`;
                  machine.dispatch({ type: 'ui/entitySelected', entityId: targetFrameId });
                  pendingTarget = { kind: 'target', targetId: targetFrameId, fitZoom: true };
                }
              }
              // Arm reactive auto-center + zoom-to-fit BEFORE `applyPayload` so the very first
              // `stage/rectsCaptured` emission centers all artboards cleanly with zero flash.
              if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
                hostRef.current?.send({
                  kind: 'updateMountedArtifacts',
                  artifacts: compiled.mountedArtifacts,
                });
                machine.dispatch({
                  type: 'stage/mountedArtifactsSynced',
                  artifacts: compiled.mountedArtifacts,
                });
              }
              machine.dispatch({ type: 'ui/canvasAutoFitRequested', target: pendingTarget });
              hostRef.current?.send({ kind: 'applyPayload', payload: compiled.payload });
              if (Array.isArray(compiled.diagnostics)) {
                machine.dispatch({
                  type: 'stage/pcDiagnosticsSynced',
                  diagnostics:
                    compiled.diagnostics as import('./session/types.ts').PcDiagnosticItem[],
                });
              }
            }
          })
          .catch(() => {});
      },
      [sessionClient, machine, activeEngineId, onSelectEngine],
    );
    handleSelectPcPageRef.current = handleSelectPcPage;

    const handleCreatePcPage = useCallback(
      (relPath: string) => {
        if (!sessionClient) return;
        const clean = relPath.replace(/^\/+/, '').replace(/^pc\//, '');
        const stem = (clean.split('/').pop() ?? 'Page').replace(/\.pc$/i, '');
        const compName =
          stem
            .replace(/[^a-zA-Z0-9]+/g, ' ')
            .trim()
            .split(/\s+/)
            .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
            .join('') || 'NewPage';
        const starter = `target html\n\n/**\n * @frame(x: 40, y: 40, width: 640, height: 420)\n */\npublic component ${compName} {\n  render div root {\n    style {\n      display: flex\n      flexDirection: column\n      gap: 12px\n      padding: 24px\n      background: #14161d\n      color: #f4f4f6\n      borderRadius: 12px\n    }\n    div title {\n      style {\n        fontSize: 18px\n        fontWeight: 600\n      }\n      text "${compName}"\n    }\n  }\n}\n`;
        void sessionClient
          .writePcFile(clean, starter)
          .then((ok) => {
            if (!ok) return;
            machine.dispatch({ type: 'session/pcPagesRefreshRequested' });
            handleSelectPcPage(clean);
          })
          .catch(() => {});
      },
      [sessionClient, machine, handleSelectPcPage],
    );

    const handleSaveColorToken = useCallback(
      async (req: SaveColorTokenRequest): Promise<SaveColorTokenResult | void> => {
        if (!sessionClient) return;
        const st = machine.getState();
        const activePcPath =
          st.session.activePcPath ??
          st.session.pcTree?.entry ??
          st.stage.pcInterface?.entry ??
          projectRef.current.pcPath ??
          null;
        const target = resolveCanonicalColorTokenTarget(
          st.stage.pcInterface,
          st.session.pcPages,
          activePcPath,
        );
        if (!target) return;
        const plan = buildSaveColorTokenPlan({
          rawName: req.name,
          colorValue: req.value,
          target,
          iface: st.stage.pcInterface,
        });
        if (!plan) return;

        const snap = await sessionClient.mutatePc(
          target.filePath,
          [plan.tokenOp],
          'designer',
          `Save color token ${plan.tokenName}`,
        );
        syncSnapshotRef.current?.(snap);

        if (plan.ensureImportOp && activePcPath && target.filePath !== activePcPath) {
          const importSnap = await sessionClient.mutatePc(
            activePcPath,
            [plan.ensureImportOp],
            'designer',
            `Import ${target.displayFile}`,
          );
          syncSnapshotRef.current?.(importSnap);
        }

        if (activePcPath) {
          const refreshedIface = await sessionClient
            .getPcInterface(activePcPath)
            .catch(() => null);
          if (refreshedIface) {
            machine.dispatch({
              type: 'stage/pcInterfaceSynced',
              pcInterface: refreshedIface,
            });
          }
        }

        // Bind the edited control to the newly saved token automatically for Paperclip controls
        if (req.controlId.startsWith('pc.')) {
          machine.dispatch({
            type: 'ui/inspectorControlChanged',
            targetId: req.targetId,
            controlId: req.controlId,
            value: plan.varRef,
          });
        }

        recordRecentEdit({ kind: 'dial', target: `Token ${plan.refPath}`, value: req.value });
        return {
          name: plan.refPath,
          ref: plan.varRef,
          file: target.displayFile,
        };
      },
      [sessionClient, machine, recordRecentEdit],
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
        onPointerMove={(e) => {
          if (!sessionClient) return;
          const rect = e.currentTarget.getBoundingClientRect();
          const st = machine.getState();
          const { x: tx, y: ty, z } = st.canvas.transform;
          const safeZ = z > 0 ? z : 1;
          const wx = Math.round((e.clientX - rect.left - tx) / safeZ);
          const wy = Math.round((e.clientY - rect.top - ty) / safeZ);
          const prev = localCursorRef.current;
          if (!prev || Math.abs(wx - prev[0]) > 4 || Math.abs(wy - prev[1]) > 4) {
            localCursorRef.current = [wx, wy];
            schedulePresenceSyncRef.current?.(false);
          }
        }}
        onPointerLeave={() => {
          if (localCursorRef.current) {
            localCursorRef.current = null;
            schedulePresenceSyncRef.current?.(false);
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
            onCanvasMount={onCanvasMount}
            onSurfaceMount={onSurfaceMount}
            onBoardCanvasElement={onBoardCanvasElement}
            onBoardStageElement={onBoardStageElement}
            onArtworkElement={onArtworkElement}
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
            onSelectPcPage={sessionClient ? handleSelectPcPage : undefined}
            onCreatePcPage={sessionClient ? handleCreatePcPage : undefined}
            onSaveColorToken={sessionClient ? handleSaveColorToken : undefined}
            onSendFeedback={sessionClient ? handleSendFeedback : undefined}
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
          />
          <SessionOverlays
            sessionClient={sessionClient}
            engineRegistry={engineRegistry}
            onRecordRecentEdit={recordRecentEdit}
            onPcRefactor={sessionClient ? handlePcRefactor : undefined}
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
