import type { BookDocument, RenderedEntity, StyleKnobs } from '@dotwork/particle-host/protocol';
import type {
  BoardCanvasItem,
  Box,
  CompiledMountArtifact,
  InspectorSection,
  InstanceRect,
  LayerNode,
  NodeRect,
  PersistedBoardSnapshot,
  PlaytestStateSnapshot,
  RollMode,
  Swatch,
} from '@dotwork/stage-protocol';

export type EntityTransform = {
  at: [number, number];
  size: number;
};

export type PatchOp =
  | { op: 'add_entity'; entityId: string; entity: Record<string, unknown>; hold: Record<string, unknown> }
  | { op: 'update_hold'; entityId: string; hold: Record<string, unknown> }
  | { op: 'update_entity'; entityId: string; entity: Record<string, unknown> }
  | { op: 'set_entity_painting'; entityId: string; paintingName: string; imageUrl: string; formName?: string }
  | { op: 'remove_entity'; entityId: string }
  | { op: 'set_visibility'; entityId: string; hidden: boolean }
  | { op: 'scale_speed'; entityId?: string; scale: number }
  | { op: 'set_style'; look?: string; overrides?: Record<string, unknown>; resetOverrides?: boolean }
  | { op: 'add_scene'; sceneId: string; label: string; fromSceneIndex: number }
  | { op: 'rename_scene'; sceneId: string; label: string }
  | { op: 'remove_scene'; sceneId: string };

export type DesignerPatch = {
  id?: string;
  summary?: string;
  look?: string;
  ops: PatchOp[];
};

export type OpEntry = {
  id: string;
  at: string;
  by: 'user' | 'ai';
  label: string;
  noteId?: string;
  look?: string;
  /** Optional scene/state index this entry applies to (undefined = active/legacy scene). */
  sceneIndex?: number;
  coalesceKey?: string;
  ops: PatchOp[];
};

export type VariationBranch = {
  id: string;
  label: string;
  sourceImageUrl: string | null;
  baseKind: 'crafted' | 'auto-image';
  look: string;
  knobs: StyleKnobs;
  styleOverrides?: Record<string, unknown>;
  history: OpEntry[];
  cursor: number;
};

export type ProjectOverrides = {
  look: string;
  knobs: StyleKnobs;
  hiddenEntityIds: string[];
  entityTints: Record<string, string>;
  entityTransforms: Record<string, EntityTransform>;
  designerPatches: DesignerPatch[];
  canvasSource: 'crafted' | 'auto';
  autoImageUrl: string | null;
  autoImageLabel: string | null;
  /** Currently active variation branch id ('crafted' or choiceId like 'v1', 'v2', 'v3'). */
  activeBranchId?: string;
  /** Per-variation independent edit branches & op-log histories. */
  branches?: Record<string, VariationBranch>;
};

/** Open Morphing Control Bar lens ID (`null` = quiet resting pill; `'canvas' | 'animate' | 'direct' | 'pin'` or custom engine lens ID). */
export type ActiveDockLens = string | null;

export type RuntimePaintingMap = Record<string, Record<string, unknown>>;

export type SelectedTimelineItem =
  | { kind: 'keyframe'; scopeId: string; nodeId: string; id: string }
  | { kind: 'marker'; scopeId: string; id: string };

