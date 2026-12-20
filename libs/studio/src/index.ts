// Public front door for `@dotwork/studio` — the portable Dotwork Studio SDK.
//
// Exposes ONLY the clean, host-agnostic surface:
// - `mountDotworkStudio` (`DotworkStudioProps`, `DotworkStudioHandle`, `MountedDotworkStudio`)
// - `DotworkSessionClient` (HTTP/SSE session client for `dotwork-server`)
// - `createRenderProject`, `createBrushworkProject` (clean project factories)
// - Public session & trigger DTO types
// - Dedicated 60fps stage telemetry bus (`telemetryBus`)

export {
  createStageTelemetryBus,
  publishStageTelemetry,
  resetStageTelemetry,
  getStageTelemetrySnapshot,
  subscribeStageTelemetry,
  type StageTelemetryBus,
  type StageTelemetrySnapshot,
} from './app/telemetryBus.ts';
export { useStageTelemetry } from './app/hooks.ts';

export { loadCustomEnginePlugin } from '@dotwork/code-runtime';

export { mountDotworkStudio, type MountedDotworkStudio } from './mountStudioApp.ts';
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

export { StudioMachineProvider, shallowEqual } from './app/hooks.ts';
export {
  createMachineGroup,
  type ClockPort,
  type ContextBus,
  type MachineGroup,
} from './machines/runtime.ts';
export { createMachineReactHooks } from './machines/react.ts';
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
  initialExplorationUiState,
  reduceExplorationUiState,
  selectActiveChatControls,
  selectActiveCheckpointOffers,
  selectActiveOffer,
  selectBuildStartRequest,
  selectCandidateHasPendingUpgrade,
  selectFocusedCandidate,
  type ExplorationCandidateTrack,
  type ExplorationClarifierState,
  type ExplorationReflectionState,
  type ExplorationTasteProposalState,
  type ExplorationUiEvent,
  type ExplorationUiState,
} from './domains/exploration/index.ts';
export {
  buildDeepLink,
  buildFocusUrl,
  encodeAttentionParams,
  parseAttentionFromUrl,
  parseAttentionParams,
} from './session/attentionUri.ts';
export {
  computeOffscreenEdgeIndicator,
  computeSafeViewportRect,
  computeSmartFraming,
} from './session/smartFraming.ts';
export {
  createStudioAttentionController,
  type AttentionControllerDeps,
  type StudioAttentionHandle,
} from './session/attentionController.ts';
export {
  createWebAttentionAdapter,
  dispatchStudioDeepLink,
  DOTWORK_DEEP_LINK_EVENT,
} from './session/webAttentionAdapter.ts';
export type {
  ActiveBeaconState,
  AttentionStop,
  FollowModeState,
  OffscreenNudge,
  PointerIntent,
  PresencePointer,
  PreviewFrame,
  SurfaceAttentionAdapter,
  SurfaceAttentionHostCallbacks,
  TargetRef,
  ViewRestoreSnapshot,
} from './session/attentionTypes.ts';
export {
  httpLiveView,
  watchLiveView,
  orderedList,
  reduceFrame,
  LiveViewError,
  type Codec,
  type ConversationLiveView,
  type Cursor,
  type FeedbackLiveItem,
  type FeedbackLiveView,
  type Frame,
  type LiveView,
  type PcTreeLiveView,
  type Snapshot,
  type Splice,
  type StagingLiveView,
} from './session/liveViews.ts';

export {
  createStudioCommandRegistry,
  createBuiltInStudioCommands,
  bindStudioKeymap,
  formatShortcutLabel,
  isWhenContextActive,
  type CommandCategory,
  type CommandListEntry,
  type CommandRegistry,
  type CommandWhen,
  type StudioCommand,
  type StudioCommandContext,
  type StudioCommandDescriptor,
} from './commands/registry.ts';

export type {
  ActivityStatus,
  CapturePlan,
  CapturedFramePayload,
  DesignerPatch,
  DesignerTurnResult,
  ExportDotworkResult,
  ParticipantActivity,
  ParticipantKind,
  ParticipantPresence,
  PcLayerKind,
  PcLayerNode,
  PcLayerTree,
  PcMutationOp,
  PlaybackFocus,
  StagingSet,
  StudioActiveDesign,
  StudioCapabilities,
  StudioDesignSummary,
  StudioDriverSpec,
  StudioEvent,
  StudioExportProgress,
  StudioFocus,
  StudioInterface,
  StudioParamSpec,
  StudioRoleSpec,
  StudioSessionSnapshot,
  StudioSlotSpec,
  StudioTrigger,
  VariationProposal,
  VisionRunResult,
} from './session/types.ts';
