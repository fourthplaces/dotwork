import type { BookDocument } from '@dotwork/particle-host/protocol';

export type CatalogEvent =
  | {
      type: 'catalog/bookLoadStarted';
      projectId: string;
      branchId?: string;
      progressText: string;
      progressDetail?: string;
      progressValue?: number | null;
    }
  | {
      type: 'catalog/bookLoadProgress';
      projectId: string;
      detail: string;
      value: number | null;
    }
  | {
      type: 'catalog/bookLoaded';
      projectId: string;
      branchId?: string;
      book: BookDocument;
      sceneIndex: number;
      suggestedLook?: string | null;
    }
  | { type: 'catalog/bookLoadFailed'; projectId: string; said: string }
  | { type: 'catalog/thumbnailReady'; projectId: string; url: string };
