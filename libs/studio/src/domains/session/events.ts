import type { ParticipantPresence, PcLayerTree, StagingSet } from '../../session/types.ts';
import type { SessionAgentStepItem, SessionFilmstripFrame } from './state.ts';

export type SessionDomainEvent =
  | { type: 'session/stagingUpdated'; staging: StagingSet }
  | { type: 'session/stagingPreviewChanged'; previewingId: string | null }
  | { type: 'session/stagingCleared' }
  | { type: 'session/pcTreeUpdated'; tree: PcLayerTree | null }
  | { type: 'session/collaboratorsUpdated'; collaborators: ParticipantPresence[] }
  | { type: 'session/followPeerToggled'; peerId: string | null }
  | { type: 'session/agentStepReceived'; step: SessionAgentStepItem }
  | { type: 'session/agentStepsCleared' }
  | { type: 'ui/sketchPathToggled' }
  | { type: 'ui/gesturePathSet'; points: Array<[number, number]> }
  | { type: 'ui/gesturePathCleared' }
  | { type: 'ui/filmstripCaptureStarted' }
  | { type: 'session/filmstripCaptured'; frames: SessionFilmstripFrame[] }
  | { type: 'ui/filmstripCleared' };
