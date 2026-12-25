export interface StudioTrigger {
  id: string;
  label: string;
  kind: 'scene' | 'cue' | string;
}

export interface StudioParamSpec {
  id: string;
  label?: string | null;
  group?: string | null;
  kind: string;
  default?: unknown;
  min?: number | null;
  max?: number | null;
  step?: number | null;
  sweet?: unknown[] | null;
  options?: string[] | null;
  hidden?: boolean | null;
}

export interface StudioRoleSpec {
  role: string;
  label?: string | null;
}

export interface StudioSlotSpec {
  id: string;
  label?: string | null;
  kind?: string | null;
}

export interface StudioDriverSpec {
  id: string;
  label?: string | null;
  kind?: string | null;
}

export interface StudioInterface {
  runtimeClass?: string | null;
  skinHash?: string | null;
  params: StudioParamSpec[];
  roles: StudioRoleSpec[];
  slots: StudioSlotSpec[];
  scenes: Array<{ id: string; label?: string | null }>;
  drivers: StudioDriverSpec[];
  cues: Array<{ id: string; label?: string | null }>;
}

export interface StudioDesignSummary {
  id: string;
  name: string;
  skinHash?: string | null;
  triggers: StudioTrigger[];
}

export interface StudioActiveDesign {
  id: string;
  name: string;
  skinHash?: string | null;
  interface: StudioInterface;
  defaultRoles: Record<string, string>;
  params: Record<string, unknown>;
  roles: Record<string, string>;
  scene?: string | null;
  drivers: Record<string, number>;
  triggers: StudioTrigger[];
  activeTrigger?: string | null;
  slotDataUrls: Record<string, string>;
  bundleJson: string;
}

export interface SessionHistoryEntry {
  id: string;
  rev: number;
  atMs: number;
  label: string;
  by: 'user' | 'ai';
  author: string;
  styleId?: string | null;
  engine?: string | null;
  renderModuleId?: string | null;
}

export interface SessionSourceSummary {
  id: string;
  filename: string;
  mediaType: string;
  role: string;
  embeddedPath?: string | null;
  derived?: Array<{ kind: string; path: string }>;
}

export interface SessionQuickReplyOption {
  label: string;
  prompt: string;
}

export interface SessionConversationMessage {
  id: string;
  atMs: number;
  role: 'user' | 'assistant' | 'system' | string;
  author: string;
  text: string;
  sourceIds?: string[];
  pcFilesTouched?: string[];
  rev?: number | null;
  styleId?: string | null;
  quickReplies?: SessionQuickReplyOption[];
}

export interface RoomActor {
  id: string;
  kind: 'human' | 'agent' | 'tool';
  name: string;
}

export type ThreadAnchor =
  | {
      surface: 'html';
      /** Owning canvas entry `.pc` file where the pin is displayed. */
      file: string;
      /** Defining `.pc` file when the pinned nested element lives inside an imported component. */
      sourceFile?: string | null;
      component: string;
      sourceIdHint?: string | null;
      instancePath?: string | null;
      elementLabel?: string | null;
      localUv: [number, number];
      worldFallback: [number, number];
      orphaned?: boolean;
    }
  | {
      surface: 'stage';
      entityId?: string | null;
      elementLabel?: string | null;
      localUv: [number, number];
    };

export interface ThreadClaimView {
  holder: string;
  sessionId?: string | null;
  leaseId: string;
  leaseToken: number;
  expiresAtMs: number;
}

export type RoomEntryKind = 'message' | 'step' | 'revision' | 'system';

export interface RoomStepMeta {
  action: string;
  summary: string;
  detail?: string | null;
  status: 'running' | 'ok' | 'error';
  durationMs?: number | null;
}

export interface RoomRef {
  kind: string;
  value: string;
}

/** Content-addressed attachment reference — 1:1 isomorphic with Mothership `BlobRef`. */
export interface BlobRef {
  sha256: string;
  mediaType: string;
  name: string;
  size: number;
}

export type PromptKind = 'singleSelect' | 'multiSelect' | 'confirm' | 'slider' | 'palette';

export interface PromptOption {
  id: string;
  label: string;
  detail?: string | null;
  swatch?: string | null;
  palette?: string[];
  blob?: BlobRef | null;
}

