import type { FieldLockItem } from './fieldLocks.ts';
import type {
  ActiveBeaconState,
  FollowModeState,
  OffscreenNudge,
  ViewRestoreSnapshot,
} from '../../session/attentionTypes.ts';
import type {
  DoodleStroke,
  ParticipantPresence,
  PcEntryInfo,
  PcLayerTree,
  PcProjectIndex,
  StagingSet,
  StudioRecentEdit,
} from '../../session/types.ts';

export type SessionAgentStepItem = {
  step: number;
  action: string;
  label: string;
  detail?: string;
  ok: boolean;
};

export type SessionFilmstripFrame = {
  time: number;
  url: string;
};

export type SessionSynthesisProgress = {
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
};

export type SessionSwarmWorker = {
  workerId: string;
  name: string;
  model?: string | null;
  status: 'running' | 'committed' | 'cancelled' | 'failed';
  elapsedMs?: number;
};

export type SessionSwarmState = {
  runId: string;
  mode: string;
  workers: SessionSwarmWorker[];
};

export type SessionPendingArtboard = {
  id: string;
  name: string;
  file?: string | null;
  frame: [number, number, number, number];
  agentName: string;
  model?: string | null;
  label?: string | null;
  runId?: string | null;
  workerId?: string | null;
  phase: 'loading' | 'settling';
  startedAtMs: number;
};

export type SessionSliceState = {
  staging: StagingSet;
  pcTree: PcLayerTree | null;
  activePcPath: string | null;
  pcPages: PcEntryInfo[];
  pcProjectIndex: PcProjectIndex | null;
  previewRevision: number;
  collaborators: ParticipantPresence[];
  followingPeerId: string | null;
  followMode: FollowModeState;
  activeBeacon: ActiveBeaconState | null;
  attentionNudge: OffscreenNudge | null;
  backStack: ViewRestoreSnapshot[];
  mutedSteeringPeers: string[];
  liveAgentSteps: SessionAgentStepItem[];
  activeSwarm: SessionSwarmState | null;
  pendingArtboards: SessionPendingArtboard[];
  filmstripFrames: SessionFilmstripFrame[];
  filmstripLoading: boolean;
  doodleStrokes: DoodleStroke[];
  doodleMode: 'off' | 'stroke' | 'arrow';
  doodleColor: string;
  /** True after the AI fulfills the current canvas sketch; gently dims ink until cleared, shown, or drawn again. */
  doodlesDimmed: boolean;
  synthesisProgress: SessionSynthesisProgress | null;
  readCursorsByThread: Record<string, Record<string, string>>;
  recentEdits: StudioRecentEdit[];
  fieldLocks: FieldLockItem[];
};

export const initialSessionState: SessionSliceState = {
  staging: { proposals: [], previewingId: null },
  pcTree: null,
  activePcPath: null,
  pcPages: [],
  pcProjectIndex: null,
  previewRevision: 0,
  collaborators: [],
  followingPeerId: null,
  followMode: { kind: 'off' },
  activeBeacon: null,
  attentionNudge: null,
  backStack: [],
  mutedSteeringPeers: [],
  liveAgentSteps: [],
  activeSwarm: null,
  pendingArtboards: [],
  filmstripFrames: [],
  filmstripLoading: false,
  doodleStrokes: [],
  doodleMode: 'off',
  doodleColor: '#6ee7b7',
  doodlesDimmed: false,
  synthesisProgress: null,
  readCursorsByThread: {},
  recentEdits: [],
  fieldLocks: [],
};
