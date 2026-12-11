// Engine-neutral serializable wire contract between any consumer (Production App OR Dotwork Studio)
// and any encapsulated rendering host (Particle Main/Worker StageHost OR Rust Render Board Host).
//
// Clean capability split:
//   - StageHost: strictly production-pure playback, scenes, cues, drivers, and output capture.
//   - AuthoringHost (optional `host.authoring`): studio-only authoring (params, locks, roll,
//     candidates, undo/redo, source slot read, bundle export, multi-canvas board management).

import type { Box } from './geom.ts';
import type {
  AuthoringEdit,
  CapturedFrameResult,
  CompiledMountArtifact,
  ComputedFidelity,
  ComputedNodeState,
  DropSourceKind,
  EngineExportResult,
  GizmoSpec,
  InstanceRect,
  MountControl,
  NodeRect,
  RenderedNode,
} from './engine.ts';
import type { StageInteractionHost } from './interaction.ts';
import type { PcMutationOp } from './paperclip.ts';

export type BookEntity = Record<string, unknown>;

export type BookHold = {
  at?: [number, number];
  size?: number;
  on?: string;
  children?: Record<string, BookHold>;
  palette?: Record<string, unknown> | string[];
  [key: string]: unknown;
};

export type BookScene = {
  name?: string;
  holds?: Record<string, BookHold>;
  [key: string]: unknown;
};

export type BookBackplate = {
  id: string;
  label?: string;
  role?: string;
  imageUrl?: string;
  color?: string;
  /** Pre-decoded RGBA8 pixels (length = width * height * 4) for instant WebGL upload in Worker or Main host. */
  pixels?: Uint8Array;
  width?: number;
  height?: number;
  depth: number;
  size: number;
  parallax?: [number, number];
  parallaxDuration?: number;
  drift?: [number, number];
  wrap?: boolean;
  opacity?: number;
  visible?: boolean;
  bbox?: [number, number, number, number];
};

export type BookDriverTarget =
  | {
      kind: 'look';
      key: string;
      from: number;
      to: number;
      curve?: 'linear' | 'smooth' | 'easeIn' | 'easeOut';
    }
  | {
      kind: 'entity';
      entityId: string;
      prop: 'x' | 'y' | 'z' | 'scale' | 'opacity';
      from: number;
      to: number;
      curve?: 'linear' | 'smooth' | 'easeIn' | 'easeOut';
    }
  | {
      kind: 'time';
      maxTicks?: number;
    };

export type BookDriverSpec = {
  label?: string;
  kind?: 'number' | 'boolean';
  default?: number;
  min?: number;
  max?: number;
  bindings?: BookDriverTarget[];
};

export type BookCue = {
  label?: string;
  /** Optional scene target (name or 0-based index) to transition into. */
  scene?: string | number;
  /** Optional partial hold overrides applied smoothly via `book.state()` + `show.tap()`. */
  holds?: Record<string, Partial<BookHold>>;
  /** Optional base scene name or index when applying a partial `holds` patch (defaults to current scene). */
  after?: string | number;
  /** Optional named transition manner (from `book.changes`) or duration override. */
  manner?: string;
  durationSecs?: number;
  /** Optional look overrides applied when this cue fires. */
  look?: Record<string, unknown>;
};

export type BookEntityDescriptor = {
  /** Canonical Paperclip `@id` / entity key. */
  id: string;
  /** Human-readable spoken/display label. */
  label: string;
  /** Named painting sub-parts (e.g. `["body", "left_wing", "right_wing"]`). */
  parts: string[];
  /** Authored form names on this entity. */
  forms: string[];
  /** Scene names where this entity appears. */
  scenes: string[];
};

export type BookInterfaceSnapshot = {
  title: string;
  entities: BookEntityDescriptor[];
  scenes: { id: string; index: number; label: string; entityIds: string[] }[];
  manners: string[];
  knobs: { id: string; label: string; group: 'look'; min: number; max: number; value: number }[];
  drivers: { id: string; label: string; value: number; min: number; max: number; bindings: BookDriverTarget[] }[];
  cues: { id: string; label: string; scene?: string | number; manner?: string }[];
};

export type BookDocument = {
  name?: string;
  palette?: Record<string, unknown>;
  entities: Record<string, BookEntity>;
  scenes: BookScene[];
  backplates?: BookBackplate[];
  cues?: Record<string, BookCue>;
  drivers?: Record<string, BookDriverSpec>;
  [key: string]: unknown;
};

export type StyleKnobs = {
  density: number;
  fat: number;
  soft: number;
  glow: number;
  vivid: number;
  flow: number;
};

export const DEFAULT_STYLE_KNOBS: StyleKnobs = {
  density: 1,
  fat: 1,
  soft: 1,
  glow: 1,
  vivid: 1,
  flow: 1,
};

export type RenderStyle = {
  look: string;
  knobs: StyleKnobs;
  overrides?: Record<string, unknown>;
};

export type Swatch = {
  hex: string;
  name?: string;
  entities: string[];
};

