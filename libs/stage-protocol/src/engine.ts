// 100% target-agnostic Paperclip Render Engine protocol & registry — 1:1 TypeScript mirror of
// `libs/rust/paperclip-engine`. Zero HTML/CSS, zero DOM/React/WebGL dependencies.

import type { Box, RectSpace, Size } from './geom.ts';
import type {
  ComponentPreviewPolicy,
  ComponentPreviewProvider,
  DropPlacement,
} from './interaction.ts';
import type {
  PcEvaluatedNode,
  PcGraphInterface,
  PcInspectedNode,
  PcLayerTree,
  PcMutationOp,
} from './paperclip.ts';
import type {
  InspectorAdapter,
  InspectorControlValue,
  InspectorSection,
  InspectorTokenSwatch,
  StageHost,
} from './protocol.ts';

export type BoxInsets = {
  top: number;
  right: number;
  bottom: number;
  left: number;
};

export type NodeRectRole = 'surface' | 'frame' | 'object' | 'text' | 'slot';

export type SlotAnchorState = 'filled' | 'fallback' | 'empty';

export type NodeRect = {
  nodeId: string;
  sourceId: string;
  bounds: Box;
  /** Optional owning artboard/screen/surface identifier in multi-frame views. */
  frameId?: string;
  /** Ancestor component-instance IDs (outermost -> innermost) when this rect is shadow chrome inside an instance. */
  instancePath?: readonly string[];
  /** Optional human-readable label for hover/selection overlays. */
  label?: string;
  /** Semantic role used for deterministic hit-test priority (`object`/`text`/`slot` over `frame`/`surface`). */
  role?: NodeRectRole;
  /** Optional slot fill state when `role === 'slot'`. */
  slotState?: SlotAnchorState;
  /** True when `bounds` is a synthetic caret indicator for a 0x0 empty slot. */
  isEmptySlotAnchor?: boolean;
  padding?: BoxInsets;
  margin?: BoxInsets;
  zOrder?: number;
};

/** Measured pixel bounds for a rendered imported/nested component instance on the stage. */
export type InstanceRect = {
  nodeId: string;
  sourceId: string;
  componentName?: string;
  instancePath: string;
  bounds: Box;
};

export type RenderedNode = {
  id: string;
  sourceId: string;
  instanceId?: string;
  label: string;
  kind: string;
  mountTarget?: string;
  children?: RenderedNode[];
};

export type ComputedTransform2D = {
  x: number;
  y: number;
  rotateDeg: number;
  scaleX: number;
  scaleY: number;
};

export type ComputedFidelity =
  | 'live-dom'
  | 'live-simulator'
  | 'live-device'
  | 'live-gpu'
  | 'baseline';

export type ComputedNodeState = {
  nodeId: string;
  sourceId: string;
  /** Semantic node kind (ensures slots never inherit their parent element's computed CSS). */
  kind?: 'element' | 'component' | 'instance' | 'slot' | 'text' | 'mount' | 'runtime';
  /** Slot fill state when `kind === 'slot'`. */
  slotState?: SlotAnchorState;
  /** True when hidden from layout (`display: none` or equivalent). */
  layoutHidden?: boolean;
  /** Normalized 2D transform decomposed from live renderer matrices. */
  transform2d?: ComputedTransform2D;
  /** Schema-keyed live computed property values in the target's native units. */
  properties: Record<string, unknown>;
  activeVariants?: string[];
  resolvedTokens?: Record<string, unknown>;
  /** Fidelity of these live computed measurements (`'live-dom'`, `'live-simulator'`, `'baseline'`, etc.). */
  fidelity?: ComputedFidelity;
  /** Document AST revision stamped alongside `selectionRev` for strict stale-response fencing. */
  revision?: number;
  /** Monotonic selection revision fence for async native/worker hosts. */
  selectionRev?: number;
};

export type TimelineChoice = {
  id: string;
  label: string;
  durationSeconds: number;
};

export type ClockModel = 'static' | 'scrubbable' | 'simulation';

export type TimelineLoopMode = 'loop' | 'pingpong' | 'once';

/**
 * Declarative capability lens contributed to Studio's unified Morphing Control Bar
 * by any document, mounted child engine (`<Mount>`), or selected node.
 */
export type ControlBarLensSpec = {
  id: string;
  label: string;
  icon?: string;
  shortcut?: string;
  badgeCount?: number;
  activeDot?: boolean;
};

