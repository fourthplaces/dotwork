// Public TypeScript interfaces & engine dependency union for `<DotworkStudio />`.

import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { PersistedBoardSnapshot, RenderEnginePlugin } from '@dotwork/stage-protocol';
import type { CatalogEngineDeps } from '../domains/catalog/engine.ts';
import type { ChannelEngineDeps } from '../domains/session/channelEngine.ts';
import type { DesignerEngineDeps } from '../domains/designer/engine.ts';
import type { HostBridgeEngineDeps } from '../session/hostBridgeEngine.ts';
import type { LogEngineDeps } from '../domains/log/engine.ts';
import type { PipelineEngineDeps } from '../domains/pipeline/engine.ts';
import type { RoomEngineDeps } from '../domains/notes/roomEngine.ts';
import type { SessionEngineDeps } from '../domains/session/engine.ts';
import type { StageEngineDeps } from '../domains/stage/engine.ts';
import type { StageSessionSyncDeps } from '../domains/stage/pcSyncEngine.ts';
import type { StoreEngineDeps } from '../domains/store/engine.ts';
import type { WorkspaceEngineDeps } from '../domains/workspace/engine.ts';
import type { RightPanelTab } from '../domains/workspace/state.ts';
import type { StudioProject } from '../app/projectFactories.ts';
import type { CommandListEntry } from '../commands/registry.ts';
import type {
  ExportDotworkResult,
  ParticipantPresence,
  StudioExportProgress,
  StudioSessionSnapshot,
  StudioTrigger,
} from '../session/types.ts';

export type EmbeddedEngineDeps = CatalogEngineDeps &
  StageEngineDeps &
  StageSessionSyncDeps &
  StoreEngineDeps &
  DesignerEngineDeps &
  LogEngineDeps &
  RoomEngineDeps &
  PipelineEngineDeps &
  SessionEngineDeps &
  ChannelEngineDeps &
  HostBridgeEngineDeps &
  WorkspaceEngineDeps;

export interface DotworkStudioHandle {
  /** Captures a PNG data URL from the live WebGL2/WebGPU canvas for `.dotproj` thumbnails. */
  capturePreviewPng(): string | null;
  /** Async host-native PNG capture via `StageHost.captureFrame()` (supports WebGPU & DOM views). */
  capturePreviewPngAsync?(): Promise<string | null>;
  /** Exports the current design as a `.dotwork` bundle via the session endpoint or live host. */
  exportDotwork(): Promise<ExportDotworkResult | null>;
  /** Executes a registered Studio command by ID (e.g. from native OS menus or command palettes). */
  executeCommand(commandId: string): boolean;
  /** Lists all registered Studio commands with active-context flags & formatted shortcuts. */
  listCommands(): CommandListEntry[];
  /** Engages or clears Follow Mode on a collaborator matching `principalId` (or session `id`). */
  followPrincipal(principalId: string | null): void;
}

export interface DotworkStudioProps {
  /** The project to load inside the real Dotwork Studio canvas. */
  project: StudioProject;
  /** Optional custom Brushwork book loader (defaults to built-in Twin Orbs starter). */
  bookLoader?: (project: StudioProject) => Promise<BookDocument>;
  /** Optional persisted render-board snapshot to hydrate tuned dials/roles/scenes. */
  initialSnapshot?: PersistedBoardSnapshot | null;
  /** Optional active session ID on `dotwork-server`. */
  sessionId?: string;
  /** Optional host-provided per-session HTTP endpoint on `dotwork-server`. */
  endpoint?: string;
  /** Optional capabilities endpoint; defaults to `<parent-of-endpoint>/capabilities`. */
  capabilitiesEndpoint?: string;
  /** `'full'` (left + right panels open), `'slim'` (left panel collapsed for side-by-side embeds), or `'canvas'` (both sidebars collapsed for compact tiles). */
  layout?: 'full' | 'slim' | 'canvas';
  /** Host -> Studio active trigger/scene sync. */
  activeTrigger?: string | null;
  /** Studio -> Host callback when the user switches scenes/triggers inside the Studio. */
  onSelectTrigger?: (triggerId: string) => void;
  /** Studio -> Host callback exposing the active design's scenes & cues. */
  onTriggersChange?: (triggers: StudioTrigger[]) => void;
  /** Called when clicking the Home button in the Left Entities panel. */
  onBackHome?: () => void;
  /** Called when the user modifies dials, roles, layers, or canvases in this project. */
  onDirty?: () => void;
  /** Called when the user exports a `.dotwork` bundle. */
  onExportDotwork?: (result: ExportDotworkResult) => void | Promise<void>;
  /** Called with live non-blocking export progress updates (`preparing` -> `capturing` -> `encoding` -> `done` | `error`). */
  onExportProgress?: (progress: StudioExportProgress) => void;
  /** Called when collaborator or AI agent presence changes on this session. */
  onPresenceChange?: (participants: ParticipantPresence[]) => void;
  /** Called when a `.dotwork` file is dropped directly onto the Studio canvas. */
  onImportDotworkFile?: (file: File) => void | Promise<void>;
  /** Called when Chat re-renders from sources or History Undo/Redo restores the project state. */
  onSessionMutated?: (
    snapshot: StudioSessionSnapshot,
    reason: 'resynthesized' | 'restored' | 'turn',
  ) => void;
  /** Optional custom fetch implementation. */
  fetchImpl?: typeof globalThis.fetch;
  /** Optional additional target engine plugins (e.g. custom WebGL/Canvas/Game engines). */
  enginePlugins?: RenderEnginePlugin[];
  /** Optional list of target rendering engines to show in the left sidebar Engine dropdown. */
  engines?: Array<{ id: string; label: string }>;
  /** Currently active target engine ID for the left sidebar Engine dropdown. */
  activeEngineId?: string | null;
  /** Called when the user switches rendering engines from the left sidebar Engine dropdown. */
  onSelectEngine?: (engineId: string) => void;
  /** Optional initial right sidebar tab (`'design' | 'properties' | 'chat'`), preserved across studio reloads. */
  initialRightTab?: RightPanelTab;
  /** Called whenever the user switches the right sidebar tab (`'design' | 'properties' | 'chat'`). */
  onRightTabChange?: (tab: RightPanelTab) => void;
  /**
   * Explicit opt-in for live Paperclip self-host CSS HMR (e.g. when the host verifies the open
   * workspace is Dotwork Studio's own `libs/ui/src/studio-ui.dotproj`). Defaults to `false`.
   */
  enableSelfHostHmr?: boolean;
  /** Stable per-window identity (`?window=<id>` or tab-minted on load) isolating multi-window steering. */
  windowId?: string | null;
  /** True when `windowId` came from an explicit `?window=<id>` host/agent binding. */
  windowBound?: boolean;
  /** Hide the built-in Chat tab, for hosts whose own agent drives the session over MCP. */
  hideChat?: boolean;
  /** Called when the person selects (or clears) something on the canvas, so a host can show it
   *  to its agent. `data` is `null` when the selection is cleared. */
  onSelectionContext?: (context: StudioSelectionContext) => void;
  /** Called when internal Follow Mode starts, switches target, or breaks free (`null`). */
  onFollowChange?: (targetPrincipalId: string | null) => void;
}

/** What the person has selected on the canvas, as a host shows it to its agent. */
export interface StudioSelectionContext {
  label: string;
  data: { sessionId: string | null; entityId: string; name: string; parentId: string | null } | null;
}
