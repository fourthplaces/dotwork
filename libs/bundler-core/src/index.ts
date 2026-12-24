export {
  connectOrSpawnDaemon,
  resolveDotworkBinary,
  resolveProjectRoot,
  resolveRepoRoot,
  resolveStudioDir,
  type DaemonHandle,
  type DotworkDaemonOptions,
} from './daemon.ts';
export {
  DraftOverlayController,
  type CompiledPcModule,
  type LiveDraftChangedPath,
  type LiveDraftManifest,
  type OverlayStateView,
  type OverlayUpdateEvent,
  type OverlayViewMode,
} from './overlay.ts';
export {
  type LiveDraftCapabilities,
  type MountRefIdentity,
} from './overlayTypes.ts';
export {
  connectFetchSse,
  parseSseBuffer,
  type FetchSseHandle,
  type FetchSseOptions,
  type SseFrame,
} from './sseTransport.ts';
export { DraftOverlaySpec } from './machines/contexts/draftOverlay.gen.ts';
export { draftOverlayPure } from './machines/contexts/draftOverlay.pure.ts';
export { stampJsxSourceAttributes } from './jsxSourceStamp.ts';