/**
 * Per-node or per-mounted-scope timeline capability descriptor.
 * Enables uniform Animation Bar playback & editing across root engines, nested `<Mount>`s,
 * and individual layers without engine-specific hardcoding in Studio.
 */
export type NodeTimelineCapability = {
  /** Owning host or `<Mount>` scope ID that executes seek & timeline edit commands. */
  scopeId: string;
  /** Human-readable context label shown in the morphed Animation Bar (e.g. "Rocket Body"). */
  scopeLabel: string;
  /** Available timelines on the active component/scope when 2+ named timelines exist. */
  choices?: readonly TimelineChoice[];
  /** Resolved AST source IDs of the currently selected node(s) for accurate keyframe highlighting. */
  activeSourceIds?: readonly string[];
  /** Whether the owning scope exposes a bounded scrubbable playhead. */
  scrubbable: boolean;
  /** Whether keyframes can be added, retimed, updated, and deleted on this node/scope. */
  editableKeyframes?: boolean;
  /** Whether named scene markers can be added, retimed, renamed, and deleted. */
  editableMarkers?: boolean;
  /** Whether composition timing (duration, fps, loopMode, speed) can be edited. */
  editableTiming?: boolean;
  /** Named easing presets supported for keyframe interpolation. */
  easingPresets?: readonly string[];
};

export type NodeSimulationCapability = {
  scopeId: string;
  canReset: boolean;
};

/**
 * Resolved control-bar capabilities for the active selection scope
 * (Document -> Mounted Child Engine -> Selected Node).
 */
export type NodeBarCapabilities = {
  canvasTools?: readonly CanvasToolSpec[];
  timeline?: NodeTimelineCapability | null;
  simulation?: NodeSimulationCapability | null;
  customLenses?: readonly ControlBarLensSpec[];
};

export type TimelineEditPhase = 'preview' | 'commit' | 'cancel';

/** Target-agnostic timeline edit command mirroring direct canvas transform gestures. */
export type TimelineEditCommand =
  | {
      kind: 'addKeyframe';
      scopeId: string;
      nodeId: string;
      timeSeconds: number;
      properties?: Record<string, unknown>;
      easing?: string;
    }
  | {
      kind: 'retimeKeyframe';
      scopeId: string;
      nodeId: string;
      keyframeId: string;
      timeSeconds: number;
      phase: TimelineEditPhase;
    }
  | {
      kind: 'deleteKeyframe';
      scopeId: string;
      nodeId: string;
      keyframeId: string;
    }
  | {
      kind: 'setKeyframeEasing';
      scopeId: string;
      nodeId: string;
      keyframeId: string;
      easing: string;
    }
  | {
      kind: 'addMarker';
      scopeId: string;
      label: string;
      timeSeconds: number;
      durationSeconds?: number;
    }
  | {
      kind: 'retimeMarker';
      scopeId: string;
      markerId: string;
      timeSeconds: number;
      phase: TimelineEditPhase;
    }
  | {
      kind: 'renameMarker';
      scopeId: string;
      markerId: string;
      label: string;
    }
  | {
      kind: 'deleteMarker';
      scopeId: string;
      markerId: string;
    }
  | {
      kind: 'setTiming';
      scopeId: string;
      durationSeconds?: number;
      fps?: number;
      loopMode?: TimelineLoopMode;
      speed?: number;
    };

export type DropSourceKind =
  | 'image'
  | 'pdf'
  | 'svg'
  | 'video'
  | 'audio'
  | 'text'
  | 'json'
  | 'archive'
  | 'model3d'
  | 'pc'
  | 'unknown';

