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
  type OverlayUpdateEvent,
  type OverlayViewMode,
} from './overlay.ts';
export { stampJsxSourceAttributes } from './jsxSourceStamp.ts';
