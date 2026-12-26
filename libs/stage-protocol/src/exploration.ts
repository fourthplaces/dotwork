/**
 * Universal Creative Engine Exploration & Synthesis Protocol (`v1`).
 *
 * Mirrors `dotwork-server::exploration::protocol` cleanly so Desktop Studio, Mobile Web,
 * CLI, and external clients consume the exact same zero-leakage seam across Brushwork,
 * HTML/CSS, Lottie, Skin/Shaders, 3D, and any future custom engine.
 */

export const EXPLORATION_PROTOCOL_VERSION = 1;

export type ExplorationInputKind =
  | 'doodle'
  | 'motion_arrows'
  | 'image'
  | 'text'
  | 'selection'
  | 'taste'
  | 'candidate';

export interface ExplorationInputRef {
  kind: ExplorationInputKind;
  digest?: string;
  mediaType?: string;
  label?: string;
  text?: string;
  candidateId?: string;
  candidateRevision?: number;
  metadata?: unknown;
}

export type EngineControlKind = 'slider' | 'pills' | 'toggle' | 'color' | 'select';
export type ControlEffect = 'live' | 'reroll';

export interface EngineControlOption {
  value: string;
  label: string;
}

/** Engine-declared knob rendered generically inside Chat / Explore bars (Wall 20 compliant). */
export interface EngineControlSpec {
  id: string;
  label: string;
  kind: EngineControlKind;
  effect: ControlEffect;
  liveBinding?: string;
  defaultValue: unknown;
  min?: number;
  max?: number;
  step?: number;
  options?: EngineControlOption[];
  group?: string;
}

export interface VisionGuarantees {
  subjectCutout: boolean;
  layerDecomposition: boolean;
  maxLayers: number;
  supportsIndependentLayers: boolean;
}

export interface EngineOffer {
  targetId: string;
  executorVersion: string;
  label: string;
  description?: string;
  acceptedInputs: ExplorationInputKind[];
  outputProfiles: string[];
  count: { default: number; min: number; max: number };
  steering: {
    supportsDrift: boolean;
    supportsReferencePull: boolean;
    supportsSelectionScope: boolean;
    supportsMultiParentBlend: boolean;
  };
  controls: EngineControlSpec[];
  availability: 'available' | 'degraded' | 'unavailable';
  limitations?: string[];
}

export interface ExplorationCandidateRef {
  candidateId: string;
  revision: number;
  continuation?: string;
}

export interface ExplorationSelectionRef {
  nodeId?: string;
  sourceFile?: string;
  layerId?: string;
  region?: { x: number; y: number; width: number; height: number };
  label?: string;
}

export interface ExplorationSteering {
  drift?: number;
  referencePull?: number;
  selection?: ExplorationSelectionRef;
  lockCheckpoint?: string;
}

export interface ExplorationArtifactRef {
  digest: string;
  mediaType: string;
  byteLength: number;
  role: 'study' | 'poster' | 'playable' | 'source' | 'checkpoint';
  format: string;
  formatVersion: number;
  requires?: string[];
}

export interface ExplorationCheckpointOffer {
  ref: string;
  label: string;
  description?: string;
}

export interface ExplorationCandidate {
  id: string;
  revision: number;
  targetId: string;
  label: string;
  readiness: 'study' | 'preview' | 'ready';
  artifacts: ExplorationArtifactRef[];
  checkpoints: ExplorationCheckpointOffer[];
  controls?: EngineControlSpec[];
  continuation: string;
  draftTakeRef?: string;
  activePcPath?: string;
  parentCandidateId?: string;
  parentRevision?: number;
  lockedCheckpoint?: string;
}

export interface ExplorationTasteSnapshot {
  version: number;
  summary: string;
  keep: string[];
  avoid: string[];
  anchors: ExplorationArtifactRef[];
}

export interface ExplorationTasteDelta {
  addKeep?: string[];
  addAvoid?: string[];
  summaryPatch?: string;
}

export interface ExplorationReflectionDiff {
  cut?: string[];
  keep?: string[];
  shift?: string[];
}

export type ExplorationEngineEvent =
  | { type: 'progress'; slot?: number; label: string; detail?: string; fraction?: number }
  | {
      type: 'reflection';
      summary: string;
      interpretation?: string;
      diff?: ExplorationReflectionDiff;
      editableInterpretation?: boolean;
    }
  | { type: 'clarifier'; id: string; question: string; options: string[] }
  | { type: 'candidate'; slot: number; candidate: ExplorationCandidate }
  | { type: 'tasteProposal'; summary: string; delta: ExplorationTasteDelta }
  | { type: 'failed'; slot: number; code: string; message: string; retryable: boolean }
  | { type: 'complete' };

export interface ExplorationEventEnvelope {
  protocolVersion: number;
  explorationId: string;
  runId: string;
  generation: number;
  sequence: number;
  slot?: number;
  attempt: number;
  candidateId?: string;
  candidateRevision?: number;
  event: ExplorationEngineEvent;
}

export interface StartExplorationRequest {
  explorationId?: string;
  targetId: string;
  /** Optional per-slot targets for heterogeneous cross-medium galleries in one exploration tree. */
  slotTargets?: string[];
  inputs?: ExplorationInputRef[];
  base?: ExplorationCandidateRef;
  instruction?: string;
  interpretationOverride?: string;
  clarifierAnswers?: Record<string, string>;
  count?: number;
  nonce?: string;
  intent?: 'generate' | 'continue';
  fidelity?: 'preview' | 'full';
  /** Surface dialogue policy: 'autonomous' (e.g. mobile one-tap) vs 'collaborative' (desktop studio clarifiers). */
  interactionMode?: 'autonomous' | 'collaborative';
  steering?: ExplorationSteering;
  controls?: Record<string, unknown>;
  outputProfiles?: string[];
  muteTaste?: boolean;
  idempotencyKey?: string;
}

export interface ExplorationSlotRecord {
  slot: number;
  attempt: number;
  status: 'queued' | 'running' | 'ready' | 'failed' | 'cancelled';
  candidateId?: string;
  latestRevision?: number;
  errorCode?: string;
  errorMessage?: string;
}

export interface StartExplorationAck {
  protocolVersion: number;
  explorationId: string;
  runId: string;
  generation: number;
  targetId: string;
  intent: 'generate' | 'continue';
  fidelity: 'preview' | 'full';
  slots: ExplorationSlotRecord[];
  baseEpoch: number;
  baseRev: number;
  baseTreeSha256: string;
  idempotentReplay: boolean;
}

export interface PromoteCandidateRequest {
  explorationId: string;
  candidateId: string;
  candidateRevision: number;
  expectedBaseRev?: number;
  expectedTreeSha256?: string;
  forceReconcile?: boolean;
  label?: string;
  idempotencyKey?: string;
}

export interface PromoteReceipt {
  explorationId: string;
  candidateId: string;
  candidateRevision: number;
  committedRev: number;
  committedTreeSha256: string;
  promotedAtMs: number;
}