/** Classify a dropped local file into a target-agnostic `DropSourceKind`. */
export function classifyDropSourceKind(filename: string, mimeType = ''): DropSourceKind {
  const lower = filename.trim().toLowerCase();
  const mime = mimeType.trim().toLowerCase();
  if (lower.endsWith('.pc')) return 'pc';
  if (lower.endsWith('.svg') || mime === 'image/svg+xml') return 'svg';
  if (
    lower.endsWith('.png') ||
    lower.endsWith('.jpg') ||
    lower.endsWith('.jpeg') ||
    lower.endsWith('.webp') ||
    lower.endsWith('.gif') ||
    lower.endsWith('.avif') ||
    mime.startsWith('image/')
  ) {
    return 'image';
  }
  if (lower.endsWith('.pdf') || mime === 'application/pdf') return 'pdf';
  if (
    lower.endsWith('.mp4') ||
    lower.endsWith('.webm') ||
    lower.endsWith('.mov') ||
    mime.startsWith('video/')
  ) {
    return 'video';
  }
  if (
    lower.endsWith('.mp3') ||
    lower.endsWith('.wav') ||
    lower.endsWith('.ogg') ||
    lower.endsWith('.m4a') ||
    mime.startsWith('audio/')
  ) {
    return 'audio';
  }
  if (lower.endsWith('.json') || mime === 'application/json') return 'json';
  if (
    lower.endsWith('.lottie') ||
    lower.endsWith('.zip') ||
    lower.endsWith('.riv') ||
    mime === 'application/zip'
  ) {
    return 'archive';
  }
  if (
    lower.endsWith('.glb') ||
    lower.endsWith('.gltf') ||
    lower.endsWith('.obj') ||
    lower.endsWith('.usdz') ||
    lower.endsWith('.ply') ||
    lower.endsWith('.splat')
  ) {
    return 'model3d';
  }
  if (
    lower.endsWith('.txt') ||
    lower.endsWith('.md') ||
    lower.endsWith('.csv') ||
    mime.startsWith('text/')
  ) {
    return 'text';
  }
  return 'unknown';
}

export type DropActionSpec = {
  id: string;
  label: string;
  description?: string;
  /** Preferred default action when multiple choices are shown (or sole auto-run action). */
  defaultAction?: boolean;
  /** Optional ordered visible pipeline stages rendered on-canvas while the action executes. */
  pipelineStages?: string[];
  /** Optional server synthesis style ID if this action invokes backend synthesis. */
  styleId?: string;
};

/** Engine-declared production export / code preview format (surfaced in Studio's Code/Export drawer). */
export type EngineExportFormat = {
  id: string;
  label: string;
  filename: string;
  mimeType: string;
  /** Optional syntax highlight language for the Code modal (`json`, `tsx`, `swift`, `kotlin`, `text`). */
  language?: string;
  /** True when the downloadable payload is binary (`Uint8Array`, e.g. `.lottie`, `.zip`, `.glb`). */
  binary?: boolean;
};

export type EngineExportResult = {
  filename: string;
  mimeType: string;
  language?: string;
  /** Preview or text content (for binary exports, may hold a human-readable manifest/summary). */
  text?: string;
  /** Binary payload downloaded directly when present. */
  bytes?: Uint8Array;
};

export type CanvasToolIcon =
  | 'select'
  | 'frame'
  | 'card'
  | 'row'
  | 'box'
  | 'text'
  | 'image'
  | 'icon'
  | 'brush'
  | 'flow'
  | 'emitter'
  | 'hand'
  | 'roll'
  | 'shape'
  | 'pen';

export type CanvasToolSpec = {
  id: string;
  label: string;
  icon?: CanvasToolIcon | (string & {});
  shortcut?: string;
  cursor?: string;
};

/** Target-agnostic canvas tool drag/click gesture in the active scope's normalized `[0..1, 0..1]` space. */
export type CanvasToolGesture = {
  toolId: string;
  /** Ordered normalized `[0..1, 0..1]` points along the gesture path. */
  points: ReadonlyArray<readonly [number, number]>;
  start: readonly [number, number];
  end: readonly [number, number];
  /** Pixel dimensions of the active scope surface (used by pixel-layout engines like HTML). */
  surfaceSize?: { width: number; height: number };
  /** World CSS pixel bounds of the active scope surface. */
  scopeBox?: Box;
  shiftKey?: boolean;
  altKey?: boolean;
};

export type CanvasToolCommitPlan = {
  label: string;
  ops: ReadonlyArray<Record<string, unknown>>;
};

export type GizmoSpec =
  | { kind: 'resize-box'; id: string; bounds: Box; label?: string }
  | { kind: 'translate-2d'; id: string; x: number; y: number; label?: string }
  | { kind: 'rotate'; id: string; x: number; y: number; angleRad: number; label?: string }
  | { kind: 'radius-ring'; id: string; x: number; y: number; radius: number; label?: string }
  | { kind: 'vector-arrow'; id: string; x: number; y: number; dx: number; dy: number; label?: string }
  | { kind: 'polyline-points'; id: string; points: Array<[number, number]>; closed?: boolean; label?: string };

