import type { HtmlCssOutput, HtmlPatch } from '@dotwork/html-host';
import type { StudioSessionSnapshot } from '../../session/types.ts';

// ── Wire DTOs matching `dotwork-server/src/history_engine` & `sessions/history.rs` ──

export type HistoryBeatKind =
  | 'initial'
  | 'edit'
  | 'aiTurn'
  | 'bookmark'
  | 'restore'
  | 'externalJump';

export interface HistoryBeatNote {
  id: string;
  author: string;
  atMs: number;
  text: string;
  sourceId?: string;
  path?: string;
}

export interface HistorySurfaceSnap {
  targetId: string;
  canvasPath: string;
  component?: string;
  pngSha256: string;
  rectsSha256?: string;
  width: number;
  height: number;
  scale: number;
  colorScheme: string;
}

export type HistoryOpSummary =
  | { kind: 'add'; path: string }
  | { kind: 'edit'; path: string }
  | { kind: 'move'; from: string; to: string }
  | { kind: 'delete'; path: string };

export interface HistoryBeat {
  id: string;
  parentId?: string | null;
  mergeParents?: string[];
  externalRef?: string | null;
  rev: number;
  atMs: number;
  author: string;
  by: string;
  kind: HistoryBeatKind;
  label: string;
  styleId?: string | null;
  bookmarked?: boolean;
  bookmarkNote?: string | null;
  notes?: HistoryBeatNote[];
  renderOk: boolean;
  ops: HistoryOpSummary[];
  treeSha256: string;
  surfaceSnaps?: HistorySurfaceSnap[];
}

export interface HistoryDagState {
  rev: number;
  liveBeatId: string;
  liveTreeSha256: string;
  undoCursor: number;
  canUndo: boolean;
  canRedo: boolean;
  refs: Record<string, string>;
  beats: HistoryBeat[];
  blobCount: number;
  treeCount: number;
}

export type PatchTapeStep =
  | {
      kind: 'incremental';
      fromBeatId: string;
      toBeatId: string;
      fwd: HtmlPatch[];
      rev: HtmlPatch[];
      changedVirtIds?: string[];
      visualMagnitude: number;
      scriptHashes?: Record<string, string>;
    }
  | {
      kind: 'snapshot';
      fromBeatId: string;
      toBeatId: string;
      toOutput: HtmlCssOutput | null;
      fromOutput: HtmlCssOutput | null;
      visualMagnitude: number;
      scriptHashes?: Record<string, string>;
    };

export interface PatchTapeWindow {
  canvasPath: string;
  beatIds: string[];
  initialBeatId: string;
  initialOutput: HtmlCssOutput | null;
  initialScriptHashes?: Record<string, string>;
  steps: PatchTapeStep[];
}

export interface ElementTimeMachinePreview {
  mode?: 'htmlSplice' | 'nativeCrop' | 'payloadSplice';
  targetId?: string;
  beatId: string;
  baseBeatId?: string;
  file: string;
  elementId: string;
  canvasPath: string;
  patches: HtmlPatch[];
  output: HtmlCssOutput | Record<string, unknown>;
  mountedArtifacts?: Record<string, import('@dotwork/stage-protocol').CompiledMountArtifact>;
}

export type GraftStrategy =
  | { kind: 'detach'; preserveHeadProps: boolean }
  | { kind: 'fork'; componentName?: string }
  | { kind: 'upstream'; includeSharedTokens: boolean };

export type CommitScope =
  | { kind: 'fullGraph' }
  | { kind: 'view'; path: string; includeDependencies?: boolean }
  | { kind: 'element'; file: string; elementId: string; strategy: GraftStrategy };

export interface DraftPick {
  beatId: string;
  scope: CommitScope;
}

export type RequestedScope =
  | { kind: 'instanceOnly'; file: string; componentName: string }
  | { kind: 'component'; file: string; componentName: string }
  | { kind: 'systemWide' };