export interface PromptSliderSpec {
  min: number;
  max: number;
  step?: number;
  defaultValue: number;
  minLabel?: string | null;
  maxLabel?: string | null;
}

export interface PromptAnswer {
  answeredBy: string;
  actorName: string;
  selectedIds?: string[];
  value?: number | null;
  note?: string | null;
  atMs: number;
}

export interface GalleryItem {
  id: string;
  label: string;
  detail?: string | null;
  blob?: BlobRef | null;
  url?: string | null;
  previewRef?: string | null;
}

export type DoodleStrokeKind = 'stroke' | 'arrow' | 'callout';
export type DoodleStrokePoints = ReadonlyArray<readonly [number, number]>;
export type UploadBlobInput = File;

export interface DoodleStroke {
  id: string;
  kind: DoodleStrokeKind;
  authorId: string;
  authorName: string;
  color: string;
  width: number;
  points: Array<[number, number]>;
  /** Relative sample timestamps in ms from stroke start (1:1 with `points`) encoding tempo & easing. */
  pointTimesMs?: number[];
  /** Total stroke duration in milliseconds. */
  durationMs?: number | null;
  /** Selected layer/component/entity ID bound when this stroke was drawn. */
  targetId?: string | null;
  /** Human-readable label of the bound layer/component (e.g. "Wash lagoon"). */
  targetLabel?: string | null;
  label?: string | null;
  document?: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}