export type AuthoringEdit =
  | { kind: 'setProp'; sourceId: string; name: string; value: unknown }
  | { kind: 'setStyle'; sourceId: string; property: string; value: string }
  | { kind: 'setVariant'; sourceId: string; variant: string; active: boolean }
  | { kind: 'setAttr'; sourceId: string; name: string; value: string | null }
  | { kind: 'moveNode'; sourceId: string; x: number; y: number }
  | { kind: 'insertNode'; parentSourceId: string; tag: string; attrs?: Record<string, string> }
  | { kind: 'deleteNode'; sourceId: string }
  | { kind: 'custom'; op: string; payload: Record<string, unknown> };

export type CapturedFrameResult = {
  dataUrl: string;
  width: number;
  height: number;
  format: 'png' | 'webp' | 'svg';
};

export type SignalValue = number | string | boolean;

/** Lightweight shared live driver/signal bus connecting sibling & mounted engines on the stage. */
export interface SignalBus {
  get: (name: string) => SignalValue | undefined;
  set: (name: string, value: SignalValue) => void;
  subscribe: (name: string, listener: (value: SignalValue) => void) => () => void;
  snapshot: () => Record<string, SignalValue>;
}

export function createSignalBus(initial?: Record<string, SignalValue>): SignalBus {
  const values = new Map<string, SignalValue>(Object.entries(initial ?? {}));
  const subs = new Map<string, Set<(value: SignalValue) => void>>();
  return {
    get: (name) => values.get(name),
    set: (name, value) => {
      if (values.get(name) === value) return;
      values.set(name, value);
      const set = subs.get(name);
      if (set) {
        for (const fn of set) fn(value);
      }
      const wildcard = subs.get('*');
      if (wildcard) {
        for (const fn of wildcard) fn(value);
      }
    },
    subscribe: (name, listener) => {
      let set = subs.get(name);
      if (!set) {
        set = new Set();
        subs.set(name, set);
      }
      set.add(listener);
      return () => {
        set?.delete(listener);
      };
    },
    snapshot: () => Object.fromEntries(values.entries()),
  };
}

export type EngineSurfaceKind = 'canvas' | 'dom' | 'remote';

export type EngineModeSpec = {
  id: 'design' | 'preview';
  label: string;
  pointer: 'studio' | 'content';
  clock: 'paused' | 'running';
};

export type EngineMeasurementKind = 'insets' | 'spacing' | 'distance' | 'attachment';

export type EngineInteractionCapabilities = {
  hitTest: boolean;
  drillIn: boolean;
  geometryCadence: 'static' | 'on-layout' | 'per-frame';
  measurements: readonly EngineMeasurementKind[];
  dropPlacements: readonly DropPlacement['kind'][];
};

export type EngineCompositionCapabilities = {
  mountable: boolean;
  acceptsChildTargets: readonly string[];
  intrinsicAspect?: number;
};

export type EngineCapabilities = {
  targetId: string;
  label: string;
  categoryLabel?: string;
  pluralLabel?: string;
  surfaceKind?: EngineSurfaceKind;
  /** Coordinate space of reported node bounding boxes (`'world-px'` for layout engines, `'normalized'` for proportional canvases). */
  rectSpace?: RectSpace;
  defaultEntryFile?: string;
  /** Default primitive container tag when creating a blank component or element (e.g. `div`, `Entity`, `Layer`). */
  defaultElementTag?: string;
  clockModel?: ClockModel;
  /** Declarative timeline playback & authoring capabilities for Studio's Morphing Control Bar. */
  timeline?: Omit<NodeTimelineCapability, 'scopeId' | 'scopeLabel'>;
  /** Optional engine-contributed declarative lenses for Studio's Morphing Control Bar. */
  customLenses?: readonly ControlBarLensSpec[];
  /** Declarative top-bar Design | Preview mode descriptors (replaces hardcoded engine checks). */
  modes?: readonly EngineModeSpec[];
  /** Truthful interaction & drop-placement capabilities validated against host facets. */
  interaction?: EngineInteractionCapabilities;
  /** Directional cross-target composition capabilities. */
  composition?: EngineCompositionCapabilities;
  /** Target-agnostic Component Workshop capabilities (in-context dimming, isolation, target-scoped variant preview). */
  workshop?: {
    dimInContext?: boolean;
    isolate?: boolean;
    scopedVariants?: boolean;
  };
  /** Thumbnail & hover-preview render policy for bounded Component Library rendering. */
  previewPolicy?: ComponentPreviewPolicy;
  /** Optional backing override/plumbing element tags hidden from the Layers tree when virtual sub-layers are present. */
  hiddenLayerTags?: readonly string[];
  supportsNodeRects: boolean;
  supportsComputedProps: boolean;
  supportsVariants: boolean;
  supportsTimeline: boolean;
  supportsScenes: boolean;
  supportsDrivers: boolean;
  supportsCues: boolean;
  supportsRollSweep: boolean;
  supportsCutout: boolean;
  supportsMultiSurface: boolean;
  supportsChildMounts: boolean;
  supportsBundleExport: boolean;
  /** True when the host implements `captureFrames` and emits `framesCaptured` (prevents 4s timeout stalls on hosts that do not). */
  supportsFrameCapture?: boolean;
};

