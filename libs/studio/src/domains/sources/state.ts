export type SourceItem = {
  id: string;
  projectId?: string | null;
  title: string;
  url: string;
  kind: 'image' | 'doodle' | 'pdf-page' | 'other';
  at: string;
};

export type SourcesState = {
  items: SourceItem[];
};

export const initialSourcesState: SourcesState = {
  items: [],
};
