export type OverlayViewMode = 'draft' | 'disk';

/** Four-identity mount discrimination propagated end-to-end across bundler-core & Vite HMR (Contract 5.2). */
export type MountRefIdentity =
  | 'implicit-default'
  | 'explicit-main'
  | 'explicit-default-take'
  | 'foreign-take';

export interface LiveDraftCapabilities {
  liveView: boolean;
  legacyEvents: boolean;
  foreignTakeLiveView: boolean;
}

export interface LiveDraftChangedPath {
  path: string;
  changeKind: 'added' | 'modified' | 'removed';
  sha256: string;
  beforeSha256?: string;
  mediaType?: string;
  diskPath?: string | null;
}

export interface LiveDraftManifest {
  authorityInstanceId?: string;
  sessionId: string;
  sessionIncarnation?: number | string;
  manifestVersion?: number;
  projectionGen?: number;
  refName: string;
  refExists?: boolean;
  capabilities?: LiveDraftCapabilities;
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
  reason?: 'capacity_exceeded' | 'ref_not_found' | 'retired';
  authorityInstanceId?: string;
  sessionIncarnation?: number | string;
  projectionGen?: number;
  refExists?: boolean;
  pcPath: string;
  refName: string;
  treeSha256: string;
  js?: string;
  tsx?: string;
  css?: string;
  dts?: string;
  components?: Array<{ name: string; variants: string[] }>;
  /** Compiler-resolved transitive `.pc` dependencies from Paperclip `PcGraph` (Contract 5.2). */
  dependencies?: string[];
  globalStyles?: string[];
  error?: string;
}

export interface OverlayUpdateEvent {
  kind: 'draft_updated' | 'draft_saved' | 'draft_discarded' | 'compare_toggled' | 'session_closed';
  treeSha256: string;
  mode: OverlayViewMode;
  changedPaths: string[];
  liveCssPatch?: Record<string, string>;
  refName?: string;
  resolvedRef?: string;
  mountIdentity?: MountRefIdentity;
  sessionId?: string;
}