export type ArtifactKey = {
  sourceFile: string;
  componentName: string;
  contentHash: string;
};

export type BindingSource =
  | { kind: 'literal'; value: unknown }
  | { kind: 'token'; id: string; fallback: unknown }
  | { kind: 'hostProp'; prop: string; fallback: unknown };

export type VariantPin =
  | { kind: 'on'; active: boolean }
  | { kind: 'state'; state: string };

export type MountParamSpec = {
  name: string;
  bind?: string;
  paramType: string;
  default?: unknown;
  constraints?: Record<string, unknown>;
};

export type MountVariantSpec = {
  name: string;
  states?: string[];
  initial?: string;
};

/**
 * Per-component sizing rule produced by the mounted component's engine so the host sizes its
 * backing buffer without distortion and without engine-specific branching in the designer.
 */
export type MountSizing =
  | { mode: 'responsive'; minWidth?: number; minHeight?: number }
  | { mode: 'fixedAspect'; aspect: number; fit?: 'contain' | 'cover' }
  | { mode: 'fixedSize'; width: number; height: number; fit?: 'contain' | 'cover' };

export type MountInterface = {
  targetId: string;
  componentName: string;
  sizing?: MountSizing;
  params?: MountParamSpec[];
  variants?: MountVariantSpec[];
  scenes?: string[];
};

export type CompiledMountArtifact = {
  artifactKey: ArtifactKey;
  targetId: string;
  capabilities: EngineCapabilities;
  nodes?: RenderedNode[];
  payload: unknown;
  interface: MountInterface;
  tokenMatrix?: Record<string, Record<string, unknown>>;
  diagnostics?: unknown[];
  error?: string;
  readOnly?: boolean;
};

export type ControlRollMode = 'sweet_only' | 'explore15' | 'full_range';

export type ControlSceneTransition = {
  durationSecs?: number;
  curve?: string;
  mode?: string;
};

export type ControlSurface = {
  width: number;
  height: number;
  backingScale?: number;
  mmPerPx?: number | null;
};

/** 1:1 mirror of `dotwork_schema::control::Control` — single canonical control vocabulary across Studio & Player. */
export type MountControl =
  | { kind: 'param'; id: string; value: unknown }
  | { kind: 'clearParam'; id: string }
  | { kind: 'role'; role: string; colour: string }
  | { kind: 'slot'; id: string; value: unknown }
  | { kind: 'scene'; id: string; request?: ControlSceneTransition }
  | { kind: 'states'; pins: Array<[string, string]> }
  | { kind: 'cue'; id: string }
  | { kind: 'driver'; id: string; value: number }
  | { kind: 'roll'; seed?: string | null; mode?: ControlRollMode }
  | { kind: 'playing'; playing: boolean }
  | { kind: 'calm'; calm: boolean }
  | { kind: 'surface'; surface: ControlSurface };

export const MOUNT_CONTROL_KINDS: readonly MountControl['kind'][] = [
  'param',
  'clearParam',
  'role',
  'slot',
  'scene',
  'states',
  'cue',
  'driver',
  'roll',
  'playing',
  'calm',
  'surface',
] as const;

export type EngineCompileOutput = {
  targetId: string;
  capabilities: EngineCapabilities;
  nodes: RenderedNode[];
  payload: unknown;
  mountedArtifacts?: Record<string, CompiledMountArtifact>;
};

// ── Pluggable Render Engine Registry ────────────────────────────────────────

export type EngineAiFixError = {
  moduleName: string;
  phase: string;
  message: string;
  file?: string;
  line?: number;
  column?: number;
  stack?: string;
};

