import type { ChatRunSettings, DesignerModelOption } from '../../session/types.ts';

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

/**
 * Explicit composer responder routing mode (eliminates silent split-brain between built-in
 * Designer, connected external MCP agents, and human Room threads):
 * - `'auto'` (default): external agent if one is active, else built-in fast designer
 * - `'built-in'`: always run Studio's built-in fast designer (even if Claude/Cursor is connected)
 * - `'external-agent'`: always route to connected external MCP agent (queued in Room inbox)
 * - `'room-only'`: post as a Room discussion note without invoking any AI automatically
 */
export type ResponderMode = 'auto' | 'built-in' | 'external-agent' | 'room-only';

/** Single source of truth used by both `designerReducer` and `designerEngine`. */
export function shouldBuiltInDesignerHandle(
  mode: ResponderMode,
  hasLiveAgent: boolean,
  text: string,
): boolean {
  const explicitInvoke = /\B@(chat|designer)\b/i.test(text);
  if (mode === 'built-in') return true;
  if (mode === 'external-agent' || mode === 'room-only') return explicitInvoke;
  return !hasLiveAgent || explicitInvoke;
}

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

export type ChatRunSettingsPatch = Partial<ChatRunSettings>;

export const DEFAULT_CHAT_RUN_SETTINGS: ChatRunSettings = {
  mode: 'auto',
  count: 2,
  variationAxis: 'layout',
  workerModels: [],
  experimentBold: false,
};

export function mergeChatRunSettings(
  current: ChatRunSettings,
  patch: ChatRunSettingsPatch,
): ChatRunSettings {
  return {
    ...current,
    ...patch,
    count: Math.max(1, Math.min(6, patch.count ?? current.count)),
    workerModels: patch.workerModels ? [...patch.workerModels] : current.workerModels,
  };
}

export type DesignerState = {
  ready: boolean;
  provider: string | null;
  model: string | null;
  fastModel: string | null;
  availableModels: DesignerModelOption[];
  runSettings: ChatRunSettings;
  responderMode: ResponderMode;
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
  fastModel: null,
  availableModels: [],
  runSettings: DEFAULT_CHAT_RUN_SETTINGS,
  responderMode: 'auto',
  turn: null,
  queuedMessages: [],
  escalations: [],
};
