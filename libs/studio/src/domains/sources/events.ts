export type SourcesEvent =
  | { type: 'ui/doodleSaved'; projectId: string | null; title: string; dataUrl: string };