export type RenderedEntity = {
  id: string;
  name: string;
  color: string;
  dots: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  bodyShape: string | null;
  at: [number, number];
  size: number;
  isBackdrop: boolean;
  renderMode?: 'plane' | 'particles' | 'primitive';
  role?: string;
  depth?: number;
  /** Normalized bounding box [0..1] in stage space. */
  normRect: Box;
};

export type SurfaceId = string;

export type SurfaceViewport = {
  width: number;
  height: number;
  dpr: number;
};

/** Pure editor viewport metadata — owned by the Studio board, never inside engine documents or bundles. */
export type BoardFrame = {
  id: SurfaceId;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  variantId?: string | null;
};

export type RollMode = 'sweet_only' | 'explore15' | 'full_range';

export type ExploreRequest = {
  count: number;
  mode: RollMode;
  commit: boolean;
  groupId?: string | null;
};

export type PlaytestSceneItem = {
  id: string;
  label: string;
  custom?: boolean;
};

export type PlaytestCueItem = {
  id: string;
  label: string;
  active?: boolean;
};

export type PlaytestDriverItem = {
  id: string;
  label: string;
  value: number;
};

export type VariantPatchItem = {
  paramId: string;
  label: string;
  valueText: string;
};

export type PlaytestCandidatePatchItem = VariantPatchItem;

export type VariantLifecycle = 'builtIn' | 'saved' | 'ephemeral';

export type VariantKind = 'exclusive' | 'flag';

export type VariantItem = {
  id: string;
  label: string;
  lifecycle: VariantLifecycle;
  /** `'exclusive'` (mutually exclusive group/scene, default) or `'flag'` (stackable boolean variant). */
  kind?: VariantKind;
  /** Optional exclusive group name (e.g. `'mood'` for `variant mood = calm | storm`). */
  group?: string | null;
  /** Optional human-readable trigger labels (e.g. `[':hover', 'dark']`). */
  triggers?: string[];
  active?: boolean;
  modified?: boolean;
  exploredOutsideSweet?: boolean;
  thumbnailUrl?: string | null;
  patches?: VariantPatchItem[];
};

/** A defined multi-variant combination (e.g. `Hover + Dark`) carrying combo-specific overrides. */
export type VariantComboItem = {
  /** Canonical sorted combo key (e.g. `"take-1+take-2"`). */
  id: string;
  /** Member variant IDs included in this combination. */
  variantIds: string[];
  /** Human-readable combo label (e.g. `"Hover + Dark"`). */
  label: string;
  /** Number of controls/params specifically overridden for this combination. */
  overrideCount: number;
  /** True when the active checked variants match this exact combination. */
  active?: boolean;
};

export type PlaytestCandidateItem = {
  id: string;
  label: string;
  active?: boolean;
  exploredOutsideSweet?: boolean;
  patches?: PlaytestCandidatePatchItem[];
};

export type LayerNodeKind =
  | 'pass'
  | 'input'
  | 'mask'
  | 'state'
  | 'entity'
  | 'plane'
  | 'component'
  | 'instance'
  | 'slot'
  | 'insert'
  | 'scene'
  | 'element'
  | 'text';
export type CanvasLayerKind = LayerNodeKind;

/** Unified engine-emitted or Paperclip AST node inside the Layers tree. */
export type LayerNode = {
  id: string;
  /** Stable virtual ID for Paperclip AST layers (e.g. `{instanceId}.{slotId}` for Instance Insert rows). */
  virtId?: string;
  /** Underlying AST `source_id` when projected from a `.pc` document. */
  sourceId?: string;
  parentId?: string | null;
  name: string;
  kind: LayerNodeKind;
  badge?: string | null;
  /** Secondary muted type label (e.g. root tag on Component, component name on Instance, tag on Element). */
  tagType?: string | null;
  /** For `scene` layers: zero-based scene index within the active Book/Skin. */
  sceneIndex?: number | null;
  /** For `instance` layers: defining component name (powers "Go to Main" & "Detach Instance"). */
  componentRef?: string | null;
  /** For `instance` layers: defining component's AST `source_id`. */
  componentSourceId?: string | null;
  /** For `insert` layers: owning instance's canonical `virtId`. */
  instanceId?: string | null;
  /** For `slot` and `insert` layers: declared slot name (`children`, `header`, etc.). */
  slotName?: string | null;
  /** For `insert` layers: defining component's slot AST ID. */
  slotDefId?: string | null;
  /** For `insert` layers: slot lifecycle state (`filled | fallback | empty | unrendered`). */
  slotState?: 'filled' | 'fallback' | 'empty' | 'unrendered' | null;
  /** True when this node is a read-only rendered fallback preview inside an unfilled slot. */
  isFallbackPreview?: boolean;
  /** True when expansion halted here due to a component recursion cycle. */
  isCycle?: boolean;
  /** True when inside a Component definition (enables "Convert to Slot"). */
  inComponent?: boolean;
  /** True when a Component attaches a `script(...)`. */
  hasScript?: boolean;
  /** True when a Component is exported (`public component`). */
  isPublic?: boolean;
  color?: string | null;
  indent?: number;
  hasChildren?: boolean;
  hidden?: boolean;
  selected?: boolean;
  focused?: boolean;
  toggleable?: boolean;
  focusable?: boolean;
  deletable?: boolean;
  /** True when emitted dynamically by an asset-backed engine (not a `.pc` AST node yet). */
  virtual?: boolean;
  /** True when this virtual sub-layer currently has declarative `.pc` overrides applied. */
  modified?: boolean;
  /** Optional current rotation angle in degrees (used for oriented selection frames). */
  rotationDeg?: number;
  /** Optional universal on-canvas manipulation capability toggles for this layer. */
  transformCaps?: {
    canMove?: boolean;
    canResizeBox?: boolean;
    canScale?: boolean;
    canRotate?: boolean;
  };
  /** Optional target-agnostic structured metadata surfaced into AI `focus` context. */
  meta?: Record<string, unknown>;
  normRect?: Box;
};

