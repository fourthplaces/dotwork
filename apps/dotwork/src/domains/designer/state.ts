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

export type DesignerState = {
  ready: boolean;
  provider: string | null;
  model: string | null;
  turn: null | {
    callId: string;
    projectId: string;
    targetEntityId: string | null;
    phase: DesignerTurnPhase;
  };
  escalations: EscalationItem[];
};

export const initialDesignerState: DesignerState = {
  ready: false,
  provider: null,
  model: null,
  turn: null,
  escalations: [],
};
