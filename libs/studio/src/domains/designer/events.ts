import type { DotworkState } from '../../app/state.ts';
import type { ChatRunSettings } from '../../session/types.ts';
import type {
  DesignerTurnPhase,
  QueuedMessageAttachment,
  ResponderMode,
} from './state.ts';

type DesignerPatch = DotworkState['stage']['overridesByProject'][string]['designerPatches'][number];
type NoteReply = DotworkState['notes']['items'][number]['replies'][number];

export type DesignerEvent =
  | { type: 'designer/phaseChanged'; callId: string; phase: DesignerTurnPhase }
  | {
      type: 'designer/patchProposed';
      callId: string;
      projectId: string;
      patch: DesignerPatch;
      paintings?: Record<string, Record<string, unknown>>;
    }
  | { type: 'designer/turnFinished'; callId: string; noteId: string; reply: NoteReply }
  | { type: 'designer/turnFailed'; callId: string; said: string }
  | {
      type: 'ui/messageQueued';
      projectId: string;
      entityId: string | null;
      pinId: string | null;
      text: string;
      attachments?: QueuedMessageAttachment[];
    }
  | { type: 'ui/queuedMessageRemoved'; queueId: string }
  | {
      type: 'ui/queuedMessageSteered';
      queueId: string;
      projectId: string;
      entityId: string | null;
      pinId: string | null;
      text: string;
      attachments?: QueuedMessageAttachment[];
    }
  | { type: 'ui/turnCancelled' }
  | { type: 'ui/swarmWorkerCancelled'; runId: string; workerId: string }
  | { type: 'ui/swarmSettingsUpdated'; patch: Partial<ChatRunSettings> }
  | { type: 'ui/responderModeSelected'; mode: ResponderMode }
  | {
      type: 'ui/refinementFlagged';
      projectId: string;
      projectTitle: string;
      entityId: string | null;
      title: string;
      userRequest: string;
      whyBlocked: string;
    };
