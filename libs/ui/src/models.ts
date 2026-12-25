// Pure, zero-CSS, zero-React UI domain models (safe for Node.js tests, Tinkertank kernels, and SSR).
import type {
  BoardCanvasItem,
  Box,
  CanvasToolEvent,
  CanvasToolGesture,
  CanvasToolMode,
  CanvasToolSpec,
  ControlBarLensSpec,
  DropSource,
  DropTarget,
  InspectorControlDiagnostic,
  InspectorControlProvenance,
  InspectorControlValue,
  InspectorSection,
  InspectorTokenSwatch,
  LayerNode,
  NodeRef,
  NodeTimelineCapability,
  PcAvailableModeOption,
  PlaytestTimelineSnapshot,
  Point,
  SelectionGesturePhase,
  Size,
  StageInteractionHost,
  TimelineEditCommand,
  Transform,
} from '@dotwork/stage-protocol';
import type { SearchBucketId } from './views/modals/quickFindIndex.ts';

export {
  parseCssColor,
  srgbRelativeLuminance,
  wcagContrastRatio,
  type RgbaColor,
} from './primitives/ColorMath.ts';
export {
  AI_STANDARD_ROWS,
  DEFAULT_AI_STANDARDS,
  cycleReadabilityPolicy,
  filterStandardRows,
  formatReadabilityLabel,
  formatStandardsToml,
  type AiStandardRowMeta,
  type AiStandardSwitchKey,
  type AiStandardsConfig,
  type AiStandardsPosture,
  type ContrastPolicy,
} from './views/modals/aiStandardsModel.ts';
export {
  SEARCH_BUCKETS,
  buildQuickFindIndex,
  inferItemBuckets,
  searchQuickFindIndex,
  type QuickFindIndex,
  type ScoredQuickFindResult,
  type SearchBucket,
  type SearchBucketId,
  type SearchableQuickFindItem,
} from './views/modals/quickFindIndex.ts';

export type QuickFindItemKind = 'component' | 'file' | 'folder' | 'token' | 'command';

export interface QuickFindItem {
  id: string;
  kind: QuickFindItemKind;
  name: string;
  /** Primary file or folder path relative to project root. */
  path: string;
  /** Short secondary label shown on the trailing edge of the row. */
  subtitle?: string;
  /** Target engine/platform (`html`, `swiftui`, `any`, etc.). */
  target?: string;
  /** For tokens: resolved value (e.g. `#85aed1`, `14px`). For commands: TOML snippet / action key. */
  tokenValue?: string;
  /** For commands / AI Standards: human-readable description shown in the Spotlight preview pane. */
  description?: string;
  /** For commands / AI Standards: live state pill (e.g. `"AA+"`, `"On"`, `"Off"`, `"⌘,"`). */
  statusBadge?: string;
  /** For commands / AI Standards: true when enabled/active. */
  statusActive?: boolean;
  /** For commands: keep Spotlight open after executing (e.g. cycling a dial). */
  keepOpenOnSelect?: boolean;
  /** Extra search terms matched in Spotlight (e.g. `"a11y"`, `"wcag"`, `"lint"`, `"contrast"`). */
  keywords?: string[];
  /** Optional explicit semantic concept buckets (`a11y`, `properties`, `colors`, `craft`, etc.). */
  buckets?: SearchBucketId[];
  /** For files: exported components/styles/tokens inside this file. */
  fileExports?: Array<{ kind: 'component' | 'token' | 'style'; name: string; detail?: string }>;
  /** For folders: immediate child files inside this folder. */
  folderChildren?: Array<{ name: string; path: string; isTokenFile?: boolean; countLabel?: string }>;
  /** For components: usage count across project if known. */
  usageCount?: number;
}

export type LeftFileDeletePolicy =
  | 'refuseIfUsed'
  | 'detachAndInline'
  | 'leaveBrokenRef'
  | 'cascadeDelete';

export type LeftFileRefactorPreview = {
  impactCount: number;
  affectedFiles: number;
  error?: string;
};

export type LeftPcPageEntry = {
  id: string;
  path: string;
  label: string;
  target: string;
  active: boolean;
};

export type LeftPcSearchSymbol = {
  kind: 'file' | 'component' | 'token' | 'mixin';
  name: string;
  path: string;
  target?: string;
};

/** Curated reference of Paperclip / Studio style property groups for browsing inside Spotlight. */
export const SPOTLIGHT_PROPERTY_GROUPS: ReadonlyArray<{
  readonly title: string;
  readonly props: readonly string[];
}> = [
  {
    title: 'Layout & Sizing',
    props: ['display', 'flexDirection', 'alignItems', 'justifyContent', 'gap', 'padding', 'margin', 'width', 'height', 'overflow'],
  },
  {
    title: 'Surface & Borders',
    props: ['background', 'color', 'border', 'radius', 'shadow', 'opacity', 'backdropFilter'],
  },
  {
    title: 'Typography',
    props: ['font', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'textAlign'],
  },
  {
    title: 'Motion & Position',
    props: ['position', 'inset', 'zIndex', 'transform', 'transition', 'cursor', 'pointerEvents'],
  },
];

