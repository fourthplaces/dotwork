import type { ParticipantPresence, PcLayerTree, StagingSet } from '../../session/types.ts';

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
  collaborators: ParticipantPresence[];
  followingPeerId: string | null;
  liveAgentSteps: SessionAgentStepItem[];
  sketchingPath: boolean;
  gesturePath: Array<[number, number]>;
  filmstripFrames: SessionFilmstripFrame[];
  filmstripLoading: boolean;
};

export const initialSessionState: SessionSliceState = {
  staging: { proposals: [], previewingId: null },
  pcTree: null,
  collaborators: [],
  followingPeerId: null,
  liveAgentSteps: [],
  sketchingPath: false,
  gesturePath: [],
  filmstripFrames: [],
  filmstripLoading: false,
};
