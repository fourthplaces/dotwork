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
  PcRefactorSuggestion,
  StagingSet,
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
  filmstripFrames: SessionFilmstripFrame[];
  filmstripLoading: boolean;
  refactorSuggestions: PcRefactorSuggestion[];
  doodleStrokes: DoodleStroke[];
  doodleMode: 'off' | 'stroke' | 'arrow';
  doodleColor: string;
  /** True after the AI fulfills the current canvas sketch; gently dims ink until cleared, shown, or drawn again. */
  doodlesDimmed: boolean;
  synthesisProgress: SessionSynthesisProgress | null;
  readCursorsByThread: Record<string, Record<string, string>>;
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
  filmstripFrames: [],
  filmstripLoading: false,
  refactorSuggestions: [],
  doodleStrokes: [],
  doodleMode: 'off',
  doodleColor: '#6ee7b7',
  doodlesDimmed: false,
  synthesisProgress: null,
  readCursorsByThread: {},
};