export type CanvasLayerItem = LayerNode;

export type BoardCanvasItem = BoardFrame & {
  presetLabel?: string;
  /** Engine-emitted primitives inside this canvas (passes, input slots, state layers, entities). */
  layers?: LayerNode[];
};

export type SurfaceSpawnSource =
  | { kind: 'preset'; presetId?: string }
  | { kind: 'variant'; variantId: string }
  | { kind: 'duplicate'; sourceSurfaceId: SurfaceId };

export type SavedVariantSpec = {
  id: string;
  label: string;
  params: Record<string, unknown>;
  /** Sparse diff from base preset defaults used when combining multiple variants simultaneously. */
  delta?: Record<string, unknown>;
  layerStates?: Record<string, string>;
  presetId: string | null;
};

export type PersistedSurfaceSnapshot = {
  id: SurfaceId;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  studioDocJson: string;
  slotTexts: Record<string, string>;
  pinnedLayerStates: Record<string, string>;
  activeSample: string;
  sourceDataUrl: string | null;
  maskDataUrl: string | null;
  activeSceneIndex: number;
  /** Active combinable variant IDs currently checked on this canvas. */
  activeVariantIds?: string[];
};

export type PersistedBoardSnapshot = {
  engineId: string;
  moduleId: string;
  variantSeq: number;
  variants: SavedVariantSpec[];
  /** Multi-variant combination overrides keyed by canonical sorted `"id1+id2"` combo key. */
  comboOverrides?: Record<string, Record<string, unknown>>;
  transitionDurationSecs: number;
  transitionCurve: string;
  transitionByStateId?: Record<string, { durationSecs: number; curve: string }>;
  activeSurfaceId: SurfaceId;
  surfaces: PersistedSurfaceSnapshot[];
};

/** Universal production-pure playback state valid on every StageHost. */
export type PlaybackSnapshot = {
  calm: boolean;
  drivers: PlaytestDriverItem[];
  cues: PlaytestCueItem[];
  supportsResetSim: boolean;
};

/** Universal studio authoring state emitted by any host implementing AuthoringHost. */
export type AuthoringSnapshot = {
  surfaceId: SurfaceId;
  capabilities: {
    roll: boolean;
    sweep: boolean;
    cutout: boolean;
    exportBundle: boolean;
    saveVariant: boolean;
    multiSurface: boolean;
  };
  rollMode: RollMode;
  variants: VariantItem[];
  variantCombos?: VariantComboItem[];
  previewVariantId: string | null;
  layers: LayerNode[];
  canUndo: boolean;
  canRedo: boolean;
};

export type PlaytestTimelineMarker = {
  id: string;
  label: string;
  /** Marker start timestamp in seconds. */
  timeSeconds: number;
  /** Optional segment duration in seconds. */
  durationSeconds?: number;
  active?: boolean;
};

export type PlaytestKeyframe = {
  id: string;
  /** Owning layer/node ID matching Studio selection. */
  nodeId: string;
  timeSeconds: number;
  /** Animated property names keyed at this timestamp (e.g. `['x', 'y', 'scale']`). */
  properties: readonly string[];
  easing?: string;
};

export type PlaytestTimelineSnapshot = {
  /** Total duration of the scrubbable timeline in seconds. */
  durationSeconds: number;
  /** Current playback / scrub position in seconds. */
  currentTimeSeconds: number;
  /** Optional composition frame rate for optional frame readout. */
  fps?: number;
  /** Optional playback loop mode (`loop` | `pingpong` | `once`). */
  loopMode?: import('./engine.ts').TimelineLoopMode;
  /** Optional playback speed multiplier. */
  speed?: number;
  /** Optional named timeline markers rendered as clickable/editable ticks on the scrub bar. */
  markers?: PlaytestTimelineMarker[];
  /** Optional per-layer keyframe markers rendered on the editable Animation Bar. */
  keyframes?: PlaytestKeyframe[];
};

