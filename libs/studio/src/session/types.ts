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
      file: string;
      component: string;
      sourceIdHint?: string | null;
      instancePath?: string | null;
      localUv: [number, number];
      worldFallback: [number, number];
      orphaned?: boolean;
    }
  | {
      surface: 'stage';
      entityId?: string | null;
      localUv: [number, number];
    };

export interface ThreadClaimView {
  holder: string;
  leaseId: string;
  leaseToken: number;
  expiresAtMs: number;
}

export interface RoomThread {
  id: string;
  anchor?: ThreadAnchor | null;
  status: 'open' | 'resolved';
  version: number;
  createdBy: RoomActor;
  createdAtMs: number;
  updatedAtMs: number;
  activeClaim?: ThreadClaimView | null;
}

export interface RoomMessage {
  id: string;
  threadId: string;
  actor: RoomActor;
  text: string;
  atMs: number;
  txId?: string | null;
  rev?: number | null;
  sourceIds?: string[];
  pcFilesTouched?: string[];
  quickReplies?: SessionQuickReplyOption[];
}

export interface StudioSessionSnapshot {
  sessionId: string;
  title: string;
  engine?: string | null;
  renderModuleId?: string | null;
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
  /** Optional `oldVirtId -> newVirtId` remap table returned after structural AST mutations. */
  idRemap?: Record<string, string>;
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
    hasGemini: boolean;
    hasAnthropic: boolean;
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
  kind: 'dial' | 'variant' | 'keep' | 'dismiss';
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
  selectedEntityId?: string | null;
  focusedEntityId?: string | null;
  activeTab?: 'design' | 'chat';
  activeStateLabel?: string | null;
  playback?: PlaybackFocus | null;
  pin?: { x: number; y: number; note?: string } | null;
  /** World-space canvas pointer `[x, y]` for live multiplayer cursor following. */
  cursor?: [number, number] | null;
  gesturePath?: Array<[number, number]>;
  lockedParams: string[];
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
  kind: ParticipantKind;
  name: string;
  focus?: StudioFocus | null;
  activity?: ParticipantActivity | null;
  updatedAtMs?: number;
  ttlMs?: number | null;
}

