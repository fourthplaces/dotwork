// Pure, zero-CSS, zero-React UI domain models (safe for Node.js tests, Tinkertank kernels, and SSR).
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