export type PlaytestStateSnapshot = {
  scenes: PlaytestSceneItem[];
  activeSceneIndex: number;
  cues: PlaytestCueItem[];
  drivers: PlaytestDriverItem[];
  calm: boolean;
  supportsCutout: boolean;
  supportsExportBundle: boolean;
  supportsRoll?: boolean;
  supportsSweep?: boolean;
  supportsSaveVariant?: boolean;
  supportsMultiSurface?: boolean;
  rollMode?: RollMode;
  variants?: VariantItem[];
  variantCombos?: VariantComboItem[];
  candidates: PlaytestCandidateItem[];
  previewCandidateId: string | null;
  /** Optional scrubbable timeline metadata for engines declaring `clockModel: 'scrubbable'`. */
  timeline?: PlaytestTimelineSnapshot | null;
};

export type BundleDestination = 'download' | 'embed';

/** Strictly production-pure playback, cue, driver, and output-capture commands. */
export type RendererCommand =
  | { kind: 'mount'; width: number; height: number; dpr: number }
  | { kind: 'resize'; width: number; height: number; dpr: number }
  | { kind: 'mountSurface'; surfaceId: SurfaceId; viewport: SurfaceViewport }
  | { kind: 'resizeSurface'; surfaceId: SurfaceId; viewport: SurfaceViewport }
  | { kind: 'unmountSurface'; surfaceId: SurfaceId }
  | { kind: 'setActiveSurface'; surfaceId: SurfaceId }
  | { kind: 'setBook'; book: BookDocument; sceneIndex?: number; style?: RenderStyle }
  | { kind: 'setScene'; sceneIndex: number }
  | { kind: 'setStyle'; style: RenderStyle }
  | { kind: 'setHighlight'; entityIds: string[] | null; mode?: 'dim' | 'isolate' }
  | { kind: 'setMode'; mode: 'design' | 'preview' }
  | { kind: 'setPlaying'; playing: boolean }
  | { kind: 'seek'; timeSeconds: number }
  | { kind: 'captureFrames'; requestId: string; times: number[] }
  | { kind: 'goToScene'; sceneIndex: number; durationSecs?: number; curve?: string; manner?: string }
  | {
      kind: 'transitionState';
      holds: Record<string, Partial<BookHold>>;
      after?: string | number;
      manner?: string;
      durationSecs?: number;
    }
  | { kind: 'goToVariant'; surfaceId?: SurfaceId; variantId: string; durationSecs?: number; curve?: string }
  | { kind: 'setControl'; controlId: string; value: InspectorControlValue }
  | { kind: 'fireCue'; cueId: string; payload?: Record<string, unknown> }
  | { kind: 'setDriver'; driver: string; value: number | boolean }
  | { kind: 'bindDriver'; driver: string; binding: BookDriverTarget; label?: string; defaultValue?: number }
  | { kind: 'clearDriverBindings'; driver: string }
  | { kind: 'setLookOverrides'; overrides: Record<string, unknown> | null }
  | { kind: 'setCalm'; calm: boolean }
  | { kind: 'resetSim' }
  | { kind: 'captureOutput'; requestId: string; format: 'png' }
  | { kind: 'applyControl'; control: MountControl }
  | { kind: 'updateMountedArtifacts'; artifacts: Record<string, CompiledMountArtifact> }
  | { kind: 'applyPayload'; payload: unknown }
  | { kind: 'applyPatches'; patches: unknown[]; fallbackPayload?: unknown }
  | {
      kind: 'setVariants';
      surfaceId?: SurfaceId;
      /** Optional component or entity scope (`virtId` / `sourceId` / `runtimeId`); omit for document-wide. */
      targetId?: string | null;
      variants: Record<string, boolean>;
    }
  | { kind: 'inspectNode'; nodeId: string; selectionRev?: number }
  | { kind: 'inspectNodes'; nodeIds: readonly string[]; selectionRev?: number }
  | { kind: 'selectTimeline'; timelineId: string }
  | { kind: 'dispose' };

/** Typed past-tense facts emitted by any StageHost (and its optional AuthoringHost). */
export type RendererFact =
  | {
      kind: 'bookLoaded';
      sceneIndex: number;
      entities: RenderedEntity[];
      rects: Record<string, Box>;
      palette: Swatch[];
      dotCount: number;
    }
  | { kind: 'loadProgress'; detail: string; value: number }
  | { kind: 'loadFailed'; message: string }
  | { kind: 'rectsUpdated'; rects: Record<string, Box> }
  | { kind: 'instanceRectsUpdated'; instanceRects: Record<string, InstanceRect[]> }
  | { kind: 'statsSampled'; fps: number; dotCount: number }
  | { kind: 'framesCaptured'; requestId: string; frames: string[] }
  | { kind: 'cueFired'; cueId: string; source: 'manual' | 'crossing' }
  | { kind: 'outputCaptured'; requestId: string; format: 'png'; dataUrl: string }
  | { kind: 'sourceSlotRead'; requestId: string; dataUrl: string }
  | { kind: 'bundleExported'; requestId: string; destination: BundleDestination; bundleJson: string }
  | { kind: 'exportFailed'; requestId: string; message: string }
  | { kind: 'playbackSynced'; playback: PlaybackSnapshot }
  | { kind: 'authoringSynced'; authoring: AuthoringSnapshot }
  | { kind: 'playtestSynced'; playtest: PlaytestStateSnapshot }
  | { kind: 'inspectorUpdated'; sections: InspectorSection[] }
  | { kind: 'layersSynced'; surfaceId: SurfaceId; layers: LayerNode[] }
  | { kind: 'boardSynced'; canvases: BoardCanvasItem[]; activeCanvasId: string }
  | { kind: 'boardStateSnapshotted'; snapshot: PersistedBoardSnapshot }
  | { kind: 'historySynced'; canUndo: boolean; canRedo: boolean }
  | { kind: 'nodeRectsUpdated'; rects: Record<string, NodeRect> }
  | { kind: 'computedUpdated'; state: ComputedNodeState }
  | { kind: 'computedBatchUpdated'; byNodeId: Record<string, ComputedNodeState>; selectionRev?: number }
  | { kind: 'nodesSynced'; nodes: RenderedNode[] }
  | { kind: 'gizmosUpdated'; nodeId: string; gizmos: GizmoSpec[] }
  | { kind: 'editsEmitted'; edits: AuthoringEdit[] }
  | { kind: 'pcMutationRequested'; ops: PcMutationOp[]; label?: string };