export type StageState = {
  loading: boolean;
  progressText: string;
  progressDetail: string;
  progressValue: number | null;
  playing: boolean;
  timelinePlaying: boolean;
  timelineTimeSeconds: number | null;
  timelineDirection: 'forward' | 'reverse';
  /** Currently expanded lower Morphing Control Bar lens (`null` = resting pill). */
  activeDockLens: ActiveDockLens;
  /** Whether edits at the playhead automatically drop/update keyframes (explicit opt-in). */
  autoKey: boolean;
  /** Currently focused keyframe or marker inside the Animation Bar (scopes Delete/arrow keys). */
  selectedTimelineItem: SelectedTimelineItem | null;
  fps: number;
  dotCount: number;
  sceneIndex: number;
  /** Which (projectId, branchId) the currently loaded baseBook corresponds to. */
  loadedBranchKey: string | null;
  /** Base compiled book for the active project/branch before Studio overrides are projected. */
  baseBook: BookDocument | null;
  /** Runtime sampled paintings for regenerated entities (kept out of persisted studio-state.json). */
  runtimePaintings: Record<string, Record<string, unknown>>;
  entities: RenderedEntity[];
  rects: Record<string, Box>;
  nodeRects: Record<string, NodeRect>;
  instanceRects: Record<string, InstanceRect[]>;
  colours: Swatch[];
  overridesByProject: Record<string, ProjectOverrides>;
  renderBoardsByProject: Record<string, PersistedBoardSnapshot>;
  playtest: PlaytestStateSnapshot | null;
  renderInspectorSections: InspectorSection[];
  /** Dynamic engine-emitted virtual sub-layers (`layersSynced`, e.g. imported Lottie/Rive/3D layers). */
  runtimeLayers: LayerNode[];
  lastCueFlash: { cueId: string; source: 'manual' | 'crossing'; seq: number } | null;
  morphAlpha: number;
  rollMode: RollMode;
  coreMLAvailable: boolean;
  cutoutBusy: boolean;
  hasAuthoring: boolean;
  canvases: BoardCanvasItem[];
  activeCanvasId: string | null;
  authoringCanUndo: boolean;
  authoringCanRedo: boolean;
  sessionRev: number;
  sessionHistory: Array<{ id: string; label: string; by: 'user' | 'ai' }>;
  sessionHistoryCursor: number;
  sessionCanUndo: boolean;
  sessionCanRedo: boolean;
  sessionSources: Array<{ id: string; filename: string; thumbUrl: string | null }>;
  /** Target-agnostic Paperclip inferred interface (`GET /pc/interface`) for the active session. */
  pcInterface: import('../../session/types.ts').PcGraphInterface | null;
  /** Tier 2 on-demand inspected node (`GET /pc/inspect`) keyed by canonical `virtId`. */
  pcInspectedNode: import('../../session/types.ts').PcInspectedNode | null;
  /** Selected standalone top-level `public style` / `style` asset (never fakes a canvas `virtId`). */
  selectedStyleMixin: { file: string; name: string; activeVariant?: string | null } | null;
  /** Tier 2 on-demand inspected `public style` / style mixin (`GET /pc/inspect-style`). */
  pcInspectedStyleMixin: import('../../session/types.ts').PcInspectedStyleMixin | null;
  /** Live rendered computed state per `virtId` from the active StageHost (`computedBatchUpdated`). */
  computedByVirtId: Record<string, import('@dotwork/stage-protocol').ComputedNodeState>;
  /** Monotonic selection revision fence protecting against out-of-order async native/worker host responses. */
  computedSelectionRev: number;
  /** Live Paperclip evaluator & lint diagnostics (errors, warnings, token hints). */
  pcDiagnostics: import('../../session/types.ts').PcDiagnosticItem[];
  /** Active document-level global theme/mode variants (e.g. `['light']`, `['light', 'compact']`). */
  activeDocVariants: string[];
  previewViewportWidth: number | null;
  /** Compiled cross-target child artifacts keyed by `sourceFile::componentName`. */
  mountedArtifacts: Record<string, CompiledMountArtifact>;
  /**
   * Sequence-fenced transient optimistic control values (`${targetId ?? ''}|${controlId}`)
   * held while live scrubbing or async `.pc` AST persistence is in flight so sliders, swatches,
   * and toggles NEVER jump back to stale server state.
   */
  liveControlOverrides: Record<
    string,
    { value: import('@dotwork/stage-protocol').InspectorControlValue; seq: number }
  >;
  liveControlSeq: number;
  /**
   * Host-declared session route for hold placement edits (`at` / `size` / `depth`): when set for
   * the open project, those edits persist through the session `.pc` command at `path` instead of
   * the local override op log.
   */
  holdTransformRoute: { projectId: string; path: string } | null;
  /** Transient previews of routed hold transforms (keyed `sceneIndex|entityId`) until the Book resyncs. */
  pendingHoldTransforms: Record<string, import('../../session/brushworkTransform.ts').PendingHoldTransform>;
};

export const initialStageState: StageState = {
  loading: false,
  progressText: '',
  progressDetail: '',
  progressValue: null,
  playing: true,
  timelinePlaying: false,
  timelineTimeSeconds: null,
  timelineDirection: 'forward',
  activeDockLens: null,
  autoKey: false,
  selectedTimelineItem: null,
  fps: 0,
  dotCount: 0,
  sceneIndex: 0,
  loadedBranchKey: null,
  baseBook: null,
  runtimePaintings: {},
  entities: [],
  rects: {},
  nodeRects: {},
  instanceRects: {},
  colours: [],
  overridesByProject: {},
  renderBoardsByProject: {},
  playtest: null,
  renderInspectorSections: [],
  runtimeLayers: [],
  lastCueFlash: null,
  morphAlpha: 0,
  rollMode: 'explore15',
  coreMLAvailable: false,
  cutoutBusy: false,
  hasAuthoring: false,
  canvases: [],
  activeCanvasId: null,
  authoringCanUndo: false,
  authoringCanRedo: false,
  sessionRev: 0,
  sessionHistory: [],
  sessionHistoryCursor: 0,
  sessionCanUndo: false,
  sessionCanRedo: false,
  sessionSources: [],
  pcInterface: null,
  pcInspectedNode: null,
  selectedStyleMixin: null,
  pcInspectedStyleMixin: null,
  computedByVirtId: {},
  computedSelectionRev: 0,
  pcDiagnostics: [],
  activeDocVariants: [],
  previewViewportWidth: null,
  mountedArtifacts: {},
  liveControlOverrides: {},
  liveControlSeq: 0,
  holdTransformRoute: null,
  pendingHoldTransforms: {},
};