export const ALL_SPOTLIGHT_PROPERTY_KEYWORDS: readonly string[] =
  SPOTLIGHT_PROPERTY_GROUPS.flatMap((g) => g.props.map((p) => p.toLowerCase()));

export type HomeProjectCard = {
  id: string;
  title: string;
  collectionTitle: string;
  previewUrl: string | null;
  isSketchPreview?: boolean;
  engineBadge?: string;
};

export type HomeWorkspaceKind = string;

export type HomeWorkspaceCard = {
  path: string;
  title: string;
  kind: HomeWorkspaceKind;
  kindLabel?: string;
  pluralLabel?: string;
  subtitle: string;
  tags: string[];
  previewUrl: string | null;
};

export type ShortcutDisplayItem = {
  id: string;
  label: string;
  category: string;
  displayShortcut: string;
  whenLabel?: string;
  activeInContext?: boolean;
};

export type InspectorDiagnosticEntry = {
  id: string;
  severity: 'error' | 'warning' | 'info';
  file: string;
  rawFile?: string;
  line: number;
  col?: number;
  code: string;
  message: string;
  hint?: string | null;
  isNodeScoped?: boolean;
  property?: string | null;
};

export type RefinementItem = {
  id: string;
  title: string;
  projectTitle?: string;
  entityId?: string | null;
  userRequest?: string;
  whyBlocked?: string;
  status: 'open' | 'resolved' | 'dismissed';
};

export type PreviewCanvasOption = {
  id: string;
  label: string;
  sceneIndex: number;
};

export type PreviewViewportOption = 'fill' | '16:9' | 'desktop' | 'mobile';

export type WorkshopExclusiveGroup = {
  group: string;
  states: string[];
  derived?: boolean;
};

export type WorkshopFlagVariant = {
  name: string;
  derived?: boolean;
  triggers?: string[];
};

export type PipelineStageId = 'doodle' | 'study' | 'layers' | 'canvas';

export type PipelineStudyOption = {
  id: string;
  label: string;
  url: string;
  active: boolean;
};

export type PipelineLayerCardItem = {
  id: string;
  label: string;
  role: string;
  renderMode: 'plane' | 'particles' | 'primitive';
  url: string;
  depth: number;
  dots: number;
  notes: string;
  hidden: boolean;
  focused: boolean;
  savedToPlaybook: boolean;
  savingToPlaybook: boolean;
};

export interface HistoryReelBeatItem {
  id: string;
  label: string;
  author: string;
  by: string;
  kind: string;
  rev: number;
  bookmarked?: boolean;
  visualMagnitude: number;
}

export type HistoryReelPlaybackSpeed = 0.5 | 1 | 2 | 5 | 10;

export type ImpactGraftStrategy =
  | { kind: 'detach'; preserveHeadProps: boolean }
  | { kind: 'fork'; componentName?: string }
  | { kind: 'upstream'; includeSharedTokens: boolean };

export interface ImpactGalleryCardItem {
  targetId?: string;
  changeKind?: 'modified' | 'added' | 'removed';
  file: string;
  componentName: string;
  hopDepth: number;
  affectedInstanceIds: string[];
  reasons: string[];
  visuallyChanged: boolean;
  diffSummary?: string | null;
  beforeImageUrl: string | null;
  afterImageUrl: string | null;
}

export interface ImpactGateBanner {
  status: 'autoPass' | 'requireReview';
  summary?: string;
  surpriseReason?: string;
  affectedComponents: number;
  maxHopDepth?: number;
  touchedSharedTokens?: string[];
  recommendedResolutions?: string[];
}

export type ThreadViewBlobRef = {
  sha256: string;
  mediaType: string;
  name: string;
  size: number;
};

export type ThreadViewPromptKind =
  | 'singleSelect'
  | 'multiSelect'
  | 'confirm'
  | 'slider'
  | 'palette';

export type ThreadViewPromptOption = {
  id: string;
  label: string;
  detail?: string | null;
  swatch?: string | null;
  palette?: string[];
  blob?: ThreadViewBlobRef | null;
};

export type ThreadViewPromptSliderSpec = {
  min: number;
  max: number;
  step?: number;
  defaultValue: number;
  minLabel?: string | null;
  maxLabel?: string | null;
};

export type ThreadViewPromptAnswer = {
  answeredBy: string;
  actorName: string;
  selectedIds?: string[];
  value?: number | null;
  note?: string | null;
  atMs: number;
};

export type ThreadViewGalleryItem = {
  id: string;
  label: string;
  detail?: string | null;
  blob?: ThreadViewBlobRef | null;
  url?: string | null;
  previewRef?: string | null;
};

export type ThreadViewDoodleStroke = {
  id: string;
  kind: 'stroke' | 'arrow' | 'callout';
  authorId: string;
  authorName: string;
  color: string;
  width: number;
  points: Array<[number, number]>;
  label?: string | null;
  document?: string | null;
};

