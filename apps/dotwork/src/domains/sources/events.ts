import type { SourceItem } from './state.ts';

export type SourcesEvent =
  | { type: 'ui/doodleSaved'; projectId: string | null; title: string; dataUrl: string }
  | { type: 'store/sourcesLoaded'; items: SourceItem[] }
  | { type: 'store/sourceSaved'; callId: string; source: SourceItem };
