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
import type {
  SessionAgentStepItem,
  SessionFilmstripFrame,
  SessionSynthesisProgress,
} from './state.ts';

export type SessionDomainEvent =
  | { type: 'session/stagingUpdated'; staging: StagingSet }
  | { type: 'session/stagingPreviewChanged'; previewingId: string | null }
  | { type: 'session/stagingCleared' }
  | { type: 'session/pcTreeUpdated'; tree: PcLayerTree | null }
  | { type: 'session/activePcPathChanged'; path: string | null }
  | { type: 'session/pcPagesLoaded'; entries: PcEntryInfo[]; index: PcProjectIndex | null }
  | { type: 'session/pcPagesRefreshRequested' }
  | { type: 'session/previewRevisionBumped' }
  | { type: 'session/collaboratorsUpdated'; collaborators: ParticipantPresence[] }
  | { type: 'session/followPeerToggled'; peerId: string | null }
  | { type: 'session/autoFollowToggled' }
  | { type: 'session/followResumed' }
  | { type: 'session/followModeUpdated'; mode: FollowModeState }
  | { type: 'session/attentionBeaconSet'; beacon: ActiveBeaconState | null }
  | { type: 'session/attentionNudgeSet'; nudge: OffscreenNudge | null }
  | { type: 'session/backSnapshotPushed'; snapshot: ViewRestoreSnapshot }
  | { type: 'session/backSnapshotPopped' }
  | { type: 'session/steeringPeerMuted'; peerId: string }
  | { type: 'session/agentStepReceived'; step: SessionAgentStepItem }
  | { type: 'session/agentStepsCleared' }
  | { type: 'ui/filmstripCaptureStarted' }
  | { type: 'session/filmstripCaptured'; frames: SessionFilmstripFrame[] }
  | { type: 'ui/filmstripCleared' }
  | { type: 'session/refactorSuggestionsReceived'; suggestions: PcRefactorSuggestion[] }
  | { type: 'ui/refactorSuggestionDismissed'; suggestionId: string }
  | { type: 'session/doodleStrokesReplaced'; strokes: DoodleStroke[] }
  | { type: 'session/doodleStrokeUpserted'; stroke: DoodleStroke }
  | { type: 'session/doodleStrokeErased'; strokeId: string }
  | { type: 'session/doodleCleared'; docPath?: string | null }
  | { type: 'ui/doodleModeChanged'; mode: 'off' | 'stroke' | 'arrow' }
  | { type: 'ui/doodleColorChanged'; color: string }
  | { type: 'ui/doodlesDimmedToggled'; dimmed?: boolean }
  | { type: 'session/synthesisProgressReceived'; progress: SessionSynthesisProgress | null }
  | { type: 'session/synthesisProgressCleared' }
  | { type: 'session/workspaceCommitted' }
  | { type: 'session/readCursorsUpdated'; threadId: string; cursors: Record<string, string> };
