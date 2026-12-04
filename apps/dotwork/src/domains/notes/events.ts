import type { AttachmentRef, NoteItem } from './state.ts';

export type NotesEvent =
  | { type: 'ui/pinSubmitted'; projectId: string; text: string; isRule: boolean; x: number; y: number; entityId: string | null }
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
  | { type: 'store/notesLoaded'; items: NoteItem[] }
  | { type: 'store/notesSaved'; callId: string };