/**
 * Optional studio-only authoring capability implemented symmetrically by RenderHost, ParticleHost,
 * HtmlStageHost, and future target engines. Engine-specific facets (generative roll/sweep, media
 * slots, multi-canvas board ops, canvas vs container mounting) are optional so hosts only
 * implement what they genuinely support — zero empty no-op stubs.
 */
export type AuthoringHost = {
  undo?: () => void;
  redo?: () => void;
  setControl?: (controlId: string, value: InspectorControlValue, targetEntityId?: string | null) => void;
  /**
   * Fast-lane synchronous live preview of a Paperclip prop/arg/style edit directly on the
   * active live surface (0ms, in-process, before async AST persistence commits). Returns true
   * when handled live in-place.
   */
  previewControl?: (
    controlId: string,
    value: InspectorControlValue,
    targetEntityId?: string | null,
  ) => boolean;
  /** Clear any transient live-preview override after authoritative compiled state reconciles. */
  clearPreviewControl?: (controlId?: string, targetEntityId?: string | null) => void;
  /** Toggle temporary empty-container / empty-slot drop-zone inflation during canvas drag-and-drop. */
  setDragInflation?: (active: boolean) => void;
  setParam?: (paramId: string, value: unknown) => void;
  applyPreset?: (presetId: string) => void;
  rollParams?: (mode?: RollMode, groupId?: string | null) => void;
  toggleParamLock?: (paramId: string, locked: boolean) => void;
  setLayerState?: (layerId: string, stateId: string) => void;
  setSlotText?: (slot: string, text: string) => void;
  setDemoSample?: (sampleId: string) => void;
  setSlotAsset?: (slot: string, dataUrl: string, mime?: string) => void;
  readSourceSlot?: (requestId: string) => void;
  sweepCandidates?: (count?: number, explore?: boolean, mode?: RollMode) => void;
  previewCandidate?: (candidateId: string | null) => void;
  morphCandidates?: (fromId: string, toId: string, t: number) => void;
  applyCandidate?: (candidateId: string, subset?: string[]) => void;
  saveCurrentVariant?: (label?: string) => void;
  promoteCandidate?: (candidateId: string, label?: string) => void;
  renameVariant?: (variantId: string, label: string) => void;
  removeVariant?: (variantId: string) => void;
  removeVariantCombo?: (comboId: string) => void;
  exportBundle?: (requestId: string, destination: BundleDestination) => void;
  spawnSurface?: (surfaceId: SurfaceId, source?: SurfaceSpawnSource) => void;
  hydrateSnapshot?: (snapshot: PersistedBoardSnapshot) => void;
  addCanvas?: (presetId?: string) => void;
  duplicateCanvas?: (canvasId: string) => void;
  removeCanvas?: (canvasId: string) => void;
  selectCanvas?: (canvasId: string) => void;
  moveCanvas?: (canvasId: string, x: number, y: number) => void;
  toggleCanvasLayer?: (canvasId: string, layerId: string) => void;
  activateCanvasLayer?: (canvasId: string, layerId: string) => void;
  attachCanvasElement?: (canvasId: string, canvas: HTMLCanvasElement | null) => void;
  /** Generalized container mount for any engine (HTML/CSS Shadow DOM, GPU canvas, SVG, custom). */
  attachSurfaceElement?: (surfaceId: SurfaceId, container: HTMLElement | null) => void;
  /** Declarative gizmos for the currently selected node (rendered by unified ToolsLayer). */
  getGizmos?: (nodeId: string) => GizmoSpec[];
  /** Forward active canvas-tool pointer gestures (`paint`, `text`, `spawn`, etc.) into the engine. */
  onToolPointer?: (event: {
    phase: 'down' | 'move' | 'up';
    toolId: string;
    x: number;
    y: number;
    shiftKey?: boolean;
    altKey?: boolean;
  }) => void;
  /** Export a compiled production artifact or code preview for an engine-declared `exportFormat`. */
  exportArtifact?: (
    formatId: string,
  ) => EngineExportResult | Promise<EngineExportResult | null> | null;
  /** Handle an engine-declared `dropAction` on a dropped media or asset source. */
  onDropAction?: (
    actionId: string,
    source: {
      id: string;
      kind: DropSourceKind;
      filename: string;
      url?: string;
      dataUrl?: string;
      text?: string;
      bytes?: Uint8Array;
      mimeType?: string;
      palette?: string[];
    },
  ) => void | Promise<void>;
};