export interface BlastRadiusEntry {
  file: string;
  componentName: string;
  hopDepth: number;
  affectedInstanceIds: string[];
  reasons: string[];
}

export interface CompositionConflict {
  pickAIndex: number;
  pickBIndex: number;
  path: string;
  reason: string;
}

export interface GraftWarning {
  code?: string;
  message: string;
  file?: string;
  elementId?: string;
}

export type CommitCompatibility =
  | 'clean'
  | 'needsDependencies'
  | 'blockedByLock'
  | 'hasConflicts'
  | 'hasDiagnostics';

export type BlastRadiusGateVerdict =
  | {
      status: 'autoPass';
      affectedComponents: number;
      summary: string;
    }
  | {
      status: 'requireReview';
      surpriseReason: string;
      affectedComponents: number;
      maxHopDepth: number;
      crossTargetFiles: string[];
      touchedSharedTokens: string[];
      recommendedResolutions: string[];
    };

export interface PreparedImpactGalleryCard {
  targetId?: string;
  changeKind?: 'modified' | 'added' | 'removed';
  file: string;
  componentName: string;
  hopDepth: number;
  affectedInstanceIds: string[];
  reasons: string[];
  visuallyChanged: boolean;
  diffSummary?: string | null;
  beforeSnapSha256?: string | null;
  afterSnapSha256?: string | null;
  beforeOutput: HtmlCssOutput | null;
  afterOutput: HtmlCssOutput | null;
  patches: HtmlPatch[];
}

export interface PreparedHistoryCommit {
  beatId: string;
  targetRef: string;
  mergeParents: string[];
  baseRev: number;
  compatibility: CommitCompatibility;
  changedPaths: string[];
  affectedFiles: string[];
  affectedComponents: Array<[string, string]>;
  blastRadius: BlastRadiusEntry[];
  compositionConflicts: CompositionConflict[];
  missingDependencyPaths: string[];
  lockedConflicts: string[];
  diagnostics: Array<{ message: string; severity?: string; file?: string }>;
  warnings: GraftWarning[];
  gateVerdict: BlastRadiusGateVerdict | null;
  impactGallery: PreparedImpactGalleryCard[];
}

export interface TakeOverlapReport {
  refA: string;
  refB: string;
  lcaBeatId: string | null;
  overlappingFiles: string[];
  overlappingComponents: Array<[string, string]>;
  overlappingBlastRadius: Array<[string, string]>;
  disjoint: boolean;
}

export interface AppliedHistoryCommitResult {
  outcome: {
    targetRef: string;
    rev: number;
    beatId: string | null;
    treeSha256: string;
    changedPaths: string[];
    mutated: boolean;
  };
  snapshot: StudioSessionSnapshot;
}

// ── Client-side History Reel Mode State ──────────────────────────────────────

export type HistoryPlaybackSpeed = 0.5 | 1 | 2 | 5 | 10;

export interface ElementTimeMachineScope {
  file: string;
  elementId: string;
  rectKey?: string;
  label: string;
  beatIds: string[];
}

export interface HistoryReelState {
  active: boolean;
  loading: boolean;
  canvasPath: string | null;
  beats: HistoryBeat[];
  refs: Record<string, string>;
  activeRef: string;
  liveBeatId: string | null;
  /** Beat IDs currently loaded into the active timeline (filtered by Take or Element scope). */
  timelineBeatIds: string[];
  tape: PatchTapeWindow | null;
  playheadIndex: number;
  playing: boolean;
  playbackSpeed: HistoryPlaybackSpeed;
  blinkCommitted: boolean;
  elementScope: ElementTimeMachineScope | null;
  changedVirtIds: string[];
  liveUpdatesBehind: number;
  prepareStrategy: GraftStrategy;
  prepared: PreparedHistoryCommit | null;
  preparing: boolean;
  applying: boolean;
  error: string | null;
}
