import type {
  BlobRef,
  MessageBlock,
  RoomEntryKind,
  RoomStepMeta,
  ThreadAnchor,
  ThreadClaimView,
  ThreadParticipantActivity,
} from '../../session/types.ts';

export type AttachmentRef = {
  id: string;
  name: string;
  url: string;
  kind?: string;
};

export type VariationChoice = {
  id: string;
  label: string;
  url: string;
};

export type QuickReplyChoice = {
  label: string;
  prompt: string;
};

export type NoteAgentStep = {
  step: number;
  action: string;
  label: string;
  detail?: string;
  ok: boolean;
};

export type NoteReply = {
  id: string;
  author: 'user' | 'designer';
  authorName?: string;
  kind?: RoomEntryKind;
  text: string;
  at: string;
  txId?: string | null;
  txGroupId?: string | null;
  rev?: number | null;
  step?: RoomStepMeta | null;
  streaming?: boolean;
  pcFilesTouched?: string[];
  images?: Array<{ label: string; url: string }>;
  choices?: VariationChoice[];
  selectedChoiceId?: string | null;
  quickReplies?: QuickReplyChoice[];
  attachments?: BlobRef[];
  blocks?: MessageBlock[];
  reactions?: Record<string, string[]>;
  agentSteps?: NoteAgentStep[];
  patchSummary?: string | null;
};

export type NoteItem = {
  id: string;
  /** Local optimistic `note-*` id before/after reconciliation with a server-minted Room `msg-*` id. */
  clientNoteId?: string;
  projectId: string;
  entityId?: string | null;
  stage?: string;
  pin?: { x: number; y: number } | null;
  anchor?: ThreadAnchor | null;
  threadVersion?: number;
  activeClaim?: ThreadClaimView | null;
  activeParticipants?: ThreadParticipantActivity[];
  entryCount?: number;
  isRoomBacked?: boolean;
  txId?: string | null;
  isRule?: boolean;
  isSeed?: boolean;
  resolved?: boolean;
  text: string;
  at: string;
  attachments?: AttachmentRef[];
  blobAttachments?: BlobRef[];
  blocks?: MessageBlock[];
  reactions?: Record<string, string[]>;
  replies: NoteReply[];
};

export type NotesState = {
  items: NoteItem[];
  showCompleted: boolean;
  attachments: AttachmentRef[];
};

export const initialNotesState: NotesState = {
  items: [],
  showCompleted: false,
  attachments: [],
};
