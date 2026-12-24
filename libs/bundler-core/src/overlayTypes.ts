export type OverlayViewMode = 'draft' | 'disk';

export interface LiveDraftChangedPath {
  path: string;
  changeKind: 'added' | 'modified' | 'removed';
  sha256: string;
  beforeSha256?: string;
  mediaType?: string;
  diskPath?: string | null;
}

export interface LiveDraftManifest {
  sessionId: string;
  refName: string;
  hasDraft: boolean;
  unsavedBeats: number;
  mainBeatId: string;
  mainTreeSha256: string;
  draftBeatId?: string | null;
  draftTreeSha256?: string | null;
  changedPaths: LiveDraftChangedPath[];
  pcFiles: string[];
  pcKeyMode?: 'project-relative' | 'dir-relative';
  pcDirs?: string[];
  designerReady: boolean;
  designerProvider: string;
  designerModel: string;
  projectRoot?: string | null;
}

export type LiveDraftManifestVal = LiveDraftManifest;

export interface CompiledPcModule {
  ok: boolean;
  pcPath: string;
  refName: string;
  treeSha256: string;
  js?: string;
  tsx?: string;
  css?: string;
  dts?: string;
  components?: Array<{ name: string; variants: string[] }>;
  error?: string;
}

export interface OverlayUpdateEvent {
  kind: 'draft_updated' | 'draft_saved' | 'draft_discarded' | 'compare_toggled';
  treeSha256: string;
  mode: OverlayViewMode;
  changedPaths: string[];
  liveCssPatch?: Record<string, string>;
  refName?: string;
  sessionId?: string;
}