export type PointerSamplePhase = 'began' | 'moved' | 'ended' | 'cancelled';

/** Coalesced high-frequency pointer/stylus sample (supports 240 Hz Apple Pencil & trackpads). */
export type PointerSample = {
  x: number;
  y: number;
  pressure: number;
  tiltX: number;
  tiltY: number;
  velocity: number;
  phase: PointerSamplePhase;
  timestampMs?: number;
};

export type StageHost = {
  send: (command: RendererCommand) => void;
  subscribe: (listener: (fact: RendererFact) => void) => () => void;
  dispose: () => void;
  /** Unified lean StageHost methods (preferred over legacy `RendererCommand` / `AuthoringHost`). */
  applyDocument?: (doc: unknown) => void;
  setControl?: (
    controlId: string,
    value: InspectorControlValue,
    opts?: { preview?: boolean; targetId?: string | null },
  ) => void;
  invokeAction?: (actionId: string, payload?: Record<string, unknown>) => void | Promise<unknown>;
  /** Push coalesced pointer/stylus samples (gated by Studio's active tool) into interactive/portable-gpu engines. */
  pushPointerSamples?: (samples: readonly PointerSample[]) => void;
  /** Engine-owned frame capture for AI Live Eyes, thumbnails, filmstrips, and media export. */
  captureFrame?: (opts?: {
    width?: number;
    height?: number;
    time?: number;
    format?: 'png' | 'webp' | 'svg';
  }) => Promise<CapturedFrameResult | null>;
  /** Optional per-node capability refinement for Studio's Morphing Control Bar. */
  describeNodeCapabilities?: (
    nodeId: string | null,
  ) => Partial<import('./engine.ts').NodeBarCapabilities> | null;
  /** Optional target-agnostic timeline edit hook (preview/commit single undo step). */
  applyTimelineEdit?: (command: import('./engine.ts').TimelineEditCommand) => void | Promise<void>;
  /** Optional authoring capability (present on studio-authorable hosts). */
  readonly authoring?: AuthoringHost;
  /** Optional target-agnostic visual interaction facet (hitTest, measure, drop targets, live overlays). */
  readonly interaction?: StageInteractionHost;
};

// Engine-agnostic declarative inspector contract.
export type InspectorQuadValue = {
  top: number | string;
  right: number | string;
  bottom: number | string;
  left: number | string;
};

export type InspectorStylePresetAction = {
  kind: 'createStyle';
  name: string;
};

export type InspectorControlValue =
  | number
  | string
  | boolean
  | [number, number]
  | InspectorQuadValue
  | InspectorStylePresetAction;

export type InspectorProvenanceLayerSummary = {
  value: string;
  rawExpr?: string | null;
  tokenRef?: string | null;
  tokenMode?: string | null;
  originKind:
    | 'platformDefault'
    | 'ancestorInherited'
    | 'slotAmbient'
    | 'mixin'
    | 'inheritedComponentStyle'
    | 'baseStyle'
    | 'variantStyle'
    | 'override'
    | 'runtimeAnimated'
    | 'runtimeHostOverride'
    | 'other';
  originLabel: string;
  /** Short basename for compact display (e.g. `badge.pc`). */
  sourceFile?: string | null;
  /** Full workspace-relative `.pc` path for 1-click jump-to-source (e.g. `components/badge.pc`). */
  sourcePath?: string | null;
  /** Optional declaring component name for jump-to-source targeting. */
  sourceComponent?: string | null;
  overridePath?: string[] | null;
  status: 'active' | 'shadowed' | 'partiallyShadowed' | 'bridgedInherit';
  shadowedReason?: string | null;
  causedByLabel?: string | null;
  layerMode?: 'replace' | 'wrap';
  important?: boolean;
  fidelity?: ComputedFidelity | 'authored';
  resettable?: boolean;
};

export type InspectorProvenanceInactiveSummary = {
  conditionLabel: string;
  value: string;
  tokenRef?: string | null;
  variantNames?: string[];
};

export type InspectorControlProvenance = {
  label: string;
  kind: 'token' | 'variant' | 'mixin' | 'override' | 'prop' | 'default' | 'computed' | 'inherited' | 'animated';
  resettable?: boolean;
  /** Canonical property key (`color`, `padding-left`, `font-size`, etc.) for provenance popover header. */
  propKey?: string;
  /** Live rendered value when different from authored (e.g. `192px` for `50%`, or clamped `320px`). */
  renderedValue?: string | null;
  /** Honest fidelity badge (`'live-dom'`, `'live-simulator'`, `'live-device'`, `'live-gpu'`, `'baseline'`, `'authored'`). */
  fidelity?: ComputedFidelity | 'authored';
  /** Full ordered provenance stack (lowest -> highest precedence) for the Provenance Popover. */
  layers?: InspectorProvenanceLayerSummary[];
  /** Dormant assignments (inactive variants, modes, `select(...)` platform branches, pseudo-states). */
  inactive?: InspectorProvenanceInactiveSummary[];
  /** Present when a sibling constraint (`max-width`, `min-height`) clamps the authored value. */
  clamped?: { authored: string; rendered: string; byProp: string } | null;
  /** Pure static layout no-op hint (e.g. `gap` on `display: block`). */
  ineffective?: { code: string; message: string; suggestedFix?: string | null } | null;
  /** Exact fallback value that will take over when resetting the winning layer. */
  resetPreviewValue?: string | null;
};