export type RenderEngineHostContext = {
  /** Shared registry so host engines (like `html`) can mount child target engines (`dotwork/skin`, etc.). */
  registry: RenderEngineRegistry;
  /** Optional shared cross-engine live signal/driver bus (`scroll`, `pointer`, `audio.bass`, etc.). */
  signals?: SignalBus;
  /** Optional initial payload (target-specific IR: HtmlCssOutput, Skin, BookDocument, or custom JSON). */
  initialPayload?: unknown;
  /** Optional target-defined module identifier when opening a root module-backed project. */
  moduleId?: string;
  /** Optional persisted engine snapshot to hydrate synchronously on root host creation. */
  initialSnapshot?: unknown;
  /**
   * Optional host callback invoked when the user clicks "Fix with AI" on a guarded engine fault
   * overlay (wired centrally by Studio so both initial loads and HMR reloads get 1-click AI recovery).
   */
  onRequestAiFix?: (error: EngineAiFixError) => void;
  /** Optional mount metadata when created as a nested cross-target child inside another engine. */
  mount?: {
    /** Per-instance virtual ID (`MountedTarget.virtId`) unique across duplicate mounts. */
    instanceVirtId?: string;
    artifactKey?: ArtifactKey;
    componentName: string;
    sourceFile: string;
    params?: Record<string, unknown>;
    bindings?: Record<string, BindingSource>;
    pins?: Record<string, VariantPin>;
    variants?: Record<string, boolean>;
    compiledPayload?: unknown;
    interface?: MountInterface;
    tokenMatrix?: Record<string, Record<string, unknown>>;
    transparent?: boolean;
    clockPolicy?: 'poster' | 'live';
  };
};

export type SynthesisProgressEvent = {
  runId: string;
  targetId: string;
  styleId: string;
  styleLabel: string;
  stepIndex: number;
  totalSteps: number;
  steps: string[];
  label: string;
  detail?: string | null;
  fraction: number;
  previewDataUrl?: string | null;
};

export type EngineSynthesisStyle = {
  id: string;
  label: string;
  target: string;
  badge: string;
  description: string;
  recommended: boolean;
};

export interface EngineSynthesisHost {
  reportProgress: (event: SynthesisProgressEvent) => void;
  vision?: (op: 'cutout' | 'decompose', imageBase64: string) => Promise<unknown>;
  aiVisionJson?: (systemPrompt: string, userPrompt: string, imagesBase64: string[]) => Promise<unknown>;
  writePc?: (path: string, content: string) => Promise<void>;
}

/**
 * Strongly-typed, engine-owned Paperclip structured style schema provider (e.g. HTML Lego-block
 * Layout / Spacing / Typography / Fill sections). Registered on `RenderEnginePlugin.pcStyleSchema`
 * so Studio remains 100% engine-agnostic and never branches on engine-specific style prefixes.
 */
export interface EnginePcStyleSchema {
  /** Returns true when `controlId` is owned by this engine's structured style schema. */
  ownsControl: (controlId: string) => boolean;
  /** Build structured style sections for an inspected Paperclip element node. */
  buildSections: (args: {
    node: PcInspectedNode | PcEvaluatedNode;
    iface: PcGraphInterface | null;
    tokenSwatches: InspectorTokenSwatch[];
    /** Live computed node state from the active StageHost (CSS cascade, layout, active playhead). */
    computed?: ComputedNodeState | null;
  }) => InspectorSection[];
  /** Translate a structured style control edit into canonical Paperclip AST mutation ops. */
  buildMutations: (
    controlId: string,
    value: InspectorControlValue,
    ctx: {
      elementId: string;
      node?: PcInspectedNode | PcEvaluatedNode | null;
      iface?: PcGraphInterface | null;
      variantCombo?: string[];
    },
  ) => PcMutationOp[];
  /** Translate a provenance reset click on a structured style control into AST mutation ops. */
  buildResetMutations: (
    controlId: string,
    ctx: {
      elementId: string;
      node?: PcInspectedNode | PcEvaluatedNode | null;
      iface?: PcGraphInterface | null;
      variantCombo?: string[];
    },
  ) => PcMutationOp[];
}

