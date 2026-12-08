export type EscalationItem = {
  id: string;
  projectId: string;
  projectTitle?: string;
  entityId?: string | null;
  title: string;
  userRequest?: string;
  whyBlocked?: string;
  proposedRule?: string;
  status: 'open' | 'resolved' | 'dismissed';
  createdAt?: string;
  updatedAt?: string;
};

export type DesignerTurnPhase = 'drafting' | 'watching' | 'refining';

export type QueuedMessageAttachment = {
  id: string;
  name: string;
  url: string;
  kind?: string;
};

export type QueuedMessage = {
  id: string;
  projectId: string;
  entityId: string | null;
  pinId: string | null;
  text: string;
  attachments: QueuedMessageAttachment[];
  queuedAt: string;
};

export type DesignerState = {
  ready: boolean;
  provider: string | null;
  model: string | null;
  turn: null | {
    callId: string;
    projectId: string;
    targetEntityId: string | null;
    pinId?: string | null;
    phase: DesignerTurnPhase;
  };
  queuedMessages: QueuedMessage[];
  escalations: EscalationItem[];
};

export const initialDesignerState: DesignerState = {
  ready: false,
  provider: null,
  model: null,
  turn: null,
  queuedMessages: [],
  escalations: [],
};