export type InspectorControlDiagnostic = {
  severity: 'error' | 'warning';
  code?: string;
  message: string;
  hint?: string | null;
};

export type TokenValueType =
  | 'color'
  | 'spacing'
  | 'radius'
  | 'length'
  | 'typography'
  | 'fontFamily'
  | 'duration'
  | 'angle'
  | 'shadow'
  | 'number'
  | 'keyword'
  | 'string';

export type InspectorTokenSwatch = {
  /** Human-readable token name (e.g. `theme.coral`, `theme.space03`). */
  name: string;
  /** Resolved CSS/display value (e.g. `#e8846b`, `8px`). */
  value: string;
  /** Symbolic Paperclip reference written when clicked (e.g. `var(theme.coral)`). */
  ref: string;
  /** Primary inferred token value type for visual preview & filtering. */
  valueType?: TokenValueType;
  /** Short basename of the token's declaring file (e.g. `tokens.pc`). */
  sourceFile?: string;
};

export type InspectorControlSpec = (
  | {
      kind: 'slider';
      id: string;
      label: string;
      value: number;
      defaultValue?: number;
      min: number;
      max: number;
      step: number;
      unit?: string;
      sweetRange?: [number, number];
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      livePreview?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'number';
      id: string;
      label: string;
      /** Compact scrubbable prefix badge inside the box (`W`, `H`, `Gap`, `R`). */
      prefix?: string;
      value: number | string;
      defaultValue?: number | string;
      min?: number;
      max?: number;
      step?: number;
      unit?: string;
      /** Optional selectable unit options (`['px', '%', 'rem', 'auto']`). */
      units?: string[];
      placeholder?: string;
      /** Consecutive controls sharing a `rowGroup` pair horizontally in an `InspectorPairedGrid`. */
      rowGroup?: string;
      /** Compatible design tokens offered via inline input autocomplete (`var(...)` binding). */
      tokenChips?: InspectorTokenSwatch[];
      /** Declarative expected value types for automatic type-inferred token autocomplete. */
      acceptedTokenTypes?: TokenValueType[];
      locked?: boolean;
      lockable?: boolean;
      livePreview?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'segmented';
      id: string;
      label: string;
      value: string;
      options: Array<{ value: string; label: string; title?: string }>;
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'vec2';
      id: string;
      label: string;
      value: [number, number];
      labels?: [string, string];
      min?: number;
      max?: number;
      step?: number;
      unit?: string;
      linkable?: boolean;
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      livePreview?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'quad';
      id: string;
      label: string;
      value: InspectorQuadValue;
      unit?: string;
      min?: number;
      max?: number;
      step?: number;
      /** Compatible design tokens offered via inline input autocomplete (`var(...)` binding). */
      tokenChips?: InspectorTokenSwatch[];
      /** Declarative expected value types for automatic type-inferred token autocomplete. */
      acceptedTokenTypes?: TokenValueType[];
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      livePreview?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'angle';
      id: string;
      label: string;
      value: number;
      step?: number;
      tokenChips?: InspectorTokenSwatch[];
      acceptedTokenTypes?: TokenValueType[];
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      livePreview?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'select';
      id: string;
      label: string;
      value: string;
      options: Array<{ value: string; label: string }>;
      /** Optional hint lifting this selector into the top primary slot of the inspector. */
      placement?: 'primary';
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'color';
      id: string;
      label: string;
      value: string;
      swatches?: string[];
      /** Live Paperclip color tokens from `theme.pc` (writing `var(...)` when selected). */
      tokenSwatches?: InspectorTokenSwatch[];
      /** When true, picking a token swatch emits its `var(...)` token ref instead of raw hex. */
      supportsTokenRef?: boolean;
      /** When true, the color picker exposes Solid | Gradient authoring (`linear`/`radial`/`conic`). */
      allowGradient?: boolean;
      /** When true, the color picker exposes a Glass tab (`glass(blur: ..., fallback: ...)`). */
      allowGlass?: boolean;
      /** Stream live 0ms preview updates while dragging inside the color/gradient picker. */
      livePreview?: boolean;
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'toggle';
      id: string;
      label: string;
      value: boolean;
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'seed';
      id: string;
      label: string;
      value: string;
      rowGroup?: string;
      locked?: boolean;
      lockable?: boolean;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'text';
      id: string;
      label: string;
      value: string;
      placeholder?: string;
      /** When true, the text value is bound (e.g. `{props.title}` or token ref) and cannot be overwritten as a literal. */
      readOnly?: boolean;
      /** Compatible design tokens offered via inline input autocomplete (`var(...)` binding). */
      tokenChips?: InspectorTokenSwatch[];
      /** Declarative expected value types for automatic type-inferred token autocomplete. */
      acceptedTokenTypes?: TokenValueType[];
      rowGroup?: string;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'pills';
      id: string;
      label: string;
      value: string;
      options: Array<{ value: string; label: string }>;
      rowGroup?: string;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'image';
      id: string;
      label: string;
      value: string;
      samples?: Array<{ id: string; label: string }>;
      rowGroup?: string;
    }
  | {
      kind: 'stylePreset';
      id: string;
      label: string;
      /** Currently active preset value (empty string = Custom / None). */
      value: string;
      presets: Array<{
        value: string;
        label: string;
        summary?: string;
        previewText?: string;
        previewStyle?: {
          fontFamily?: string;
          fontSize?: string;
          fontWeight?: string | number;
          fontStyle?: string;
        };
      }>;
      /** Allow creating a new reusable style preset directly from the popover (`{ kind: 'createStyle', name }`). */
      allowCreate?: boolean;
      createPlaceholder?: string;
      /** Existing style mixin names (for inline duplicate-name validation before creation). */
      existingNames?: string[];
      rowGroup?: string;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'alignMatrix';
      id: string;
      label: string;
      /** Encoded `"<h>:<v>"` where h,v in `start | center | end` (empty when stretched/custom). */
      value: string;
      /** Current flex direction so axis guides reflect row vs column orientation. */
      direction?: 'row' | 'column';
      rowGroup?: string;
      provenance?: InspectorControlProvenance;
    }
  | {
      kind: 'action';
      id: string;
      label: string;
      active?: boolean;
      disabled?: boolean;
      busy?: boolean;
      accent?: boolean;
      rowGroup?: string;
    }
) & {
  /** Optional inline Paperclip diagnostic highlighting this offending property row (Webflow style). */
  diagnostic?: InspectorControlDiagnostic;
  /** Optional progressive-disclosure sub-tray label inside a section (e.g. `"Decoration, Case & Truncate"`). */
  disclosureGroup?: string;
};

