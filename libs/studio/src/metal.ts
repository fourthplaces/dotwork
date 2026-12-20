// Zero-React public entrypoint for `@dotwork/studio/metal`.
// Mounts Dotwork Studio directly via Paperclip Metal + Tinkertank `.machine` + `@dotwork/pc-dom`
// with ZERO `react` or `react-dom` imports anywhere in the transitive graph.

export { mountDotworkStudio, type MountedDotworkStudio } from './mountStudioApp.ts';
export { loadCustomEnginePlugin } from '@dotwork/code-runtime';
export {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  type StudioProject,
} from './app/projectFactories.ts';
export type {
  DotworkStudioHandle,
  DotworkStudioProps,
  StudioSelectionContext,
} from './studio/studioTypes.ts';
export {
  createMachineGroup,
  type ClockPort,
  type ContextBus,
  type MachineGroup,
} from './machines/runtime.ts';
export {
  createWebLaunchContext,
  type WebLaunchContextHandle,
  type WebLaunchUiView,
  type WebSessionPayload,
} from './machines/contexts/webLaunch.gen.ts';
export { webLaunchPure } from './machines/contexts/webLaunch.pure.ts';
export { webLaunchIo, type WebLaunchHostPort } from './machines/contexts/webLaunch.io.ts';
export { DotworkSessionClient } from './session/client.ts';
export {
  createWebAttentionAdapter,
  dispatchStudioDeepLink,
  DOTWORK_DEEP_LINK_EVENT,
} from './session/webAttentionAdapter.ts';
export type {
  ExportDotworkResult,
  StudioCapabilities,
  StudioEvent,
  StudioExportProgress,
  StudioFocus,
  StudioSessionSnapshot,
} from './session/types.ts';
export {
  createStageTelemetryBus,
  getStageTelemetrySnapshot,
  publishStageTelemetry,
  resetStageTelemetry,
  subscribeStageTelemetry,
  type StageTelemetryBus,
  type StageTelemetrySnapshot,
} from './app/telemetryBus.ts';