/** Pure selector helper: filters multiplayer doodle strokes strictly to the active `.pc` document. */
export function filterDoodleStrokesForDoc(
  strokes: DoodleStroke[],
  activePcPath: string | null | undefined,
): DoodleStroke[] {
  const norm = (p?: string | null) => (p ?? '').replace(/^\/+/, '').replace(/^pc\//, '');
  const activeDoc = norm(activePcPath);
  if (!activeDoc) return strokes;
  return strokes.filter((st) => {
    const stDoc = norm(st.document);
    return !stDoc || stDoc === activeDoc;
  });
}

export interface LiveDoodleStroke {
  strokeId: string;
  kind: DoodleStrokeKind;
  color: string;
  width: number;
  points: Array<[number, number]>;
  label?: string | null;
  document?: string | null;
}

export type MessageBlock =
  | { type: 'attachment'; blob: BlobRef; intent?: string | null }
  | {
      type: 'prompt';
      promptId: string;
      kind?: PromptKind;
      question: string;
      subtitle?: string | null;
      multiSelect?: boolean;
      options?: PromptOption[];
      slider?: PromptSliderSpec | null;
      allowCustom?: boolean;
      defaultIds?: string[];
      answer?: PromptAnswer | null;
      superseded?: boolean;
    }
  | {
      type: 'gallery';
      galleryId: string;
      title?: string | null;
      items: GalleryItem[];
      selectable?: boolean;
      selectedId?: string | null;
    }
  | {
      type: 'filmstrip';
      title?: string | null;
      frames: BlobRef[];
      durationMs?: number | null;
    }
  | {
      type: 'doodle';
      doodleId: string;
      title?: string | null;
      strokes: DoodleStroke[];
      blob?: BlobRef | null;
      document?: string | null;
    };

export interface SurfaceFeatures {
  blocksAttachments: boolean;
  blocksQuickReplies: boolean;
  blocksPrompt: boolean;
  blocksGallery: boolean;
  blocksFilmstrip: boolean;
  blocksSteps: boolean;
  blocksRevisions: boolean;
  blocksReactions: boolean;
  presenceTyping: boolean;
  presenceCursors: boolean;
  presenceSelections: boolean;
  presenceHover: boolean;
  presenceCursorChat: boolean;
  presenceSpotlights: boolean;
  presenceFollow: boolean;
  presenceReadReceipts: boolean;
  spatialDoodles: boolean;
}

export interface ParticipantFeatures {
  canEdit?: boolean;
  canStreamSteps?: boolean;
  canHandleCancel?: boolean;
  canRenderCapture?: boolean;
  canProposeOptions?: boolean;
  canAskPrompts?: boolean;
  canInterpretDoodles?: boolean;
}

export interface ThreadParticipantActivity {
  sessionId: string;
  principalId: string;
  name: string;
  color: string;
  avatarHash?: string | null;
  status: string;
  label?: string | null;
  updatedAtMs: number;
}

export interface ThreadEntryPreview {
  id: string;
  actorName: string;
  kind: RoomEntryKind;
  text: string;
  atMs: number;
}

export interface RoomThread {
  id: string;
  anchor?: ThreadAnchor | null;
  status: 'open' | 'resolved';
  version: number;
  createdBy: RoomActor;
  createdAtMs: number;
  updatedAtMs: number;
  noteOnly?: boolean;
  activeClaim?: ThreadClaimView | null;
  activeParticipants?: ThreadParticipantActivity[];
  entryCount?: number;
  lastEntryPreview?: ThreadEntryPreview | null;
  readCursors?: Record<string, string>;
}

export interface RoomMessage {
  id: string;
  threadId: string;
  actor: RoomActor;
  kind?: RoomEntryKind;
  text: string;
  atMs: number;
  clientMsgId?: string | null;
  txId?: string | null;
  txGroupId?: string | null;
  rev?: number | null;
  step?: RoomStepMeta | null;
  streaming?: boolean;
  refs?: RoomRef[];
  mentions?: string[];
  delegatedOrigin?: boolean;
  sourceIds?: string[];
  pcFilesTouched?: string[];
  quickReplies?: SessionQuickReplyOption[];
  replyTo?: string | null;
  to?: string[];
  attachments?: BlobRef[];
  blocks?: MessageBlock[];
  reactions?: Record<string, string[]>;
}

export interface StudioSessionSnapshot {
  sessionId: string;
  title: string;
  engine?: string | null;
  renderModuleId?: string | null;
  activePcPath?: string | null;
  customEngines?: Array<{
    folder?: string;
    targetId?: string;
    label?: string;
    schemaPath?: string | null;
    entryPath?: string | null;
  }>;
  rev: number;
  activeDesignId: string;
  canUndo: boolean;
  canRedo: boolean;
  historyCursor?: number;
  history?: SessionHistoryEntry[];
  sources?: SessionSourceSummary[];
  focus?: StudioFocus;
  awareness?: ParticipantPresence[];
  designs: StudioDesignSummary[];
  activeDesign: StudioActiveDesign | null;
  /** Active server reconciler FieldLocks and ephemeral leases. */
  reconciler?: {
    locks?: Array<{ path: string | string[]; owner?: string | null }>;
    leases?: Array<Record<string, unknown>>;
  };
  /** Optional `oldVirtId -> newVirtId` remap table returned after structural AST mutations. */
  idRemap?: Record<string, string>;
}

export interface DesignerModelOption {
  id: string;
  provider: string;
  model: string;
  label: string;
  tier: string;
}

export type SwarmMode = 'auto' | 'divide_and_conquer' | 'separate_versions' | 'explore_variations';
export type SwarmVariationAxis = 'layout' | 'style' | 'creative';

export interface ChatRunSettings {
  mode: SwarmMode;
  count: number;
  variationAxis: SwarmVariationAxis;
  workerModels: string[];
  experimentBold: boolean;
}

export interface StudioCapabilities {
  server: string;
  version: string;
  grpc: boolean;
  mcp: boolean;
  designer: {
    ready: boolean;
    provider: string;
    model: string;
    fastModel?: string;
    hasGemini: boolean;
    hasAnthropic: boolean;
    availableModels?: DesignerModelOption[];
  };
  vision: {
    ready: boolean;
    provider: string;
    coremlAvailable: boolean;
    qwenAvailable: boolean;
    ops: string[];
  };
}

export interface StudioEvent {
  seq?: number;
  sessionId?: string;
  eventType?: string;
  type?: string;
  rev?: number;
  payload?: Record<string, unknown>;
}

export interface ExportDotworkResult {
  filename: string;
  skinHash: string;
  bytes: Uint8Array;
}

export interface DesignerAgentStep {
  step: number;
  action: string;
  thought?: string;
  ok: boolean;
  result?: unknown;
}

export interface DesignerTurnResult {
  provider: string;
  model: string;
  reply: string;
  patch: Record<string, unknown>;
  resynthesized?: boolean;
  styleId?: string | null;
  engine?: string | null;
  renderModuleId?: string | null;
  checkpointId?: string | null;
  quickReplies?: SessionQuickReplyOption[];
  agentSteps?: DesignerAgentStep[];
  snapshot: StudioSessionSnapshot;
}

export interface VisionRunResult {
  provider: string;
  maskDataUrl?: string | null;
  cutoutDataUrl?: string | null;
  layers: Array<{ id: string; label: string; mimeType: string; dataUrl: string }>;
}

export interface DesignerPatch {
  setParams?: Record<string, unknown>;
  setRoles?: Record<string, string>;
  setScene?: string | null;
  fireCue?: string | null;
}

export interface PlaybackFocus {
  playing: boolean;
  timeSecs?: number | null;
}

export interface StudioRecentEdit {
  kind: 'dial' | 'variant' | 'keep' | 'dismiss' | 'lock' | 'unlock';
  target: string;
  value?: unknown;
  at: number;
}

export interface StudioPerfFocus {
  fps: number;
  dotCount: number;
  entityCount: number;
  sceneIndex?: number;
}

export interface LiveUiNode {
  region: string;
  role: string;
  label: string;
  iconHint?: string;
  state?: string;
  pcFile: string;
  pcComponent: string;
  pcSourceId: string;
  rect?: [number, number, number, number];
}

export interface StudioFocus {
  activeCanvasId?: string | null;
  activeCanvasTitle?: string | null;
  /** Active `.pc` file relative to `pc/` (e.g. `"inspector-panes.pc"`), synced for cross-file Follow Mode. */
  activePcPath?: string | null;
  selectedLayerId?: string | null;
  selectedLayerName?: string | null;
  selectedLayerMeta?: Record<string, unknown> | null;
  selectedEntityId?: string | null;
  /** Ordered canonical selection set when Batch/AI multi-selection is active (`length > 1`). */
  selectedEntityIds?: string[];
  /** Structured metadata for every node in a multi-selection (`virtId`, `sourceId`, `name`, `ownerComponentName`, `sourceFile`). */
  selectedNodes?: Array<Record<string, unknown>>;
  focusedEntityId?: string | null;
  activeTab?: 'design' | 'properties' | 'chat';
  activeStateLabel?: string | null;
  playback?: PlaybackFocus | null;
  pin?: { x: number; y: number; note?: string } | null;
  /** World-space canvas pointer `[x, y]` for live multiplayer cursor following. */
  cursor?: [number, number] | null;
  gesturePath?: Array<[number, number]>;
  /** Active freehand canvas doodles (normalized 0..1 coordinates + bounding box) for AI spatial understanding. */
  doodles?: Array<{
    id: string;
    color: string;
    width: number;
    targetLabel?: string | null;
    bbox: { x: number; y: number; width: number; height: number };
    points: Array<[number, number]>;
  }>;
  lockedParams: string[];
  /** Active hierarchical FieldLock paths (layers, components, tokens) protecting against AI/peer edits. */
  lockedFields?: string[];
  layers: Array<Record<string, unknown>>;
  controls: Array<Record<string, unknown>>;
  viewport?: { x?: number; y?: number; width: number; height: number; zoom: number } | null;
  rects?: Record<string, { x: number; y: number; width: number; height: number }>;
  perf?: StudioPerfFocus | null;
  runtimeErrors?: string[];
  recentEdits?: StudioRecentEdit[];
  liveUi?: LiveUiNode[];
}

export type ParticipantKind = 'human' | 'agent' | 'tool';

export type ActivityStatus = 'idle' | 'observing' | 'thinking' | 'proposing' | 'previewing';

export interface ParticipantActivity {
  status: ActivityStatus;
  label?: string | null;
  targetScope?: string | null;
}

export interface ParticipantPresence {
  id: string;
  principalId?: string | null;
  /** Stable per-window identity (`?window=<id>` or per-tab ID, or an agent's paired window key). */
  windowId?: string | null;
  /** True when `windowId` was explicitly bound via `?window=<id>` (or belongs to an agent). */
  windowBound?: boolean;
  kind: ParticipantKind;
  name: string;
  focus?: StudioFocus | null;
  activity?: ParticipantActivity | null;
  updatedAtMs?: number;
  ttlMs?: number | null;
  /** Active server-TTL typing threadId (`"main"`, `"pin-..."`, or any messaging thread). */
  typingThreadId?: string | null;
  /** Active server-TTL Figma-style cursor chat pill text. */
  cursorChat?: string | null;
  /** Active server-TTL canvas spotlight ping at `(x, y)`. */
  spotlight?: {
    x: number;
    y: number;
    document?: string | null;
    label?: string | null;
  } | null;
  /** Platform-agnostic spatial attention pointer (single stop or multi-stop walkthrough). */
  pointer?: import('./attentionTypes.ts').PresencePointer | null;
  /** Session ID this participant is currently following. */
  followingSessionId?: string | null;
  /** Live in-progress doodle stroke or motion arrow streamed over the Volatile lane. */
  liveStroke?: LiveDoodleStroke | null;
}

export interface VariationProposal {
  id: string;
  label: string;
  rationale?: string;
  targetScope?: string | null;
  patch: DesignerPatch;
  pcOps?: unknown[];
  codeWrites?: Record<string, string>;
  assetWrites?: Record<string, string>;
  private?: boolean;
  baseRev?: number | null;
  threadId?: string | null;
  txGroupId?: string | null;
  status?: string;
  origin?: string;
  previewDataUrl?: string | null;
}

export interface StagingSet {
  proposals: VariationProposal[];
  previewingId?: string | null;
}

export type SimulatedInputStep =
  | { action: 'pointerMove'; x: number; y: number; holdMs?: number }
  | { action: 'pointerDown'; x: number; y: number; holdMs?: number }
  | { action: 'pointerUp'; x: number; y: number; holdMs?: number }
  | { action: 'click'; x: number; y: number; holdMs?: number }
  | { action: 'drag'; fromX: number; fromY: number; toX: number; toY: number; steps?: number; holdMs?: number }
  | { action: 'keyPress'; key: string; holdMs?: number }
  | { action: 'setDriver'; driver: string; value: number; holdMs?: number }
  | { action: 'fireCue'; cueId: string; holdMs?: number }
  | { action: 'wait'; ms: number };

export type CapturePlan =
  | { kind: 'single'; atSecs?: number | null; previewPatch?: DesignerPatch | null }
  | {
      kind: 'filmstrip';
      times: number[];
      cue?: string | null;
      fromState?: string | null;
      toState?: string | null;
      previewPatch?: DesignerPatch | null;
    }
  | {
      kind: 'driverSweep';
      driver: string;
      samples: number[];
      previewPatch?: DesignerPatch | null;
    }
  | {
      kind: 'simulateInput';
      steps: SimulatedInputStep[];
      captureAfterEach?: boolean;
      previewPatch?: DesignerPatch | null;
    };

export interface CapturedFramePayload {
  label: string;
  pngBase64: string;
}

export interface StudioExportProgress {
  exportId: string;
  sessionId: string;
  format: string;
  phase: 'preparing' | 'capturing' | 'encoding' | 'writing' | 'done' | 'error' | string;
  /** Normalized progress in 0..1. */
  progress: number;
  completedFrames?: number | null;
  totalFrames?: number | null;
  filename?: string | null;
  path?: string | null;
  bytes?: number | null;
  message: string;
}

// ── Paperclip Language Inference, Evaluation & AST Mutation DTOs ─────────────
// Canonical definitions live in `@dotwork/stage-protocol` so target engine plugins share
// strongly-typed Paperclip DTOs without importing `@dotwork/studio` (Wall 19).
export type {
  PcComponentInterface,
  PcComponentUsage,
  PcComponentUsageHit,
  PcDiagnosticItem,
  PcEntryInfo,
  PcEvaluatedNode,
  PcEvaluatedValue,
  PcExpr,
  PcFilesListing,
  PcGraphInterface,
  PcInferredDocVariant,
  PcInferredProp,
  PcInferredToken,
  PcInferredType,
  PcInferredTypeDecl,
  PcInferredTypeField,
  PcInferredTypeSchema,
  PcInferredUnionBranch,
  PcInferredVariant,
  PcInspectedNode,
  PcInspectedStyleMixin,
  PcInspectedTarget,
  PcInspectedSlotInfo,
  PcLayerKind,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  PcPrimitiveType,
  PcProjectIndex,
  PcPropConstraints,
  PcPropertyOrigin,
  PcRefactorDeletePolicy,
  PcRefactorImpactSite,
  PcRefactorResult,
  PcRefactorSuggestion,
  PcSlotFillWarning,
  PcSlotState,
} from '@dotwork/stage-protocol';
