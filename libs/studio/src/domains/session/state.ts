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

export type SessionSliceState = {
  staging: StagingSet;
  pcTree: PcLayerTree | null;
  activePcPath: string | null;
  pcPages: PcEntryInfo[];
  pcProjectIndex: PcProjectIndex | null;
  previewRevision: number;
  collaborators: ParticipantPresence[];
  followingPeerId: string | null;
  liveAgentSteps: SessionAgentStepItem[];
  sketchingPath: boolean;
  gesturePath: Array<[number, number]>;
  filmstripFrames: SessionFilmstripFrame[];
  filmstripLoading: boolean;
  refactorSuggestions: PcRefactorSuggestion[];
  doodleStrokes: DoodleStroke[];
  doodleMode: 'off' | 'stroke' | 'arrow';
  doodleVisibility: 'show' | 'dim' | 'hide';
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
  liveAgentSteps: [],
  sketchingPath: false,
  gesturePath: [],
  filmstripFrames: [],
  filmstripLoading: false,
  refactorSuggestions: [],
  doodleStrokes: [],
  doodleMode: 'off',
  doodleVisibility: 'show',
};