export interface VariationProposal {
  id: string;
  label: string;
  rationale?: string;
  targetScope?: string | null;
  patch: DesignerPatch;
  pcOps?: unknown[];
  codeWrites?: Record<string, string>;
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

export type PcPrimitiveType =
  | 'string'
  | 'int'
  | 'number'
  | 'bool'
  | 'color'
  | 'length'
  | 'percent'
  | 'angle'
  | 'insets'
  | 'vec2'
  | 'vec3'
  | 'seed'
  | 'asset';

export type PcInferredType =
  | { kind: 'number'; unit?: string | null }
  | { kind: 'angle'; unit?: string | null }
  | { kind: 'length'; unit?: string }
  | { kind: 'color' }
  | { kind: 'bool' }
  | { kind: 'boolean' }
  | { kind: 'string' }
  | { kind: 'enum'; options: string[] }
  | { kind: 'asset' }
  | { kind: 'vec2' }
  | { kind: 'vec3' }
  | { kind: 'list' }
  | { kind: 'object' }
  | { kind: 'map' }
  | { kind: 'unknown' };

export interface PcPropConstraints {
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  sweet?: [number, number];
  options?: string[];
  label?: string;
  group?: string;
  hidden?: boolean;
  role?: string;
  /** Explicit Designer control kind override from `/** @control("slider") *\/` or `where { control: "..." }`. */
  control?: string;
  /** Paired horizontal row group key from `/** @row("size") *\/` (e.g. Width + Height 2-up). */
  row?: string;
}

export interface PcInferredTypeField {
  name: string;
  optional?: boolean;
  typeExpr?: unknown;
  schema: PcInferredTypeSchema;
  constraints?: PcPropConstraints;
  docText?: string;
}

export interface PcInferredUnionBranch {
  tag: string;
  fields: PcInferredTypeField[];
}

export type PcInferredTypeSchema =
  | { kind: 'primitive'; primitive: PcPrimitiveType }
  | { kind: 'enum'; options: string[] }
  | { kind: 'record'; name?: string; fields: PcInferredTypeField[] }
  | {
      kind: 'discriminatedUnion';
      name?: string;
      discriminator: string;
      branches: PcInferredUnionBranch[];
    }
  | { kind: 'array'; element: PcInferredTypeSchema }
  | { kind: 'tuple'; elements: PcInferredTypeSchema[] }
  | { kind: 'optional'; inner: PcInferredTypeSchema }
  | { kind: 'ref'; name: string };

export interface PcInferredTypeDecl {
  name: string;
  qualifiedName: string;
  file: string;
  isPublic: boolean;
  typeExpr?: unknown;
  schema: PcInferredTypeSchema;
  docText?: string;
}

export interface PcInferredProp {
  id?: string;
  name: string;
  label?: string;
  namespace?: string;
  sourceId?: string;
  optional?: boolean;
  inferredType: PcInferredType;
  typeName?: string;
  tsType?: string;
  typeExpr?: unknown;
  typeSchema?: PcInferredTypeSchema;
  typeOrigin?: string;
  defaultValue?: unknown;
  defaultToken?: string;
  constraints?: PcPropConstraints;
  required?: boolean;
}

export interface PcInferredVariant {
  id?: string;
  name: string;
  kind: 'boolean' | 'exclusive';
  group?: string;
  states?: string[];
  initial?: string;
  triggers?: string[];
  /** True when triggered automatically by component props (e.g. `trigger { layout.display == "flex" }`). */
  derived?: boolean;
}

export interface PcInferredToken {
  name: string;
  file?: string;
  isPublic?: boolean;
  typeName?: string;
  inferredType: PcInferredType;
  value?: unknown;
  resolvedValue?: unknown;
}

export interface PcComponentUsage {
  file: string;
  inComponent?: string | null;
  elementId: string;
  line: number;
}

export interface PcComponentInterface {
  file: string;
  name: string;
  isPublic: boolean;
  target?: string;
  importAlias?: string | null;
  suggestedImportPath?: string | null;
  suggestedImportAlias?: string | null;
  label?: string;
  docText?: string;
  rootTag?: string;
  rootSourceId?: string;
  props?: PcInferredProp[];
  variants?: PcInferredVariant[];
  slots?: Array<{ name: string; defaultSlot?: boolean }>;
  drivers?: Array<{ name: string }>;
}

export interface PcDiagnosticItem {
  severity: 'error' | 'warning' | 'info' | string;
  altitude?: string;
  file: string;
  line: number;
  col: number;
  code: string;
  message: string;
  hint?: string | null;
}

export interface PcInferredDocVariant {
  name: string;
  qualifiedName: string;
  file: string;
  isPublic: boolean;
  docText?: string;
  hasTriggers: boolean;
  overrideCount: number;
}

export interface PcGraphInterface {
  entry: string;
  target: string;
  tokens?: PcInferredToken[];
  types?: PcInferredTypeDecl[];
  docVariants?: PcInferredDocVariant[];
  components?: PcComponentInterface[];
  /** Cross-target public components mountable inside the active entry target (filtered by engine capabilities). */
  mountableComponents?: PcComponentInterface[];
  tokenDependents?: Record<string, Array<{ file: string; component: string; targetKind: string; targetName: string }>>;
  componentUsages?: Record<string, PcComponentUsage[]>;
}

export type PcPropertyOrigin =
  | { kind: 'baseStyle'; styleId: string }
  | { kind: 'inheritedComponentStyle'; component: string; styleId: string }
  | { kind: 'variantStyle'; combo: string[]; styleId: string }
  | { kind: 'mixin'; mixinPath: string }
  | { kind: 'elementArg'; argName: string }
  | { kind: 'instanceArg'; argName: string }
  | { kind: 'propDefault'; propName: string }
  | { kind: 'override'; path: string[]; overrideId: string };

export interface PcEvaluatedValue {
  value: unknown;
  origin: PcPropertyOrigin;
  tokenRef?: string;
  propRef?: string;
}

export interface PcEvaluatedNode {
  sourceId: string;
  tag: string;
  name?: string;
  args: Record<string, PcEvaluatedValue>;
  styles: Record<string, PcEvaluatedValue>;
  resolvedTokens?: Record<string, unknown>;
  children?: PcEvaluatedNode[];
}

export type PcSlotFillWarning =
  | { kind: 'duplicateInsert'; slotName: string; insertId: string }
  | { kind: 'shadowedDirectChildren'; instanceId: string }
  | { kind: 'unknownSlot'; slotName: string; insertId: string };

export interface PcInspectedSlotInfo {
  slotName: string;
  slotDefId: string;
  state: PcSlotState;
  ownerInstanceVirtId: string;
  ownerInstanceSourceId: string;
  ownerComponentName: string;
  explicitInsertId?: string | null;
  canOverrideInInstance: boolean;
  canClearSlot: boolean;
}

export interface PcInspectedNode {
  virtId: string;
  sourceId?: string | null;
  sourceFile: string;
  kind: PcLayerKind;
  tag: string;
  name?: string | null;
  revision: number;
  isReadOnly?: boolean;
  isFallbackPreview?: boolean;
  ownerInstanceVirtId?: string | null;
  ownerInstanceSourceId?: string | null;
  componentRef?: string | null;
  componentFile?: string | null;
  slotInfo?: PcInspectedSlotInfo | null;
  args: Record<string, PcEvaluatedValue>;
  styles: Record<string, PcEvaluatedValue>;
  pseudoStyles?: Record<string, Record<string, PcEvaluatedValue>>;
  text?: PcEvaluatedValue | null;
  activeVariants?: string[];
  resolvedTokens?: Record<string, unknown>;
  warnings?: PcSlotFillWarning[];
  diagnostics?: PcDiagnosticItem[];
}

export type PcExpr =
  | { kind: 'number'; value: number }
  | { kind: 'measurement'; value: { value: number; unit: string } }
  | { kind: 'hexColor'; value: string }
  | { kind: 'bool'; value: boolean }
  | { kind: 'str'; value: string }
  | { kind: 'keyword'; value: string }
  | { kind: 'var'; value: { segments: string[] } }
  | { kind: 'list'; value: PcExpr[] }
  | { kind: 'map'; value: Array<[string, PcExpr]> }
  | { kind: 'spaced'; value: PcExpr[] }
  | { kind: 'raw'; value: string };

export type PcMutationOp =
  | { op: 'setPropDefault'; component: string; prop: string; value: PcExpr }
  | { op: 'setPropDefaultSubKey'; component: string; prop: string; path: string[]; value: PcExpr }
  | { op: 'clearPropDefault'; component: string; prop: string }
  | { op: 'setElementArg'; elementId: string; arg: string; path?: string[]; value: PcExpr }
  | { op: 'removeElementArg'; elementId: string; arg: string; path?: string[] }
  | {
      op: 'setElementStyleDecl';
      elementId: string;
      variantCombo?: string[];
      property: string;
      value: PcExpr;
    }
  | {
      op: 'setElementStyleSubKey';
      elementId: string;
      variantCombo?: string[];
      property: string;
      path: string[];
      value: PcExpr;
    }
  | {
      op: 'removeElementStyleSubKey';
      elementId: string;
      variantCombo?: string[];
      property: string;
      path: string[];
    }
  | {
      op: 'removeElementStyleDecl';
      elementId: string;
      variantCombo?: string[];
      property: string;
    }
  | {
      op: 'insertChildElement';
      parentId: string;
      index?: number;
      element: {
        id: string;
        namespace?: string | null;
        tag: string;
        name?: string | null;
        args: Array<[string, PcExpr]>;
        styles: unknown[];
        overrides: unknown[];
        children: unknown[];
      };
    }
  | { op: 'removeChildElement'; parentId: string; childId: string }
  | { op: 'createComponent'; name: string; isPublic?: boolean; rootTag?: string }
  | { op: 'convertToComponent'; elementId: string; name: string }
  | { op: 'detachInstance'; instanceId: string }
  | { op: 'convertToSlot'; elementId: string; name: string }
  | { op: 'unwrapSlot'; slotId: string }
  | { op: 'addSlot'; parentId: string; name: string; index?: number }
  | {
      op: 'insertIntoSlot';
      instanceId: string;
      slotName: string;
      index?: number;
      element: {
        id: string;
        namespace?: string | null;
        tag: string;
        name?: string | null;
        args: Array<[string, PcExpr]>;
        styles: unknown[];
        overrides: unknown[];
        children: unknown[];
      };
    }
  | { op: 'moveNode'; nodeId: string; targetId: string; position: 'before' | 'inside' | 'after' }
  | { op: 'renameNode'; nodeId: string; name: string }
  | { op: 'deleteNode'; nodeId: string }
  | { op: 'setFrameBounds'; targetId: string; x: number; y: number; width: number; height: number }
  | { op: 'removeFrameBounds'; targetId: string }
  | { op: 'setTextValue'; textId: string; value: PcExpr }
  | { op: 'ensureImport'; path: string; namespace: string }
  | { op: 'removeImport'; path: string; namespace: string }
  | {
      op: 'setElementPseudoStyleDecl';
      elementId: string;
      variantCombo?: string[];
      pseudo: string;
      property: string;
      value: PcExpr;
    }
  | {
      op: 'removeElementPseudoStyleDecl';
      elementId: string;
      variantCombo?: string[];
      pseudo: string;
      property: string;
    }
  | { op: 'duplicateNode'; nodeId: string }
  | { op: 'addProp'; component: string; name: string; propType?: string; default?: PcExpr }
  | { op: 'removeProp'; component: string; name: string }
  | { op: 'addVariant'; component: string; name: string; states?: string[] }
  | { op: 'removeVariant'; component: string; name: string }
  | { op: 'addToken'; name: string; isPublic?: boolean; value: PcExpr }
  | { op: 'removeToken'; name: string };

export type PcRefactorDeletePolicy =
  | 'refuseIfUsed'
  | 'detachAndInline'
  | 'leaveBrokenRef'
  | 'cascadeDelete';

export interface PcRefactorImpactSite {
  file: string;
  component?: string | null;
  nodeId: string;
  kind: string;
  detail: string;
}

export interface PcRefactorResult {
  ok: boolean;
  dryRun?: boolean;
  rev?: number;
  changedFiles?: string[];
  addedFiles?: string[];
  removedFiles?: string[];
  impact?: { sites: PcRefactorImpactSite[] };
  externalApiImpacts?: Array<{
    file: string;
    symbolKind: string;
    oldName: string;
    newName?: string | null;
  }>;
  error?: string;
}

export interface PcRefactorSuggestion {
  id: string;
  title: string;
  confidence?: number;
  impact?: { sites: PcRefactorImpactSite[] };
  suggestedOp: Record<string, unknown>;
}

export type PcLayerKind =
  | 'component'
  | 'instance'
  | 'slot'
  | 'insert'
  | 'scene'
  | 'element'
  | 'text';

export type PcSlotState = 'filled' | 'fallback' | 'empty' | 'unrendered';

export interface PcLayerNode {
  virtId: string;
  sourceId?: string | null;
  sourceFile?: string | null;
  kind: PcLayerKind;
  label: string;
  tagType?: string | null;
  sceneIndex?: number | null;
  componentRef?: string | null;
  componentSourceId?: string | null;
  instanceId?: string | null;
  slotName?: string | null;
  slotDefId?: string | null;
  slotState?: PcSlotState | null;
  isFallbackPreview?: boolean;
  isCycle?: boolean;
  inComponent?: boolean;
  hasScript?: boolean;
  isPublic?: boolean;
  children?: PcLayerNode[];
}

export interface PcLayerTree {
  entry: string;
  target: string;
  revision?: number;
  nodes: PcLayerNode[];
}

export interface PcEntryInfo {
  id: string;
  path: string;
  target: string;
  label: string;
  active: boolean;
}

export interface PcComponentUsageHit {
  file: string;
  component: string;
  nodeId: string;
}

export interface PcProjectIndex {
  tokenFiles?: Array<{ path: string; tokens: Record<string, unknown> }>;
  styleLibraries?: Array<{ path: string; target: string; styles: string[]; triggers: string[] }>;
  canvases?: Array<{ path: string; target: string; label: string; components: string[] }>;
  embeddableWidgets?: Array<{ path: string; target: string; component: string }>;
  allTokens?: Record<string, unknown>;
  importersByFile?: Record<string, string[]>;
  componentUsedBy?: Record<string, PcComponentUsageHit[]>;
}

export interface PcFilesListing {
  entries: PcEntryInfo[];
  files: Record<string, string>;
  index?: PcProjectIndex;
}