export type SelectionManipulatorContext = {
  entityId: string;
  entityLabel: string;
  box: Box;
  stageSize: Size;
  zoom: number;
  inspectorSections: readonly InspectorSection[];
  pcInterface?: PcGraphInterface | null;
  pcTree?: PcLayerTree | null;
  /** Latest engine-emitted bounding rects in surface world coordinates (for sibling reorder & spatial snapping). */
  rects?: Record<string, Box>;
};

export type SelectionGesturePhase = 'start' | 'move' | 'end' | 'cancel';

export type SelectionTransformGesture =
  | {
      kind: 'move';
      dxScreen: number;
      dyScreen: number;
      phase: SelectionGesturePhase;
      startBox: Box;
      coalesceKey: string;
    }
  | {
      kind: 'resizeBox';
      nextBox: Box;
      phase: SelectionGesturePhase;
    }
  | {
      kind: 'scale';
      scaleRatio: number;
      phase: SelectionGesturePhase;
      startBox: Box;
      coalesceKey: string;
    }
  | {
      kind: 'rotate';
      /** Cumulative clockwise angle delta in degrees since gesture start. */
      deltaDeg: number;
      phase: SelectionGesturePhase;
      startBox: Box;
      coalesceKey: string;
    }
  | {
      kind: 'nudge';
      /** World CSS pixel delta (preferred; `1px` or `10px` with Shift). */
      dxPx?: number;
      dyPx?: number;
      /** Normalized fraction of `stageSize` (`dxPx / stageSize.width`). */
      dxNorm: number;
      dyNorm: number;
      scopeBox?: Box;
    };

export type SelectionTransformPlan =
  | { kind: 'pcMutate'; ops: PcMutationOp[]; label: string }
  | {
      kind: 'controls';
      updates: Array<{
        targetId: string;
        controlId: string;
        value: InspectorControlValue;
        coalesceKey?: string;
      }>;
    };

export type EngineFrameHeader = {
  id: string;
  label: string;
  box: Box;
  selected: boolean;
  /** Optional native raster pixel dimensions (e.g. `@3x` Retina preview PNG) for pixel-level zoom & grid pitch. */
  pixelWidth?: number;
  pixelHeight?: number;
};

/**
 * Engine-owned direct canvas manipulation bridge (move, resize, scale, nudge, and artboard frame
 * headers). Keeps Studio's `Stage` 100% free of engine-specific control IDs (`entity.x/y/size`)
 * and HTML `@frame` regexes (`frame:N` / `setFrameBounds`).
 */
export interface EngineSelectionManipulator {
  describeSelection: (ctx: SelectionManipulatorContext) => {
    canMove: boolean;
    canResizeBox: boolean;
    canScale: boolean;
    canRotate?: boolean;
    /** Optional current rotation angle (degrees) for rendering an oriented selection box (OBB). */
    rotationDeg?: number;
  };
  planTransform: (
    gesture: SelectionTransformGesture,
    ctx: SelectionManipulatorContext,
  ) => SelectionTransformPlan | null;
  buildFrameHeaders?: (args: {
    rects: Record<string, Box>;
    pcInterface?: PcGraphInterface | null;
    pcTree?: PcLayerTree | null;
    selectedEntityId: string | null;
  }) => EngineFrameHeader[];
  planFrameHeaderMove?: (args: {
    frameId: string;
    nextBox: Box;
    label: string;
    pcInterface?: PcGraphInterface | null;
    pcTree?: PcLayerTree | null;
  }) => SelectionTransformPlan | null;
}

