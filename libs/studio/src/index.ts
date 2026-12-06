// Public front door for `@dotwork/studio` — the portable Dotwork Studio SDK.
//
// Exposes ONLY the clean, host-agnostic surface:
// - `<DotworkStudio />` (`DotworkStudioProps`, `DotworkStudioHandle`)
// - `DotworkSessionClient` (HTTP/SSE session client for `dotwork-server`)
// - `createRenderProject`, `createBrushworkProject` (clean project factories)
// - Public session & trigger DTO types
//
// Internal state-machine & domain-engine composition lives under `@dotwork/studio/host`.

export {
  DotworkStudio,
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  type DotworkStudioHandle,
  type DotworkStudioProps,
  type StudioProject,
} from './DotworkStudio.tsx';

export { DotworkSessionClient } from './session/client.ts';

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