export type ThreadViewBlock =
  | { type: 'attachment'; blob: ThreadViewBlobRef; intent?: string | null }
  | {
      type: 'prompt';
      promptId: string;
      kind?: ThreadViewPromptKind;
      question: string;
      subtitle?: string | null;
      multiSelect?: boolean;
      options?: ThreadViewPromptOption[];
      slider?: ThreadViewPromptSliderSpec | null;
      allowCustom?: boolean;
      defaultIds?: string[];
      answer?: ThreadViewPromptAnswer | null;
      superseded?: boolean;
    }
  | {
      type: 'gallery';
      galleryId: string;
      title?: string | null;
      items: ThreadViewGalleryItem[];
      selectable?: boolean;
      selectedId?: string | null;
    }
  | {
      type: 'filmstrip';
      title?: string | null;
      frames: ThreadViewBlobRef[];
      durationMs?: number | null;
    }
  | {
      type: 'doodle';
      doodleId: string;
      title?: string | null;
      strokes: ThreadViewDoodleStroke[];
      blob?: ThreadViewBlobRef | null;
      document?: string | null;
    };

export type ThreadBlockActionCallbacks = {
  resolveBlobUrl?: (sha256: string) => string;
  onAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onReact?: (entryId: string, emoji: string) => void;
};

export type ThreadViewStep = {
  id: string;
  action: string;
  summary: string;
  detail?: string | null;
  status: 'running' | 'ok' | 'error';
  durationMs?: number | null;
};

export type ThreadViewEntry = {
  id: string;
  author: 'user' | 'designer';
  authorName?: string;
  authorColor?: string;
  kind?: 'message' | 'step' | 'revision' | 'system';
  text: string;
  at?: string;
  txId?: string | null;
  txGroupId?: string | null;
  rev?: number | null;
  step?: ThreadViewStep | null;
  streaming?: boolean;
  pcFilesTouched?: string[];
  quickReplies?: Array<{ label: string; prompt: string }>;
  attachments?: ThreadViewBlobRef[];
  blocks?: ThreadViewBlock[];
  reactions?: Record<string, string[]>;
};

export type ThreadViewActivePeer = {
  id: string;
  name: string;
  color?: string;
  status: string;
  label?: string | null;
};

export type ThreadRichBodyData = {
  entryId: string;
  attachments?: readonly ThreadViewBlobRef[];
  blocks?: readonly ThreadViewBlock[];
  reactions?: Readonly<Record<string, readonly string[]>>;
};

export type LeftEngineOption = {
  id: string;
  label: string;
};

export type LeftSidebarSectionItem = {
  id: string;
  label: string;
  index?: number;
  active: boolean;
  modified?: boolean;
};

export type LeftSidebarSection = {
  id: string;
  title: string;
  items: LeftSidebarSectionItem[];
  onSelect: (item: LeftSidebarSectionItem) => void;
  onSpawnAsCanvas?: (item: LeftSidebarSectionItem) => void;
};

export type LeftEntityItem = {
  id: string;
  name: string;
  color: string;
  dots?: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  kind?: LayerNode['kind'];
  badge?: string | null;
  bodyShape?: string | null;
  renderMode?: string;
  hidden: boolean;
  selected: boolean;
  focused: boolean;
};

export type LeftAvailableComponent = {
  name: string;
  label: string;
  propCount: number;
  slotCount?: number;
  sourceId?: string;
  file?: string;
  target?: string;
};

export type LeftComponentUsage = {
  file: string;
  inComponent?: string | null;
  line: number;
};

export type LeftComponentDefinition = {
  id: string;
  name: string;
  tagType?: string | null;
  propCount: number;
  slotNames: string[];
  usageCount: number;
  hasScript?: boolean;
  isPublic?: boolean;
  scope?: 'local' | 'global';
  targetId?: string;
  docText?: string;
  file?: string;
  packageName?: string;
  readOnly?: boolean;
  usedIn?: LeftComponentUsage[];
  layers: LayerNode[];
};