export interface RenderEnginePlugin {
  readonly targetId: string;
  readonly capabilities: EngineCapabilities;
  /** Optional engine-owned inspector adapter for document-backed targets. */
  readonly inspectorAdapter?: InspectorAdapter<unknown>;
  /** Optional engine-owned structured Paperclip style schema (e.g. Layout/Spacing/Fill blocks). */
  readonly pcStyleSchema?: EnginePcStyleSchema;
  /** Optional engine-owned direct canvas manipulation & frame header provider. */
  readonly selectionManipulator?: EngineSelectionManipulator;
  /** Optional starter `.pc` template builder invoked when Studio creates a new page for this target. */
  readonly buildStarterPage?: (componentName: string) => string;
  /** Declarative canvas toolbar tools contributed by this engine (rendered agnostically by Studio). */
  readonly canvasTools?: readonly CanvasToolSpec[];
  /**
   * Optional pure translator turning a completed canvas tool gesture (in active scope normalized
   * `[0..1, 0..1]` coordinates) into Paperclip AST mutation ops for the active scope's `.pc` file.
   */
  buildToolGestureOps?: (
    gesture: CanvasToolGesture,
    context: {
      targetId: string;
      parentId: string;
      sceneIndex?: number;
      scopeLabel?: string;
    },
  ) => CanvasToolCommitPlan | null;
  /** Declarative drop actions for media dropped onto a canvas running this engine. */
  dropActions?: (kind: DropSourceKind) => DropActionSpec[];
  /** Declarative production export / code preview formats surfaced in Studio's Code/Export drawer. */
  readonly exportFormats?: readonly EngineExportFormat[];
  /** Optional engine-owned media synthesis flywheel (for vibe-coded custom JS/TS engines). */
  readonly synthesis?: {
    suggestStyles?: (sources: Array<{ filename: string; mediaType: string }>) => EngineSynthesisStyle[];
    synthesize?: (
      req: { styleId: string; title: string; artDirection?: string | null; sources: unknown[] },
      host: EngineSynthesisHost,
    ) => Promise<void>;
  };
  createHost: (ctx: RenderEngineHostContext) => StageHost;
  /**
   * Optional pure payload descriptor invoked by hosts after compiling a `.pc` file for this engine.
   * Lets an engine expose its own document payload, suggested look preset, and edit route without
   * hardcoding engine-specific payload parsing inside Studio.
   */
  describeCompiledPayload?: (
    payload: unknown,
    pcPath: string,
  ) => {
    document?: unknown;
    suggestedLook?: string;
    routePath?: string | null;
  } | null;
  /** Optional bounded, lease-based component thumbnail / focused-hover preview provider. */
  createPreviewProvider?: (ctx: { registry: RenderEngineRegistry }) => ComponentPreviewProvider;
}

/** Validate that an engine plugin's declared capabilities match its implemented facets. */
export function validateEnginePluginCapabilities(
  plugin: RenderEnginePlugin,
  host?: StageHost | null,
): string[] {
  const issues: string[] = [];
  if (!plugin.targetId.trim()) {
    issues.push('Plugin targetId must be non-empty.');
  }
  if (plugin.capabilities.targetId !== plugin.targetId) {
    issues.push(
      `Plugin targetId "${plugin.targetId}" does not match capabilities.targetId "${plugin.capabilities.targetId}".`,
    );
  }
  if (plugin.capabilities.previewPolicy && !plugin.createPreviewProvider) {
    issues.push(
      `Plugin "${plugin.targetId}" declares previewPolicy without implementing createPreviewProvider().`,
    );
  }
  if (host && plugin.capabilities.interaction) {
    const ic = plugin.capabilities.interaction;
    if (ic.hitTest && !host.interaction?.hitTest) {
      issues.push(
        `Plugin "${plugin.targetId}" declares interaction.hitTest=true but host.interaction.hitTest is missing.`,
      );
    }
    if (ic.dropPlacements.length > 0 && !host.interaction?.resolveDropTargets) {
      issues.push(
        `Plugin "${plugin.targetId}" declares dropPlacements (${ic.dropPlacements.join(', ')}) but host.interaction.resolveDropTargets is missing.`,
      );
    }
    if (ic.measurements.length > 0 && !host.interaction?.measure) {
      issues.push(
        `Plugin "${plugin.targetId}" declares measurements (${ic.measurements.join(', ')}) but host.interaction.measure is missing.`,
      );
    }
  }
  return issues;
}

export class RenderEngineRegistry {
  private readonly plugins = new Map<string, RenderEnginePlugin>();

  register(plugin: RenderEnginePlugin): this {
    this.plugins.set(plugin.targetId, plugin);
    return this;
  }

  get(targetId: string): RenderEnginePlugin | undefined {
    return this.plugins.get(targetId);
  }

  has(targetId: string): boolean {
    return this.plugins.has(targetId);
  }

  list(): RenderEnginePlugin[] {
    return Array.from(this.plugins.values());
  }

  capabilities(): EngineCapabilities[] {
    return this.list().map((p) => p.capabilities);
  }

  createHost(
    targetId: string,
    opts?: Omit<RenderEngineHostContext, 'registry'>,
  ): StageHost | null {
    const plugin = this.plugins.get(targetId);
    if (!plugin) return null;
    return plugin.createHost({
      registry: this,
      signals: opts?.signals,
      initialPayload: opts?.initialPayload,
      mount: opts?.mount,
    });
  }
}
