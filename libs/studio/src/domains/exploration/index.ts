/**
 * Pure, target-agnostic Creative Exploration domain slice (`@dotwork/studio`).
 *
 * Powered synchronously by the shared Rust `dotwork-designer-core` WASM engine so Web Studio
 * and Native Apple SwiftUI/Metal (`DotworkDesigner`) execute the exact same state machine
 * with 100% parity and < 1 ms transitions.
 *
 * Strictly Wall-20 compliant: knows ZERO concrete engine IDs (Brushwork, HTML, Lottie, 3D, etc.).
 */

import type {
  EngineControlSpec,
  EngineOffer,
  ExplorationCandidate,
  ExplorationCheckpointOffer,
  ExplorationEventEnvelope,
  ExplorationInputRef,
  ExplorationReflectionDiff,
  ExplorationSelectionRef,
  ExplorationSlotRecord,
  ExplorationTasteDelta,
  ExplorationTasteSnapshot,
  PromoteReceipt,
  StartExplorationAck,
  StartExplorationRequest,
} from '@dotwork/stage-protocol';
import {
  buildExplorationStartRequestCore,
  selectExplorationControlsCore,
  transitionExplorationCore,
} from '../../app/designerCore.ts';

export interface ExplorationCandidateTrack {
  candidateId: string;
  revisions: ExplorationCandidate[];
  /** Revision currently displayed/inspected by the user — NEVER silently overwritten! */
  displayedRevision: number;
  /** Highest immutable revision produced so far (when > displayedRevision, offer Compare/Switch). */
  latestRevision: number;
}

export interface ExplorationReflectionState {
  summary: string;
  interpretation?: string;
  diff?: ExplorationReflectionDiff;
  editableInterpretation: boolean;
}

export interface ExplorationClarifierState {
  id: string;
  question: string;
  options: string[];
}

export interface ExplorationTasteProposalState {
  summary: string;
  delta: ExplorationTasteDelta;
}

export interface ExplorationUiState {
  offers: EngineOffer[];
  selectedTargetId: string | null;
  explorationId: string | null;
  activeRunId: string | null;
  activeGeneration: number;
  latestSequence: number;
  count: number;
  drift: number;
  referencePull: number;
  /** True once the user has chosen `referencePull`; otherwise each engine uses its own default. */
  referencePullExplicit?: boolean;
  selectionScope: ExplorationSelectionRef | null;
  activeCheckpointLock: string | null;
  focusedCandidateId: string | null;
  controlValues: Record<string, unknown>;
  slots: ExplorationSlotRecord[];
  slotProgress: Record<number, { label: string; detail?: string; fraction?: number }>;
  candidates: Record<string, ExplorationCandidateTrack>;
  favorites: string[];
  reflection: ExplorationReflectionState | null;
  clarifier: ExplorationClarifierState | null;
  taste: ExplorationTasteSnapshot;
  pendingTasteProposal: ExplorationTasteProposalState | null;
  lastPromotion: PromoteReceipt | null;
}

export type ExplorationUiEvent =
  | {
      type: 'exploration/described';
      offers: EngineOffer[];
      activeTarget?: string | null;
      taste?: ExplorationTasteSnapshot | null;
    }
  | { type: 'exploration/targetSelected'; targetId: string }
  | { type: 'exploration/started'; ack: StartExplorationAck }
  | { type: 'exploration/envelopeReceived'; envelope: ExplorationEventEnvelope }
  | { type: 'exploration/candidateFocused'; candidateId: string | null }
  | { type: 'exploration/displayedRevisionSelected'; candidateId: string; revision: number }
  | { type: 'exploration/controlChanged'; controlId: string; value: unknown }
  | {
      type: 'exploration/steeringChanged';
      count?: number;
      drift?: number;
      referencePull?: number;
      selectionScope?: ExplorationSelectionRef | null;
    }
  | { type: 'exploration/checkpointLockSelected'; checkpointRef: string | null }
  | { type: 'exploration/favoriteUpdated'; favorites: string[] }
  | { type: 'exploration/tasteUpdated'; taste: ExplorationTasteSnapshot }
  | { type: 'exploration/tasteProposalDismissed' }
  | { type: 'exploration/promoted'; receipt: PromoteReceipt }
  | { type: 'exploration/reset' };

