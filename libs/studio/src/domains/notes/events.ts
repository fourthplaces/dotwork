import type {
  DoodleStrokeKind,
  LiveDoodleStroke,
  RoomMessage,
  RoomThread,
  ThreadAnchor,
} from '../../session/types.ts';
import type { AttachmentRef, NoteItem } from './state.ts';

export type NotesEvent =
  | {
      type: 'ui/pinSubmitted';
      projectId: string;
      text: string;
      isRule: boolean;
      x: number;
      y: number;
      worldX?: number;
      worldY?: number;
      anchor?: ThreadAnchor | null;
      entityId: string | null;
    }
  | {
      type: 'ui/pinResolved';
      threadId: string;
      resolved: boolean;
    }
  | {
      type: 'ui/pinCancelRequested';
      threadId: string;
    }
  | {
      type: 'ui/pinRevertRequested';
      txId: string;
      txGroupId?: string | null;
    }
  | {
      type: 'ui/typingChanged';
      threadId: string;
      typing: boolean;
    }
  | {
      type: 'ui/promptAnswered';
      entryId: string;
      promptId: string;
      selectedIds?: string[];
      value?: number | null;
      note?: string | null;
    }
  | {
      type: 'ui/galleryItemSelected';
      entryId: string;
      galleryId: string;
      itemId: string;
    }
  | {
      type: 'ui/entryReacted';
      entryId: string;
      emoji: string;
    }
  | {
      type: 'ui/threadFileUploadRequested';
      threadId: string;
      file: File;
    }
  | {
      type: 'ui/threadReadMarked';
      threadId: string;
      lastEntryId: string;
    }
  | {
      type: 'ui/doodleLiveStrokeUpdated';
      stroke: LiveDoodleStroke | null;
    }
  | {
      type: 'ui/doodleStrokeCommitted';
      kind: DoodleStrokeKind;
      points: Array<[number, number]>;
      pointTimesMs?: number[];
      durationMs?: number;
      targetId?: string;
      targetLabel?: string;
      color?: string;
      width?: number;
      docPath?: string;
    }
  | { type: 'ui/doodleUndoRequested' }
  | { type: 'ui/doodleClearRequested' }
  | {
      type: 'ui/messageSubmitted';
      projectId: string;
      text: string;
      isRule: boolean;
      entityId: string | null;
      pinId: string | null;
      attachments: AttachmentRef[];
    }
  | { type: 'ui/attachmentAdded'; name: string; url: string; kind: string }
  | { type: 'ui/attachmentRemoved'; attachmentId: string }
  | {
      type: 'ui/variationPicked';
      noteId: string;
      replyId: string;
      choiceId: string;
      choiceLabel?: string;
      choiceUrl?: string;
    }
  | {
      type: 'notes/roomSynced';
      projectId: string;
      threads: RoomThread[];
      messages: RoomMessage[];
    }
  | {
      type: 'notes/roomEntryUpdated';
      projectId: string;
      message: RoomMessage;
    }
  | {
      type: 'notes/chatDeltaReceived';
      turnId: string;
      threadId?: string | null;
      text: string;
      streaming: boolean;
    }
  | { type: 'store/notesLoaded'; items: NoteItem[] }
  | { type: 'store/notesSaved'; callId: string };