export type LeftLayerTreeActions = {
  availableComponents?: LeftAvailableComponent[];
  activeSceneIndex?: number;
  onCreateComponent?: (name: string, rootTag?: string) => void;
  onConvertToComponent?: (nodeId: string, name: string) => void;
  onDetachInstance?: (instanceId: string) => void;
  onConvertToSlot?: (nodeId: string, name: string) => void;
  onUnwrapSlot?: (slotId: string) => void;
  onAddSlot?: (parentId: string, name: string) => void;
  onInsertIntoSlot?: (
    instanceId: string,
    slotName: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onInsertComponent?: (
    componentName: string,
    targetParentId?: string,
    componentFile?: string,
  ) => void;
  onInsertElement?: (tag: string, targetParentId?: string) => void;
  onMoveLayerNode?: (
    nodeId: string,
    targetId: string,
    position: 'before' | 'inside' | 'after',
  ) => void;
  onRenameLayerNode?: (nodeId: string, name: string) => void;
  onDuplicateLayerNode?: (nodeId: string) => void;
  onDeleteLayerNode?: (nodeId: string) => void;
  onGoToMainComponent?: (
    componentSourceId: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onCenterInCanvas?: (nodeId: string) => void;
  onSelectSceneIndex?: (sceneIndex: number) => void;
  onPreviewCanvas?: (sceneIndex: number) => void;
};

export type LeftSidebarSectionData = {
  id: string;
  title: string;
  canSpawn: boolean;
  items: readonly LeftSidebarSectionItem[];
};

export type SaveColorTokenRequest = {
  name: string;
  value: string;
  targetId: string | null;
  controlId: string;
};

export type SaveColorTokenResult = {
  name: string;
  ref: string;
  file?: string;
};

export interface MultiSelectionItem {
  id: string;
  label: string;
  badge?: string | null;
}

export type PlaybackDriverItem = {
  id: string;
  label: string;
  value: number;
};

export type PlaybackCueItem = {
  id: string;
  label: string;
};

export type EntityStateOption = {
  value: string;
  label: string;
};

export type EntityStatesScope = {
  title?: string;
  scopeLabel: string;
  activeValue: string;
  options: EntityStateOption[];
  onSelect: (value: string) => void;
};

export type EntityStatesScopeData = {
  title?: string;
  scopeLabel: string;
  activeValue: string;
  options: readonly EntityStateOption[];
};

export type PreviewEnvOption = {
  id: string;
  label: string;
};

export type PreviewEnvProps = {
  activeDocVariants: string[];
  hasDarkVariant?: boolean;
  pageVariants?: PreviewEnvOption[];
  accentVariants?: PreviewEnvOption[];
  previewViewportWidth?: number | null;
  onToggleDocVariant: (name: string, exclusivePeers?: string[]) => void;
  onSelectViewportWidth?: (widthPx: number | null) => void;
};

export type PreviewEnvData = {
  activeDocVariants: readonly string[];
  hasDarkVariant?: boolean;
  pageVariants?: readonly PreviewEnvOption[];
  accentVariants?: readonly PreviewEnvOption[];
  previewViewportWidth?: number | null;
  canSelectViewportWidth?: boolean;
};

export type InspectorViewCallbacks = {
  onChange: (
    targetId: string | null,
    controlId: string,
    value: InspectorControlValue,
    coalesceKey?: string,
  ) => void;
  onReset?: (targetId: string | null, controlId: string) => void;
  onToggleLock?: (targetId: string | null, controlId: string, locked: boolean) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  colorTokenTargetLabel?: string | null;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
};

export type InspectorViewProps = {
  sections: InspectorSection[];
} & InspectorViewCallbacks;

// ─── Wave 4B: PcProperties, StyleMixin, Chat Thread, Right Panel Models ──────

export type PcInspectorStyleItem = {
  property: string;
  displayValue: string;
  originKind: 'local' | 'inherited' | 'overridden' | 'token';
  originSummary: string;
  removable: boolean;
  diagnostic?: InspectorControlDiagnostic | null;
  provenanceDetail?: InspectorControlProvenance | null;
};

export type PcInspectorAttrItem = {
  name: string;
  displayValue: string;
  originSummary: string;
  diagnostic?: InspectorControlDiagnostic | null;
};

export type PcInspectorUsedByItem = {
  file: string;
  component?: string | null;
  nodeId?: string | null;
};

export type PcInspectorFrameBounds = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type PcInspectorSlotInfo = {
  slotName: string;
  state: 'filled' | 'fallback' | 'empty' | 'unrendered';
  ownerComponentName: string;
  ownerInstanceSourceId: string;
  explicitInsertId?: string | null;
  canOverrideInInstance: boolean;
  canClearSlot: boolean;
};

export type PcInspectorWarningItem = {
  kind: string;
  message: string;
};

export type PcInspectorDiagnosticItem = {
  severity: 'error' | 'warning' | 'info';
  code: string;
  message: string;
  hint?: string | null;
  line?: number;
};

export type PcInspectorPseudoStyleGroup = {
  pseudo: string;
  styles: PcInspectorStyleItem[];
};

export type PcInspectorGlobalStyleGroup = {
  target: string;
  styles: PcInspectorStyleItem[];
};

export type PcPropertiesPanelMode = 'all' | 'design' | 'properties';

export type PcTargetSibling = {
  target: string;
  label: string;
  file: string;
  componentName: string;
  active: boolean;
  errorCount?: number;
};

export type PcPropertiesPanelData = {
  mode?: PcPropertiesPanelMode;
  nodeId: string | null;
  nodeName: string;
  nodeTag?: string | null;
  lockPath?: string | null;
  locked?: boolean;
  activeVariantCombo?: string[];
  implementsContract?: string | null;
  targetSiblings?: PcTargetSibling[];
  modes?: string[];
  availableModes?: PcAvailableModeOption[];
  frameBounds?: PcInspectorFrameBounds | null;
  styles: PcInspectorStyleItem[];
  inheritedAndInactiveStyles?: PcInspectorStyleItem[];
  pseudoStyles?: PcInspectorPseudoStyleGroup[];
  globalStyles?: PcInspectorGlobalStyleGroup[];
  globalTargetSuggestions?: string[];
  attributes: PcInspectorAttrItem[];
  usedBy: PcInspectorUsedByItem[];
  tokenSuggestions?: string[];
  isReadOnly?: boolean;
  isFallbackPreview?: boolean;
  externalInfo?: { source: string; editableStyleGroups?: string[] } | null;
  slotInfo?: PcInspectorSlotInfo | null;
  textValue?: string | null;
  warnings?: PcInspectorWarningItem[];
  diagnostics?: PcInspectorDiagnosticItem[];
  suppressDiagnosticsCard?: boolean;
  styleSectionTitle?: string;
  defaultStyleCollapsed?: boolean;
};

export type PcPropertiesPanelCallbacks = {
  onRenameNode?: (nodeId: string, nextName: string) => void;
  onSwitchTarget?: (file: string, componentName: string) => void;
  onSetModes?: (elementId: string, nextModes: string[]) => void;
  onSetFrameBounds?: (nodeId: string, bounds: PcInspectorFrameBounds) => void;
  onSetStyleDecl?: (nodeId: string, property: string, rawValue: string) => void;
  onRemoveStyleDecl?: (nodeId: string, property: string) => void;
  onSetPseudoStyleDecl?: (nodeId: string, pseudo: string, property: string, rawValue: string) => void;
  onRemovePseudoStyleDecl?: (nodeId: string, pseudo: string, property: string) => void;
  onSetGlobalStyleDecl?: (nodeId: string, target: string, property: string, rawValue: string) => void;
  onRemoveGlobalStyleDecl?: (nodeId: string, target: string, property: string) => void;
  onSetAttr?: (nodeId: string, name: string, rawValue: string) => void;
  onRemoveAttr?: (nodeId: string, name: string) => void;
  onSetTextValue?: (textId: string, nextText: string) => void;
  onOverrideSlot?: (instanceId: string, slotName: string) => void;
  onResetSlot?: (insertId: string, slotName: string) => void;
  onJumpToUsedBy?: (item: PcInspectorUsedByItem) => void;
  onActivateVariant?: (variantNames: string[]) => void;
  onJumpToSource?: (file: string, component?: string | null) => void;
};

export type PcStyleMixinInspectorData = {
  name: string;
  sourceFile: string;
  isPublic: boolean;
  target?: string;
  reuseCount?: number;
  extendsList?: string[];
  activeVariant: string | null;
  nestedVariants: string[][];
  availableStateOptions: string[];
  styles: PcInspectorStyleItem[];
  pseudoStyles: PcInspectorPseudoStyleGroup[];
  globalStyles: PcInspectorGlobalStyleGroup[];
  globalTargetSuggestions: string[];
  tokenSuggestions: string[];
  previewCss: Record<string, string | number>;
  isReadOnly?: boolean;
};

export type PcStyleMixinInspectorCallbacks = {
  onSelectVariant: (variant: string | null) => void;
  onClose: () => void;
  onSetDecl?: (property: string, rawValue: string) => void;
  onRemoveDecl?: (property: string) => void;
  onSetPseudoDecl?: (pseudo: string, property: string, rawValue: string) => void;
  onRemovePseudoDecl?: (pseudo: string, property: string) => void;
  onSetGlobalDecl?: (globalTarget: string, property: string, rawValue: string) => void;
  onRemoveGlobalDecl?: (globalTarget: string, property: string) => void;
};

export type ChatAttachmentItem = {
  id: string;
  name: string;
  url: string;
  kind?: string;
};

export type ChatChoiceItem = {
  id: string;
  label: string;
  url: string;
};

export type ChatQuickReplyItem = {
  label: string;
  prompt: string;
};

export type ChatAgentStepItem = {
  step: number;
  action: string;
  label: string;
  detail?: string;
  ok: boolean;
};

export type QueuedMessageItem = {
  id: string;
  text: string;
  attachmentCount?: number;
};

export type ThreadMessage = {
  id: string;
  text: string;
  attachments?: ChatAttachmentItem[];
  blobAttachments?: ThreadViewBlobRef[];
  blocks?: ThreadViewBlock[];
  reactions?: Record<string, string[]>;
  replies: Array<{
    id: string;
    author: 'user' | 'designer';
    text: string;
    images?: Array<{ label: string; url: string }>;
    choices?: ChatChoiceItem[];
    selectedChoiceId?: string | null;
    quickReplies?: ChatQuickReplyItem[];
    attachments?: ThreadViewBlobRef[];
    blocks?: ThreadViewBlock[];
    reactions?: Record<string, string[]>;
    agentSteps?: ChatAgentStepItem[];
  }>;
};

export type ProjectSourceChip = {
  id: string;
  filename: string;
  thumbUrl?: string | null;
};

export type LiveChatOptionItem = {
  id: string;
  label: string;
  rationale?: string;
  badges?: string[];
};

export type LiveChatOptionsProps = {
  items: LiveChatOptionItem[];
  activeId: string | null;
  onToggle: (id: string | null) => void;
  onKeep: (id: string) => void;
  onDismiss: () => void;
};

export type SwarmRunModeView =
  | 'auto'
  | 'divide_and_conquer'
  | 'separate_versions'
  | 'explore_variations';

export type SwarmVariationAxisView = 'layout' | 'style' | 'creative';

export type SwarmRunSettingsView = {
  mode: SwarmRunModeView;
  count: number;
  variationAxis: SwarmVariationAxisView;
  workerModels: string[];
  experimentBold: boolean;
};

export type SwarmModelOptionView = {
  id: string;
  provider: string;
  model: string;
  label: string;
  tier: string;
};

export type ActiveSwarmWorkerView = {
  workerId: string;
  name: string;
  model?: string | null;
  status: 'running' | 'committed' | 'cancelled' | 'failed';
  elapsedMs?: number;
};

export type ActiveSwarmView = {
  runId: string;
  mode: string;
  workers: ActiveSwarmWorkerView[];
};

export type PageOverviewArtboardItem = {
  id: string;
  name: string;
  width: number | null;
  height: number | null;
};

export type PageOverviewSwatchItem = {
  name: string;
  value: string;
  lockPath?: string | null;
  locked?: boolean;
};

export type PageOverviewData = {
  fileLabel: string;
  artboards: readonly PageOverviewArtboardItem[];
  swatches: readonly PageOverviewSwatchItem[];
};

// ─── Wave 5A: Stage Chrome, Attention Overlay, Minimap, Pins & Viewport Models ───

export const DOTWORK_COMPONENT_DRAG_MIME = 'application/x-dotwork-component';

export type SelectableAccentColor = {
  stroke: string;
  chipBg: string;
  chipInk: string;
  glow: string;
};

export type AttentionHaloSpec = {
  x: number;
  y: number;
  width: number;
  height: number;
  authorName: string;
  authorColor: string;
  label: string;
  hiddenGhost?: boolean;
  instanceIndex: number;
  instanceCount: number;
};

export type AttentionEdgeArrowSpec = {
  x: number;
  y: number;
  angleDeg: number;
  authorName: string;
  authorColor: string;
  label: string;
};

export type AttentionTourSpec = {
  index: number;
  total: number;
  label: string;
};

export type AttentionNudgeSpec = {
  peerId: string;
  authorName: string;
  authorColor: string;
  targetLabel: string;
};

export type CanvasMinimapFrame = {
  id: string;
  label?: string;
  box: Box;
  selected?: boolean;
};

export type CanvasMinimapProps = {
  frames: readonly CanvasMinimapFrame[];
  transform: Transform;
  stageSize: Size;
  leftInset?: number;
  rightInset?: number;
  variant?: 'panel' | 'floating';
  width?: number;
  height?: number;
  onNavigate: (worldCenter: Point) => void;
  onFitAll?: () => void;
};

export type StageWheelPayload = {
  delta: Point;
  mousePosition: Point;
  metaKey: boolean;
  ctrlKey: boolean;
  zoomFactor?: number;
};

export type StagePixelGridSpec = {
  unitX: number;
  unitY: number;
  originX: number;
  originY: number;
};

export type HistoryStepItem = {
  id: string;
  label: string;
  by: 'user' | 'ai';
};

export type StageFilmstripFrame = {
  time: number;
  url: string;
};

export type StagePlaytestPill = {
  id: string;
  label: string;
  kind: 'cue' | 'variant' | 'scene';
  active?: boolean;
  flashing?: boolean;
};

export type StagePinItem = {
  id: string;
  index: number;
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  orphaned?: boolean;
  claimedBy?: string | null;
  activityLabel?: string | null;
  replyCount?: number;
  resolved?: boolean;
  entries?: ThreadViewEntry[];
  activePeers?: ThreadViewActivePeer[];
  seenBy?: string[];
  active: boolean;
  label: string;
  entityName?: string | null;
};

export type StageDraftPinBreadcrumb = {
  label: string;
  onSelect: () => void;
};

export type StageDraftPin = {
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  entityName: string | null;
  targetBox?: Box | null;
  breadcrumbs?: StageDraftPinBreadcrumb[];
  submitLabel?: string;
  headerActionLabel?: string;
  onHeaderAction?: () => void;
};

export type StageDoodleStroke = {
  id: string;
  kind: 'stroke' | 'arrow' | 'callout';
  color: string;
  width: number;
  points: Array<[number, number]>;
  label?: string | null;
  authorName?: string | null;
  live?: boolean;
};

export type StageFrameHeader = {
  id: string;
  label: string;
  box: Box;
  selected?: boolean;
  badge?: string | null;
  draggable?: boolean;
  pixelWidth?: number;
  pixelHeight?: number;
};

export type StageMarqueeSelectPayload = {
  start: Point;
  current: Point;
  phase: 'start' | 'move' | 'commit' | 'cancel';
  additive: boolean;
  deep: boolean;
  resolvedHits?: ReadonlyArray<{ id: string; ref?: NodeRef | null }>;
};

export type CanvasClickTarget = {
  ref?: NodeRef | null;
  label?: string | null;
  box?: Box | null;
};

export type CanvasToolGestureContext = {
  worldStart: Point;
  worldEnd: Point;
  hitTested: boolean;
  hitRefs: readonly NodeRef[];
};

export type CanvasBoardLayerData = {
  canvases: BoardCanvasItem[];
  activeCanvasId: string;
  getZoom?: () => number;
  zoom?: number;
  onSelectCanvas: (canvasId: string) => void;
  onMoveCanvas: (canvasId: string, x: number, y: number) => void;
  onSurfaceElement: (surfaceId: string, el: HTMLElement | null) => void;
  onSurfaceClick?: (canvasId: string, normPoint: { x: number; y: number }, altKey: boolean) => void;
  onSurfaceDoubleClick?: (canvasId: string, normPoint: { x: number; y: number }) => void;
  onSurfaceContextMenu?: (
    canvasId: string,
    normPoint: { x: number; y: number },
    clientPoint: { x: number; y: number },
  ) => void;
};

export type PinOverlayData = {
  stageSize: Size;
  transform: Transform;
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  selectedTargetLabel?: string | null;
  activeSketchCount?: number;
  doodleColor?: string;
  onPinClick: (pinId: string) => void;
  onPinReply?: (pinId: string, text: string) => void;
  onPinToggleResolve?: (pinId: string, nextResolved: boolean) => void;
  onPinClose?: () => void;
  onPinCancelActive?: (pinId: string) => void;
  onPinRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onPinTypingChange?: (pinId: string, typing: boolean) => void;
  onPinAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onPinSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onPinReact?: (entryId: string, emoji: string) => void;
  onPinUploadFile?: (pinId: string, file: File) => void;
  resolveBlobUrl?: (sha256: string) => string;
  onDraftPinSubmit: (text: string, isRule: boolean) => void;
  onDraftPinDismiss: () => void;
};

export type ToolsLayerData = PinOverlayData & {
  placingComment: boolean;
  deepHitTest?: boolean;
  previewCommentOnly?: boolean;
  selected: { id: string; label: string; box: Box; rotationDeg?: number } | null;
  extraSelected?: Array<{ id: string; label: string; box: Box }>;
  highlighted: { id: string; label: string; box: Box } | null;
  snapTargets?: readonly Box[];
  interaction?: StageInteractionHost | null;
  observeSelection?: StageInteractionHost['observeSelection'];
  selectedRef?: NodeRef | null;
  resolveOverlayLabel?: (id: string, fallback?: string | null) => string | null;
  frameHeaders?: StageFrameHeader[];
  viewportSize?: { width: number; height: number };
  documentRevision?: number;
  activeDragSource?: DropSource | null;
  peerSelections?: Array<{ id: string; label: string; box: Box; accentColor?: SelectableAccentColor }>;
  peerCursors?: Array<{
    id: string;
    name: string;
    kind: 'human' | 'agent' | 'tool';
    point: Point;
    accentColor?: SelectableAccentColor;
    cursorChat?: string | null;
  }>;
  peerSpotlights?: Array<{
    id: string;
    name: string;
    point: Point;
    label?: string | null;
    accentColor?: SelectableAccentColor;
  }>;
  pendingArtboards?: Array<{
    id: string;
    name: string;
    box: Box;
    agentName: string;
    model?: string | null;
    label?: string | null;
    runId?: string | null;
    workerId?: string | null;
    phase: 'loading' | 'settling';
    accentColor?: SelectableAccentColor;
  }>;
  onCancelPendingArtboard?: (runId: string, workerId: string) => void;
  onPendingArtboardSettled?: (id: string) => void;
  historySpotlightBoxes?: Array<{ id: string; box: Box }>;
  onCanvasClick: (
    point: Point,
    altKey: boolean,
    hitTarget?: CanvasClickTarget | null,
    shiftKey?: boolean,
  ) => void;
  onCommentHover?: (point: Point | null) => void;
  onSelectRef?: (ref: NodeRef | null, label?: string, opts?: { additive?: boolean }) => void;
  onMarqueeSelect?: (payload: StageMarqueeSelectPayload) => void;
  marqueeScopeRef?: NodeRef | null;
  onPanViewport?: (dxScreen: number, dyScreen: number) => void;
  onSelectFrame?: (frameId: string, opts?: { additive?: boolean }) => void;
  onMoveFrame?: (frameId: string, nextBox: Box, label: string) => void;
  onDragActiveChange?: (dragging: boolean) => void;
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  onMoveSelected?: (dxScreen: number, dyScreen: number, phase: SelectionGesturePhase, coalesceKey: string) => void;
  onResizeSelected?: (scaleRatio: number, phase: SelectionGesturePhase, coalesceKey: string) => void;
  onResizeSelectedBox?: (nextBox: Box, phase: SelectionGesturePhase, coalesceKey: string) => void;
  onRotateSelected?: (deltaDeg: number, phase: SelectionGesturePhase, coalesceKey: string) => void;
  onNudgeSelected?: (dxNorm: number, dyNorm: number) => void;
  onMoveSelectedGroup?: (dxWorld: number, dyWorld: number, phase: SelectionGesturePhase) => void;
  onNudgeSelectedGroup?: (dxPx: number, dyPx: number) => void;
  onDoubleClickRef?: (ref: NodeRef, label?: string, box?: Box | null) => void;
  inlineTextEdit?: { id: string; text: string; box: Box } | null;
  onCommitInlineText?: (id: string, nextText: string) => void;
  onCancelInlineText?: () => void;
  onContextMenuRef?: (ref: NodeRef | null, clientPoint: Point) => void;
  activeCanvasToolId?: string;
  activeCanvasToolCursor?: string;
  canvasToolShortcuts?: ReadonlyArray<{ id: string; shortcut?: string }>;
  onSelectCanvasTool?: (toolId: string) => void;
  activeScopeBox?: Box | null;
  toolMode?: CanvasToolMode;
  onToolEvent?: (event: CanvasToolEvent) => void;
  onCanvasToolGesture?: (gesture: CanvasToolGesture, context?: CanvasToolGestureContext) => void;
  doodleMode?: 'off' | 'stroke' | 'arrow';
  doodlesDimmed?: boolean;
  doodleStrokes?: StageDoodleStroke[];
  liveDoodleStrokes?: StageDoodleStroke[];
  onDoodleLiveStroke?: (stroke: {
    strokeId: string;
    kind: 'stroke' | 'arrow';
    color: string;
    width: number;
    points: Array<[number, number]>;
  } | null) => void;
  onDoodleStrokeCommit?: (req: {
    kind: 'stroke' | 'arrow';
    color: string;
    width: number;
    points: Array<[number, number]>;
    pointTimesMs?: number[];
    durationMs?: number;
  }) => void;
};

export type StageChromeData = {
  renderOnly?: 'all' | 'loader' | 'toolbar';
  playing: boolean;
  placingComment: boolean;
  doodleActive?: boolean;
  doodleMode?: 'off' | 'stroke' | 'arrow';
  doodleColor?: string;
  doodleTokenSwatches?: InspectorTokenSwatch[];
  hasDoodleStrokes?: boolean;
  doodleStrokeCount?: number;
  sketchingPath?: boolean;
  hasGesturePath?: boolean;
  filmstripFrames?: StageFilmstripFrame[];
  filmstripLoading?: boolean;
  zoom: number;
  fps: number;
  dotCount: number;
  loadingText: string;
  loadingDetail?: string;
  loadingProgress?: number | null;
  history: HistoryStepItem[];
  historyCursor: number;
  canUndoOverride?: boolean;
  canRedoOverride?: boolean;
  playtestPills?: StagePlaytestPill[];
  directPromptTargetLabel?: string | null;
  directPromptBusy?: boolean;
  directPromptFocusNonce?: number;
  canvasTools?: readonly CanvasToolSpec[];
  activeCanvasToolId?: string;
  timeline?: PlaytestTimelineSnapshot | null;
  timelinePlaying?: boolean;
  dockLenses?: readonly ControlBarLensSpec[];
  activeDockLens?: string | null;
  timelineCapability?: NodeTimelineCapability | null;
  selectedNodeId?: string | null;
  autoKey?: boolean;
  selectedTimelineItem?:
    | { kind: 'keyframe'; scopeId: string; nodeId: string; id: string }
    | { kind: 'marker'; scopeId: string; id: string }
    | null;
};

export type StageChromeCallbacks = {
  onDoodleModeChange?: (mode: 'off' | 'stroke' | 'arrow') => void;
  onDoodleColorChange?: (color: string) => void;
  onUndoDoodle?: () => void;
  onClearDoodles?: () => void;
  onTogglePlay?: () => void;
  onResetSim?: () => void;
  onToggleCommentMode: () => void;
  onToggleSketchPath?: () => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onClearFilmstrip?: () => void;
  onOpenDoodle: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onScrubHistory: (cursor: number) => void;
  onSelectPlaytestPill?: (pill: StagePlaytestPill) => void;
  onSubmitDirectPrompt?: (text: string) => void;
  onSelectCanvasTool?: (toolId: string) => void;
  onToggleTimelinePlay?: () => void;
  onSeekTimeline?: (timeSeconds: number) => void;
  onSelectTimelineMarker?: (markerId: string, timeSeconds: number) => void;
  onSelectDockLens?: (lens: string | null) => void;
  onToggleAutoKey?: () => void;
  onSelectTimelineItem?: (
    item:
      | { kind: 'keyframe'; scopeId: string; nodeId: string; id: string }
      | { kind: 'marker'; scopeId: string; id: string }
      | null,
  ) => void;
  onTimelineEdit?: (command: TimelineEditCommand) => void;
  onSelectTimeline?: (timelineId: string) => void;
};