export const initialExplorationUiState: ExplorationUiState = {
  offers: [],
  selectedTargetId: null,
  explorationId: null,
  activeRunId: null,
  activeGeneration: 0,
  latestSequence: 0,
  count: 3,
  drift: 0.45,
  referencePull: 0.4,
  selectionScope: null,
  activeCheckpointLock: null,
  focusedCandidateId: null,
  controlValues: {},
  slots: [],
  slotProgress: {},
  candidates: {},
  favorites: [],
  reflection: null,
  clarifier: null,
  taste: { version: 0, summary: '', keep: [], avoid: [], anchors: [] },
  pendingTasteProposal: null,
  lastPromotion: null,
};

/**
 * Pure synchronous Exploration reducer executed inside Rust `dotwork-designer-core` WASM.
 * Zero duplicate TypeScript state-machine logic; 100% identical semantics on Web & Native Apple.
 */
export function reduceExplorationUiState(
  state: ExplorationUiState,
  event: ExplorationUiEvent,
): ExplorationUiState {
  return transitionExplorationCore(state, event);
}

export function selectActiveOffer(state: ExplorationUiState): EngineOffer | undefined {
  if (!state.selectedTargetId) return undefined;
  return state.offers.find((o) => o.targetId === state.selectedTargetId);
}

export function selectFocusedCandidate(
  state: ExplorationUiState,
): ExplorationCandidate | undefined {
  if (!state.focusedCandidateId) return undefined;
  const track = state.candidates[state.focusedCandidateId];
  if (!track) return undefined;
  return (
    track.revisions.find((r) => r.revision === track.displayedRevision) ??
    track.revisions[track.revisions.length - 1]
  );
}

/** True when a richer background revision arrived without rug-pulling the displayed revision. */
export function selectCandidateHasPendingUpgrade(
  state: ExplorationUiState,
  candidateId: string,
): boolean {
  const track = state.candidates[candidateId];
  return Boolean(track && track.latestRevision > track.displayedRevision);
}

const activeControlsCache = new WeakMap<
  ExplorationUiState,
  { live: EngineControlSpec[]; reroll: EngineControlSpec[] }
>();

/**
 * Returns engine-raised Chat knobs cleanly partitioned into `live` (60–120fps local scrub)
 * and `reroll` (next `exploration.start` steering), computed by Rust `dotwork-designer-core`
 * and WeakMap-memoized by immutable state reference for O(1) React render stability.
 */
export function selectActiveChatControls(state: ExplorationUiState): {
  live: EngineControlSpec[];
  reroll: EngineControlSpec[];
} {
  const cached = activeControlsCache.get(state);
  if (cached) return cached;
  const computed = selectExplorationControlsCore(state);
  activeControlsCache.set(state, computed);
  return computed;
}

export function selectActiveCheckpointOffers(
  state: ExplorationUiState,
): ExplorationCheckpointOffer[] {
  const focused = selectFocusedCandidate(state);
  return focused?.checkpoints ?? [];
}

/** Build a ready-to-send `StartExplorationRequest` via Rust `dotwork-designer-core`. */
export function selectBuildStartRequest(
  state: ExplorationUiState,
  options?: {
    instruction?: string;
    interpretationOverride?: string;
    clarifierAnswers?: Record<string, string>;
    slotTargets?: string[];
    inputs?: ExplorationInputRef[];
    intent?: 'generate' | 'continue';
    fidelity?: 'preview' | 'full';
    outputProfiles?: string[];
    muteTaste?: boolean;
  },
): StartExplorationRequest | null {
  return buildExplorationStartRequestCore(state, options);
}
