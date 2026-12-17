// Pure Desktop media, source, Paperclip index, conversation, and history domain types.
// Kept strictly out of React view files so `.machine` specs and IO modules never depend on UI components.

export type SourceRole =
  | 'subject'
  | 'style-ref'
  | 'motion-ref'
  | 'palette-ref'
  | 'audio'
  | 'note'
  | 'unknown';

export interface DerivedArtifact {
  kind: string;
  path: string;
  mediaType: string;
  width?: number | null;
  height?: number | null;
}

export interface ProjectSourceItem {
  id: string;
  filename: string;
  mediaType: string;
  role: SourceRole;
  storage: 'embedded' | 'linked';
  embeddedPath?: string | null;
  externalPath?: string | null;
  bytesLen: number;
  sha256: string;
  width?: number | null;
  height?: number | null;
  durationSecs?: number | null;
  palette: string[];
  derived: DerivedArtifact[];
  note?: string | null;
}

export interface StyleOption {
  id: string;
  label: string;
  target: string;
  badge: string;
  description: string;
  recommended: boolean;
  previewKind?: string;
}

export interface StyleSuggestionSet {
  prompt: string;
  palette: string[];
  options: StyleOption[];
}

export interface PcEntrypoint {
  id: string;
  path: string;
  target: string;
  label: string;
  active: boolean;
}

export interface ConversationMessage {
  id: string;
  atMs: number;
  role: string;
  author: string;
  text: string;
  sourceIds?: string[];
  pcFilesTouched?: string[];
  rev?: number | null;
  styleId?: string | null;
}

export interface OpenedTabInfo {
  path: string;
  title: string;
  sessionId: string;
  endpoint: string;
  renderModuleId: string | null;
  engine: string;
  targetId?: string;
  activePcPath?: string;
  reloadNonce?: number;
  isBlank?: boolean;
}

export interface PcIndexSummary {
  tokenFiles: Array<{ path: string; tokens: Record<string, unknown> }>;
  styleLibraries: Array<{ path: string; target: string; styles: string[]; triggers: string[] }>;
  canvases: Array<{ path: string; target: string; label: string; components: string[] }>;
  embeddableWidgets: Array<{ path: string; target: string; component: string }>;
  allTokens: Record<string, unknown>;
}

export interface CreatedFromMediaReply {
  opened: OpenedTabInfo;
  sources: ProjectSourceItem[];
  styleSuggestions: StyleSuggestionSet;
}

export interface SynthesisProgressState {
  styleId: string;
  styleLabel: string;
  stages: string[];
  activeIdx: number;
  progress: number;
  detail?: string | null;
  previewDataUrl?: string | null;
}

export interface PcDiagnostic {
  severity: 'error' | 'warning';
  file: string;
  line: number;
  col: number;
  code: string;
  message: string;
  hint?: string | null;
}

export interface HistoryCheckpointItem {
  id: string;
  rev: number;
  atMs: number;
  label: string;
  by: 'user' | 'ai';
  author: string;
  styleId?: string | null;
  engine?: string | null;
  renderModuleId?: string | null;
}