export type InspectorSectionRole = 'dials' | 'inputs' | 'state' | 'transition' | 'scenes';

export type InspectorSectionOptional = {
  /** Whether this optional section is currently active/populated (e.g. `border` present vs absent). */
  active: boolean;
  /** Control ID dispatched with `true` on `+ Add` click and `false` on `× Remove` click. */
  controlId: string;
  /** Optional custom button text when inactive (defaults to `title`). */
  addLabel?: string;
};

export type InspectorSection = {
  id: string;
  title: string;
  scope: 'scene' | 'entity';
  role?: InspectorSectionRole;
  /** Optional explicit tab placement in the 3-tab right panel (`'design'` vs `'properties'`). */
  tab?: 'design' | 'properties';
  /** Optional concise 1-line summary (e.g. "Starry Wind · 4.8s") rendered on compact popover trigger rows. */
  summary?: string;
  targetId?: string | null;
  /** Starts collapsed on first mount (e.g. raw "All Declarations" escape hatch). */
  defaultCollapsed?: boolean;
  /** When true, this structured section replaces raw style declarations (Designer collapses raw styles under "All Declarations"). */
  replacesRawStyles?: boolean;
  /** Framer-style progressive optional section (`+ Border`, `+ Effects`, `prop border?: Border`). */
  optional?: InspectorSectionOptional;
  controls: InspectorControlSpec[];
};

export type ControlValue = InspectorControlValue;
export type ControlSpec = InspectorControlSpec;
export type ControlGroupRole = InspectorSectionRole;
export type ControlGroup = InspectorSection;

export type InspectorSingleControlPatch =
  | {
      kind: 'style';
      label: string;
      look?: string;
      overrides?: Record<string, unknown>;
      resetOverrides?: boolean;
    }
  | {
      kind: 'hold';
      label: string;
      entityId: string;
      hold: Record<string, unknown>;
    }
  | {
      kind: 'entity';
      label: string;
      entityId: string;
      entity: Record<string, unknown>;
    };

export type InspectorControlPatch =
  | InspectorSingleControlPatch
  | {
      kind: 'batch';
      label: string;
      patches: InspectorSingleControlPatch[];
    };

export type InspectorInspectContext = {
  /** Concise summary of the active Canvas-level transition (e.g. "Starry Wind · 4.8s") for inheritance display. */
  canvasTransitionSummary?: string;
};

export type InspectorAdapter<TBook = BookDocument> = {
  engineId: string;
  inspect: (
    book: TBook,
    sceneIndex: number,
    style: RenderStyle,
    targetEntityId: string | null,
    context?: InspectorInspectContext,
  ) => InspectorSection[];
  translateChange: (
    book: TBook,
    sceneIndex: number,
    style: RenderStyle,
    targetEntityId: string | null,
    controlId: string,
    value: InspectorControlValue,
  ) => InspectorControlPatch | null;
};
